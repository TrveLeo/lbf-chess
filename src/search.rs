//! Alpha-beta search with iterative deepening.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::eval::Evaluator;
use crate::game::Game;
use crate::ordering::MoveOrdering;
use crate::table::{Bound, Entry, Table};
use crate::time::Budget;
use crate::types::{Move, PieceKind};

/// Score of being checkmated right now. A mate further away is closer to 0.
pub const MATE: i32 = 30_000;
/// The search never goes deeper, so mate scores stay apart from the rest.
pub const MAX_DEPTH: u32 = 100;
/// Scores at least this far from 0 mean a forced mate.
pub const MATE_RANGE: i32 = MATE - 1_000;
const INFINITY: i32 = 32_000;
/// How many positions to visit between looks at the clock and the stop flag.
const STOP_INTERVAL: u64 = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// `None` only if there is no legal move.
    pub best: Option<Move>,
    /// Half-moves fully searched ahead. 0 if stopped before the first step ended.
    pub depth: u32,
    /// In centipawns, from the side to move. See `mate_in`.
    pub score: i32,
    /// Positions visited.
    pub nodes: u64,
    /// The line of play the search expects.
    pub line: Vec<Move>,
}

/// If the score means a forced mate: how many moves away it is, negative when
/// the side to move is the one being mated.
pub fn mate_in(score: i32) -> Option<i32> {
    if score.abs() < MATE_RANGE {
        return None;
    }
    let plies = MATE - score.abs();
    Some((plies + 1) / 2 * score.signum())
}

/// When to end a search, besides being told to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Half-moves to look ahead at most (1 to `MAX_DEPTH`).
    pub depth: u32,
    pub nodes: Option<u64>,
    pub time: Option<Budget>,
}

impl Limits {
    pub const fn depth(depth: u32) -> Limits {
        Limits {
            depth,
            nodes: None,
            time: None,
        }
    }
}

/// Late move reductions: how many half-moves less to look ahead after the move
/// at `index` of the ordered list, when it is quiet. Good moves tend to come
/// early in the list, so the later ones get a shorter look first. It grows
/// slowly with both the depth and the place in the list.
fn reduction(depth: u32, index: usize) -> u32 {
    if depth < 3 || index < 3 {
        return 0;
    }
    let place = (index + 1) as f64;
    let less = 0.5 + f64::from(depth).ln() * place.ln() / 2.0;
    (less as u32).clamp(1, depth - 2)
}

/// Null move: the least distance at which it is worth asking.
const NULL_DEPTH: u32 = 3;
/// With this many pieces, besides king and pawns, being forced to move hardly
/// ever hurts, so the answer is checked only at long distances.
const MANY_PIECES: u32 = 3;
const CHECK_DEPTH: u32 = 8;

/// Null move: how many half-moves less to look ahead after giving the turn
/// away, besides the turn itself.
fn null_cut(depth: u32) -> u32 {
    3 + depth / 4
}

