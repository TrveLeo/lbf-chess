//! Collects data to compare ways of ordering the moves at the root, without
//! playing games. Writes one JSON object per position and line.
//!
//! Usage: cargo run --release --example root_order -- <positions> <measured> <scout depth> <deep depth> <seed>
//!
//! For each position:
//! - every move gets an exact score from its own shallow searches, one for each
//!   depth up to the scout depth (counted from the root, in half-moves);
//! - the current engine orders the moves after a search to the scout depth;
//! - a search to the deep depth tells which move is really the best;
//! - in the first `measured` positions, the last step of that search is counted
//!   with three orders at the root: the current one, by the last shallow score,
//!   and the best move first.
//!
//! Only visited positions are counted, not time, so it may use every core.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use lbf_chess::engine::DEFAULT_HASH;
use lbf_chess::eval::PieceSquares;
use lbf_chess::game::Game;
use lbf_chess::ordering::{Learning, MoveOrdering};
use lbf_chess::position::Position;
use lbf_chess::search::{Limits, MATE_RANGE, Report, search};
use lbf_chess::table::Table;
use lbf_chess::types::Move;
use positions::random_position;

#[path = "shared/positions.rs"]
mod positions;

/// The ordering of the current version, except that the root moves may follow
/// a fixed list.
struct FixedRoot {
    inner: Learning<false, true>,
    root: Option<Vec<Move>>,
}

impl MoveOrdering for FixedRoot {
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>, ply: u32) {
        match &self.root {
            Some(root) if ply == 0 => moves.copy_from_slice(root),
            _ => self.inner.order(position, moves, hint, ply),
        }
    }

    fn order_settling(&self, position: &Position, moves: &mut [Move]) {
        self.inner.order_settling(position, moves);
    }

    fn learn(&mut self, position: &Position, tried: &[Move], depth: u32, ply: u32) {
        self.inner.learn(position, tried, depth, ply);
    }
}

fn new_ordering() -> FixedRoot {
    FixedRoot {
        inner: Learning::new(),
        root: None,
    }
}

fn run(
    game: &mut Game,
    depth: u32,
    ordering: &mut FixedRoot,
    table: &mut Table,
    on_step: impl FnMut(&Report),
) -> Report {
    let stop = AtomicBool::new(false);
    let limits = Limits::depth(depth);
    search::<true, false, false, false>(
        game,
        &limits,
        &mut PieceSquares,
        ordering,
        table,
        &stop,
        on_step,
    )
}

/// `None` if a forced mate is found, since then there is nothing to order.
fn examine(
    game: &Game,
    measured: bool,
    scout: u32,
    deep: u32,
    table: &mut Table,
) -> Option<String> {
    let mut game = game.clone();

    // The order the current version would use after a search to `scout`.
    table.clear();
    let mut ordering = new_ordering();
    let report = run(&mut game, scout, &mut ordering, table, |_| {});
    let mut current = game.position().legal_moves().to_vec();
    ordering.order(game.position(), &mut current, report.best, 0);
    if current.len() < 2 || report.score.abs() >= MATE_RANGE {
        return None;
    }

    // Exact scores: each move gets a search of its own, from depth 2 on.
    table.clear();
    let mut scout_nodes = 0;
    let mut scores = Vec::new();
    for &mv in &current {
        game.play(mv);
        let mut steps = Vec::new();
        let mut ordering = new_ordering();
        let report = run(&mut game, scout - 1, &mut ordering, table, |step| {
            steps.push(-step.score);
        });
        // The search itself does not look for draws where it starts.
        let is_draw = game.is_draw_by_rule(3);
        game.take_back();
        scout_nodes += report.nodes;
        // The search ends early if it finds a mate or the game is over.
        steps.resize(scout as usize - 1, -report.score);
        if is_draw {
            steps.fill(0);
        }
        scores.push(steps);
    }

    // The truth.
    table.clear();
    let truth = run(&mut game, deep, &mut new_ordering(), table, |_| {});
    let best = truth.best?;
    if truth.score.abs() >= MATE_RANGE {
        return None;
    }

    let nodes = if measured {
        // What the last step costs when the root moves follow `root`.
        let mut last_step = |root: Option<Vec<Move>>| {
            table.clear();
            let mut ordering = new_ordering();
            run(&mut game, deep - 1, &mut ordering, table, |_| {});
            // From here on, only the order of the root moves differs.
            ordering.root = root;
            let (mut nodes, mut previous) = (0, 0);
            run(&mut game, deep, &mut ordering, table, |step| {
                nodes = step.nodes - previous;
                previous = step.nodes;
            });
            nodes
        };
        let mut by_score: Vec<usize> = (0..current.len()).collect();
        by_score.sort_by_key(|&index| -scores[index].last().expect("at least one depth"));
        let by_score = by_score.iter().map(|&index| current[index]).collect();
        let mut perfect = current.clone();
        let place = perfect.iter().position(|&mv| mv == best)?;
        perfect[..=place].rotate_right(1);
        format!(
            "{{\"scout\": {scout_nodes}, \"deep\": {}, \"current\": {}, \"by_score\": {}, \"perfect\": {}}}",
            truth.nodes,
            last_step(None),
            last_step(Some(by_score)),
            last_step(Some(perfect)),
        )
    } else {
        "null".to_string()
    };

    let moves: Vec<String> = current.iter().map(|mv| format!("\"{mv}\"")).collect();
    Some(format!(
        "{{\"fen\": \"{}\", \"moves\": [{}], \"scores\": {scores:?}, \"best\": \"{best}\", \"nodes\": {nodes}}}",
        game.position(),
        moves.join(", "),
    ))
}

fn main() {
    let args: Vec<u64> = std::env::args()
        .skip(1)
        .map(|arg| arg.parse().expect("arguments must be numbers"))
        .collect();
    let [count, measured, scout, deep, mut state] = args[..] else {
        panic!("usage: root_order <positions> <measured> <scout depth> <deep depth> <seed>");
    };
    assert!(2 <= scout && scout < deep, "the deep search must be deeper");
    let mut games = Vec::new();
    while (games.len() as u64) < count {
        games.extend(random_position(&mut state));
    }
    // Each thread takes the next position; the output keeps their order.
    let next = AtomicUsize::new(0);
    let lines = Mutex::new(vec![None; games.len()]);
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut table = Table::new(DEFAULT_HASH);
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(game) = games.get(index) else { break };
                    let measured = (index as u64) < measured;
                    let line = examine(game, measured, scout as u32, deep as u32, &mut table);
                    lines.lock().expect("no thread should fail")[index] = line;
                }
            });
        }
    });
    let lines = lines.into_inner().expect("no thread should fail");
    for line in lines.into_iter().flatten() {
        println!("{line}");
    }
}