/// Searches one half-move ahead, then two, and so on until a limit is reached
/// or `stop` becomes true. Calls `on_step` after each completed
/// step, and after an interrupted one that changed the best move.
///
/// `LMR` turns on late move reductions. `REPEAT` takes a position that comes
/// back for a draw at once, without waiting for the third time. `NULL` turns on
/// null-move pruning. `PVS` turns on principal variation search.
pub fn search<const LMR: bool, const REPEAT: bool, const NULL: bool, const PVS: bool>(
    game: &mut Game,
    limits: &Limits,
    evaluator: &mut impl Evaluator,
    ordering: &mut impl MoveOrdering,
    table: &mut Table,
    stop: &AtomicBool,
    mut on_step: impl FnMut(&Report),
) -> Report {
    let start = Instant::now();
    let mut report = Report {
        best: game.position().legal_moves().first().copied(),
        depth: 0,
        score: 0,
        nodes: 0,
        line: Vec::new(),
    };
    evaluator.start(game.position());
    let mut search = Search::<_, _, LMR, REPEAT, NULL, PVS> {
        game,
        evaluator,
        ordering,
        table,
        stop,
        node_limit: limits.nodes.unwrap_or(u64::MAX),
        deadline: limits.time.map(|time| start + time.hard),
        stopped: false,
        nodes: 0,
        checking: None,
    };

    for depth in 1..=limits.depth.clamp(1, MAX_DEPTH) {
        let mut line = Vec::new();
        let hint = report.line.first().copied();
        let score = search.visit(depth, 0, -INFINITY, INFINITY, hint, &mut line);
        report.nodes = search.nodes;
        // An interrupted step still counts if it finished its first move: that
        // is the previous best, so any later choice improved on it.
        if !line.is_empty() {
            report.best = line.first().copied();
            report.line = line;
            report.score = score;
        }
        if search.stopped {
            // Tell the new choice, or the last line reported would be another.
            if report.best != hint && report.depth > 0 {
                on_step(&report);
            }
            break;
        }
        report.score = score;
        report.depth = depth;
        on_step(&report);

        let out_of_time = limits.time.is_some_and(|time| start.elapsed() >= time.soft);
        // Looking deeper cannot improve on a forced mate already found, nor
        // help when there is no move to play.
        let settled = mate_in(score).is_some() || report.best.is_none();
        if out_of_time || settled {
            break;
        }
    }
    report
}

struct Search<'a, E, O, const LMR: bool, const REPEAT: bool, const NULL: bool, const PVS: bool> {
    game: &'a mut Game,
    evaluator: &'a mut E,
    ordering: &'a mut O,
    table: &'a mut Table,
    stop: &'a AtomicBool,
    node_limit: u64,
    deadline: Option<Instant>,
    stopped: bool,
    nodes: u64,
    /// Where the answer of a null move is being checked, as a distance from the
    /// root: that position must be searched with real moves.
    checking: Option<u32>,
}

impl<
    E: Evaluator,
    O: MoveOrdering,
    const LMR: bool,
    const REPEAT: bool,
    const NULL: bool,
    const PVS: bool,
> Search<'_, E, O, LMR, REPEAT, NULL, PVS>
{
    fn play(&mut self, mv: Move) {
        self.evaluator.play(self.game.position(), mv);
        self.game.play(mv);
    }

    fn take_back(&mut self) {
        self.game.take_back();
        self.evaluator.take_back();
    }

    /// Counts a visited position and returns whether the search must end.
    fn count_node(&mut self) -> bool {
        self.nodes += 1;
        self.stopped |= self.nodes >= self.node_limit
            || self.nodes.is_multiple_of(STOP_INTERVAL) && self.should_stop();
        self.stopped
    }

    fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
    }

    /// The score of the current position if the game ends here.
    fn finished(&self, moves: &[Move], ply: u32) -> Option<i32> {
        if moves.is_empty() {
            return Some(if self.game.position().in_check() {
                ply as i32 - MATE
            } else {
                0
            });
        }
        // The table keeps the score of a position, but not how often it has
        // occurred, so it can hide a draw one move away. Stopping at the second
        // time leaves room to choose another way.
        let repetitions = if REPEAT { 2 } else { 3 };
        // At the root a move is needed even if the game is already a draw.
        (ply > 0 && self.game.is_draw_by_rule(repetitions)).then_some(0)
    }

    /// Quiescence search: continues only with captures and promotions until
    /// the position is calm, so that no exchange is judged halfway.
    fn settle(&mut self, ply: u32, mut alpha: i32, beta: i32) -> i32 {
        if self.count_node() {
            return 0;
        }
        let position = self.game.position();
        let mut moves = position.legal_moves();
        if let Some(score) = self.finished(&moves, ply) {
            return score;
        }

        let in_check = position.in_check();
        let mut best = -INFINITY;
        if !in_check {
            // Nobody is forced to capture, so the current evaluation is a
            // lower bound. In check there is no such choice.
            best = self.evaluator.evaluate(position);
            if best >= beta {
                return best;
            }
            alpha = alpha.max(best);
        }
        self.ordering.order_settling(position, &mut moves);
        for &mv in moves.iter() {
            if !in_check && !self.game.position().is_forcing(mv) {
                continue;
            }
            self.play(mv);
            let score = -self.settle(ply + 1, -beta, -alpha);
            self.take_back();
            if self.stopped {
                break;
            }
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
        }
        best
    }

    /// Null-move pruning: whether the side to move would reach `beta` even
    /// after giving its turn away, so that this branch can be given up. It must
    /// not be in check.
    ///
    /// Having to move is sometimes a burden (zugzwang), and then the answer
    /// misleads. It happens most with few pieces: without any, the question is
    /// not asked, and with one or two, a short search with real moves must agree.
    fn wins_a_turn_ahead(&mut self, depth: u32, ply: u32, beta: i32) -> bool {
        let position = self.game.position();
        let us = position.side_to_move();
        let pieces = (position.colored(us)
            & !(position.kind(PieceKind::Pawn) | position.kind(PieceKind::King)))
        .count();
        if depth < NULL_DEPTH
            || ply == 0
            || pieces == 0
            || beta.abs() >= MATE_RANGE
            || self.checking == Some(ply)
            || self.game.just_passed()
            || self.evaluator.evaluate(position) < beta
        {
            return false;
        }
        let depth_left = (depth - 1).saturating_sub(null_cut(depth));
        let mut line = Vec::new();
        self.game.pass();
        let score = -self.visit(depth_left, ply + 1, -beta, 1 - beta, None, &mut line);
        self.game.take_back();
        if self.stopped || score < beta {
            return false;
        }
        if pieces >= MANY_PIECES && depth < CHECK_DEPTH {
            return true;
        }
        let outer = self.checking.replace(ply);
        line.clear();
        // At distance 0 nobody has to move, so there would be nothing to check.
        let score = self.visit(depth_left.max(1), ply, beta - 1, beta, None, &mut line);
        self.checking = outer;
        !self.stopped && score >= beta
    }

    /// Returns the score for the side to move and leaves the expected line in
    /// `line`, which must be empty. `ply` is the distance from the root. `hint`
    /// is a move likely to be good here.
    fn visit(
        &mut self,
        depth: u32,
        ply: u32,
        mut alpha: i32,
        beta: i32,
        hint: Option<Move>,
        line: &mut Vec<Move>,
    ) -> i32 {
        if depth == 0 {
            return self.settle(ply, alpha, beta);
        }
        if self.count_node() {
            return 0;
        }
        let position = self.game.position();
        let mut moves = position.legal_moves();
        if let Some(score) = self.finished(&moves, ply) {
            return score;
        }

        let hash = position.hash();
        let known = self.table.get(hash, ply);
        // The root must return a move and a line, not only a score.
        if let Some(entry) = known.filter(|entry| ply > 0 && u32::from(entry.depth) >= depth) {
            let settles = match entry.bound {
                Bound::Exact => true,
                Bound::Lower => entry.score >= beta,
                Bound::Upper => entry.score <= alpha,
            };
            if settles {
                return entry.score;
            }
        }
        let in_check = position.in_check();
        if NULL && !in_check {
            if self.wins_a_turn_ahead(depth, ply, beta) {
                // Never a mate found by passing: that move does not exist.
                return beta;
            }
            if self.stopped {
                return 0;
            }
        }
        let position = self.game.position();
        let hint = hint.or(known.and_then(|entry| entry.best));
        self.ordering.order(position, &mut moves, hint, ply);
        // Every move that can really be played, and every way out of a check,
        // gets a full look.
        let may_reduce = LMR && ply > 0 && !in_check;

        let first_alpha = alpha;
        let mut best = -INFINITY;
        let mut best_move = None;
        let mut child_line = Vec::new();
        for (index, &mv) in moves.iter().enumerate() {
            child_line.clear();
            let less = if may_reduce && !self.game.position().is_forcing(mv) {
                reduction(depth, index)
            } else {
                0
            };
            self.play(mv);
            let mut score = INFINITY;
            // The shorter look only asks whether the move beats the best one so
            // far. If it seems to, the full look decides.
            if less > 0 && !self.game.position().in_check() {
                let depth = depth - 1 - less;
                score = -self.visit(depth, ply + 1, -alpha - 1, -alpha, None, &mut child_line);
                child_line.clear();
            }
            // Principal variation search: the first move is expected to be the
            // best, so the others are only asked, at the full distance, whether
            // they beat it. Where the window is already closed, that is the
            // same as the full look.
            let ask_first = PVS && index > 0 && beta - alpha > 1;
            if ask_first && score > alpha && !self.stopped {
                score = -self.visit(
                    depth - 1,
                    ply + 1,
                    -alpha - 1,
                    -alpha,
                    None,
                    &mut child_line,
                );
                child_line.clear();
            }
            // The exact score matters only if it can be between the two limits.
            let settled = ask_first && score >= beta;
            if score > alpha && !settled && !self.stopped {
                score = -self.visit(depth - 1, ply + 1, -beta, -alpha, None, &mut child_line);
            }
            self.take_back();
            if self.stopped {
                break;
            }
            best = best.max(score);
            if score > alpha {
                alpha = score;
                best_move = Some(mv);
                line.clear();
                line.push(mv);
                line.append(&mut child_line);
                if alpha >= beta {
                    let position = self.game.position();
                    self.ordering.learn(position, &moves[..=index], depth, ply);
                    break;
                }
            }
        }
        if !self.stopped {
            let bound = if best >= beta {
                Bound::Lower
            } else if best > first_alpha {
                Bound::Exact
            } else {
                Bound::Upper
            };
            let entry = Entry {
                depth: depth as u8,
                bound,
                score: best,
                best: best_move,
            };
            self.table.put(hash, ply, entry);
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::eval::Material;
    use crate::ordering::{CapturesFirst, GenerationOrder};

    fn run(game: &mut Game, depth: u32) -> Report {
        let stop = AtomicBool::new(false);
        let limits = Limits::depth(depth);
        search::<false, false, false, false>(
            game,
            &limits,
            &mut Material,
            &mut GenerationOrder,
            &mut Table::new(0),
            &stop,
            |_| {},
        )
    }

    fn game(fen: &str) -> Game {
        Game::new(fen.parse().expect(fen))
    }

    /// The same search without skipping anything.
    fn full_search(game: &mut Game, depth: u32, ply: u32) -> i32 {
        let moves = game.position().legal_moves();
        if moves.is_empty() {
            return if game.position().in_check() {
                ply as i32 - MATE
            } else {
                0
            };
        }
        if ply > 0 && game.is_draw_by_rule(3) {
            return 0;
        }
        let calm = depth == 0 && !game.position().in_check();
        let mut best = if calm {
            Material.evaluate(game.position())
        } else {
            -INFINITY
        };
        for &mv in moves.iter() {
            if calm && !game.position().is_forcing(mv) {
                continue;
            }
            game.play(mv);
            best = best.max(-full_search(game, depth.saturating_sub(1), ply + 1));
            game.take_back();
        }
        best
    }

    #[test]
    fn pruning_does_not_change_the_score() {
        // Following every capture explodes where there are many of them, so
        // these positions are calm and shallow.
        for (fen, max_depth) in [
            (crate::fen::START_FEN, 2),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 3),
            ("4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18", 2),
            ("k7/8/1K6/8/8/8/7Q/8 w - - 0 1", 3),
            ("4k3/8/8/8/8/8/8/R3K3 w - - 98 80", 3),
        ] {
            for depth in 1..=max_depth {
                let mut game = game(fen);
                let expected = full_search(&mut game, depth, 0);
                let report = run(&mut game, depth);
                assert_eq!(report.score, expected, "{fen} depth {depth}");
            }
        }
    }

    #[test]
    fn move_order_does_not_change_the_score() {
        for fen in [
            crate::fen::START_FEN,
            "4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18",
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
        ] {
            let generated = run(&mut game(fen), 3);
            let stop = AtomicBool::new(false);
            let limits = Limits::depth(3);
            let sorted = search::<false, false, false, false>(
                &mut game(fen),
                &limits,
                &mut Material,
                &mut CapturesFirst,
                &mut Table::new(0),
                &stop,
                |_| {},
            );
            assert_eq!(sorted.score, generated.score, "{fen}");
            assert!(sorted.nodes < generated.nodes, "{fen}");
        }
    }

    #[test]
    fn remembering_positions_saves_work() {
        let fen = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1";
        let stop = AtomicBool::new(false);
        let limits = Limits::depth(6);
        let with = |megabytes| {
            let mut table = Table::new(megabytes);
            search::<false, false, false, false>(
                &mut game(fen),
                &limits,
                &mut Material,
                &mut CapturesFirst,
                &mut table,
                &stop,
                |_| {},
            )
        };
        assert!(with(1).nodes * 2 < with(0).nodes);
        assert_eq!(with(1), with(1));
    }

    fn run_with_lmr(game: &mut Game, depth: u32) -> Report {
        search::<true, false, false, false>(
            game,
            &Limits::depth(depth),
            &mut Material,
            &mut CapturesFirst,
            &mut Table::new(1),
            &AtomicBool::new(false),
            |_| {},
        )
    }

    #[test]
    fn reductions_spare_the_first_moves_and_leave_something_to_search() {
        for depth in 1..=MAX_DEPTH {
            for index in 0..256 {
                let less = reduction(depth, index);
                if depth < 3 || index < 3 {
                    assert_eq!(less, 0, "depth {depth} index {index}");
                } else {
                    assert!(
                        (1..=depth - 2).contains(&less),
                        "depth {depth} index {index}"
                    );
                    // Later moves and deeper searches are never reduced less.
                    assert!(less <= reduction(depth, index + 1));
                    assert!(less <= reduction(depth + 1, index));
                }
            }
        }
    }

    #[test]
    fn reductions_save_work_and_still_find_tactics() {
        let fen = "4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18";
        let full = search::<false, false, false, false>(
            &mut game(fen),
            &Limits::depth(5),
            &mut Material,
            &mut CapturesFirst,
            &mut Table::new(1),
            &AtomicBool::new(false),
            |_| {},
        );
        let reduced = run_with_lmr(&mut game(fen), 5);
        assert!(reduced.nodes * 4 < full.nodes * 3);
        assert_eq!(reduced, run_with_lmr(&mut game(fen), 5));

        // Quiet first moves that force mate, and a queen sacrifice.
        for (fen, moves) in [
            ("k7/8/1K6/8/8/8/7Q/8 w - - 0 1", 1),
            ("7k/8/8/8/8/8/R7/1R2K3 w - - 0 1", 2),
            (
                "r2qkb1r/pp2nppp/3p4/2pNN1B1/2BnP3/3P4/PPP2PPP/R2bK2R w KQkq - 1 1",
                2,
            ),
        ] {
            let report = run_with_lmr(&mut game(fen), 6);
            assert_eq!(mate_in(report.score), Some(moves), "{fen}");
        }
    }

    fn run_with_null_move(game: &mut Game, depth: u32) -> Report {
        search::<false, false, true, false>(
            game,
            &Limits::depth(depth),
            &mut Material,
            &mut CapturesFirst,
            &mut Table::new(1),
            &AtomicBool::new(false),
            |_| {},
        )
    }

    #[test]
    fn null_moves_save_work_and_leave_no_trace() {
        let fen = "4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18";
        let full = search::<false, false, false, false>(
            &mut game(fen),
            &Limits::depth(6),
            &mut Material,
            &mut CapturesFirst,
            &mut Table::new(1),
            &AtomicBool::new(false),
            |_| {},
        );
        let mut played = game(fen);
        let pruned = run_with_null_move(&mut played, 6);
        assert!(pruned.nodes < full.nodes);
        assert_eq!(played.position(), game(fen).position());
        assert_eq!(pruned, run_with_null_move(&mut game(fen), 6));

        // Mates found with it are real, and as short as they were.
        for (fen, moves) in [
            ("k7/8/1K6/8/8/8/7Q/8 w - - 0 1", 1),
            ("7k/8/8/8/8/8/R7/1R2K3 w - - 0 1", 2),
        ] {
            let report = run_with_null_move(&mut game(fen), 6);
            assert_eq!(mate_in(report.score), Some(moves), "{fen}");
        }
    }

    /// White wins a pawn only because Black runs out of good moves, which a
    /// null move would not see. With no other pieces, it is never tried.
    #[test]
    fn null_moves_are_not_tried_with_only_pawns() {
        let fen = "8/7p/2k4P/2p2Pp1/p1PpK3/P7/4P3/8 b - - 0 1";
        assert_eq!(run(&mut game(fen), 6).score, 100);
        assert_eq!(run_with_null_move(&mut game(fen), 6).score, 100);
    }

    /// Black is a bishop up, but its only moves lose a pawn and then the game is
    /// stalemate. It keeps everything if it may pass, so the null move answers
    /// yes and its check must answer no.
    #[test]
    fn a_null_move_is_checked_when_there_are_few_pieces() {
        let mut game = game("kbK5/p1p3p1/p1p5/P1P4P/8/8/8/8 b - - 0 1");
        let mut evaluator = Material;
        let beta = evaluator.evaluate(game.position());
        let mut search = Search::<_, _, false, false, true, false> {
            game: &mut game,
            evaluator: &mut evaluator,
            ordering: &mut CapturesFirst,
            table: &mut Table::new(1),
            stop: &AtomicBool::new(false),
            node_limit: u64::MAX,
            deadline: None,
            stopped: false,
            nodes: 0,
            checking: None,
        };
        let depth = 5;
        search.game.pass();
        let left = depth - 1 - null_cut(depth);
        let passing = -search.visit(left, 2, -beta, 1 - beta, None, &mut Vec::new());
        search.game.take_back();
        assert!(passing >= beta);
        assert!(!search.wins_a_turn_ahead(depth, 1, beta));
        assert_eq!(search.checking, None);
    }

    fn run_with_pvs<const PVS: bool>(fen: &str, depth: u32) -> Report {
        search::<false, false, false, PVS>(
            &mut game(fen),
            &Limits::depth(depth),
            &mut Material,
            &mut CapturesFirst,
            &mut Table::new(0),
            &AtomicBool::new(false),
            |_| {},
        )
    }

    #[test]
    fn asking_first_changes_the_work_but_not_the_answer() {
        let mut nodes = (0, 0);
        for (fen, depth) in [
            (crate::fen::START_FEN, 5),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 6),
            ("4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18", 5),
            (
                "r2qkb1r/pp2nppp/3p4/2pNN1B1/2BnP3/3P4/PPP2PPP/R2bK2R w KQkq - 1 1",
                4,
            ),
            ("7k/8/8/8/8/8/R7/1R2K3 w - - 0 1", 6),
        ] {
            let plain = run_with_pvs::<false>(fen, depth);
            let asking = run_with_pvs::<true>(fen, depth);
            assert_eq!(asking.score, plain.score, "{fen}");
            assert_eq!(asking.best, plain.best, "{fen}");
            assert_eq!(asking, run_with_pvs::<true>(fen, depth), "{fen}");
            nodes = (nodes.0 + plain.nodes, nodes.1 + asking.nodes);
        }
        assert_ne!(nodes.0, nodes.1);
    }

    #[test]
    fn finds_short_mates() {
        for (fen, best, moves) in [
            ("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1", "a1a8", 1),
            (
                "r2qkb1r/pp2nppp/3p4/2pNN1B1/2BnP3/3P4/PPP2PPP/R2bK2R w KQkq - 1 1",
                "d5f6",
                2,
            ),
        ] {
            let report = run(&mut game(fen), 4);
            assert_eq!(report.best.unwrap().to_string(), best, "{fen}");
            assert_eq!(mate_in(report.score), Some(moves), "{fen}");
        }
        let lost = run(&mut game("7k/R7/8/8/8/8/8/1R2K3 b - - 0 1"), 4);
        assert_eq!(mate_in(lost.score), Some(-1));
    }

    #[test]
    fn does_not_stop_in_the_middle_of_an_exchange() {
        // The pawn on d5 is protected: taking it with the queen loses her.
        let fen = "4k3/8/4p3/3p4/8/8/3Q4/3K4 w - - 0 1";
        let report = run(&mut game(fen), 1);
        assert_ne!(report.best.unwrap().to_string(), "d2d5");
        assert_eq!(report.score, 700);
    }

    #[test]
    fn takes_free_material() {
        let report = run(&mut game("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1"), 3);
        assert_eq!(report.best.unwrap().to_string(), "d1d5");
        assert_eq!(report.score, 500);
    }

    #[test]
    fn finished_and_drawn_games_are_handled() {
        // Already mated: no move to return.
        let mated = run(&mut game("R3k3/8/4K3/8/8/8/8/8 b - - 0 1"), 2);
        assert_eq!((mated.best, mated.score), (None, -MATE));
        // A draw by the 50-move rule still gets a move.
        assert!(
            run(&mut game("4k3/8/8/8/8/8/8/R3K3 w - - 100 80"), 2)
                .best
                .is_some()
        );
    }

    #[test]
    fn stopping_still_returns_a_legal_move() {
        let mut game = Game::new(crate::position::Position::start());
        let stop = AtomicBool::new(true);
        let limits = Limits::depth(MAX_DEPTH);
        let report = search::<false, false, false, false>(
            &mut game,
            &limits,
            &mut Material,
            &mut GenerationOrder,
            &mut Table::new(0),
            &stop,
            |_| {},
        );
        let best = report.best.expect("there are legal moves");
        assert!(game.position().legal_moves().contains(&best));
        assert_eq!(game.position(), &crate::position::Position::start());
    }

    #[test]
    fn limits_end_the_search() {
        let mut game = Game::new(crate::position::Position::start());
        let stop = AtomicBool::new(false);
        let mut limits = Limits::depth(MAX_DEPTH);
        limits.nodes = Some(10_000);
        let mut depths = Vec::new();
        let report = search::<false, false, false, false>(
            &mut game,
            &limits,
            &mut Material,
            &mut GenerationOrder,
            &mut Table::new(0),
            &stop,
            |step| depths.push(step.depth),
        );
        assert_eq!(report.nodes, 10_000);
        assert!(report.depth >= 2);
        depths.dedup();
        assert_eq!(depths, (1..=report.depth).collect::<Vec<_>>());

        limits.nodes = None;
        limits.time = Some(Budget::exactly(Duration::from_millis(60)));
        let start = Instant::now();
        let report = search::<false, false, false, false>(
            &mut game,
            &limits,
            &mut Material,
            &mut GenerationOrder,
            &mut Table::new(0),
            &stop,
            |_| {},
        );
        assert!(report.best.is_some());
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn same_search_gives_same_result() {
        let mut game = Game::new(crate::position::Position::start());
        assert_eq!(run(&mut game, 4), run(&mut game, 4));
    }
}
