//! Compares how much work each combination of techniques does to look equally
//! far ahead. A cheap check to do before playing games: it says nothing about
//! strength by itself.
//!
//! Usage: cargo run --release --example measure -- <positions> <depth> <seed> [combination...]
//!
//! A combination is a list of techniques, such as History+LMR, or none. The
//! first one is the base. By default: none Killers History Killers+History.
//!
//! The positions come from games that start with 8 random half-moves and go on
//! for 0 to 59 more, chosen by a shallow search. They are split among 4 threads.

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use lbf_chess::engine::{DEFAULT_HASH, Techniques, think};
use lbf_chess::game::{Game, Status};
use lbf_chess::position::Position;
use lbf_chess::search::Limits;
use lbf_chess::table::Table;

const RANDOM_PLIES: u64 = 8;
const MAX_PLAYED_PLIES: u64 = 60;
/// Positions already decided are of little interest.
const MAX_IMBALANCE: i32 = 300;
const THREADS: usize = 4;

/// SplitMix64.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn random_position(state: &mut u64) -> Option<Game> {
    let mut game = Game::new(Position::start());
    let mut table = Table::new(1);
    let stop = AtomicBool::new(false);
    let played = random(state) % MAX_PLAYED_PLIES;
    for ply in 0..RANDOM_PLIES + played {
        let moves = game.position().legal_moves();
        if moves.is_empty() {
            return None;
        }
        let mv = if ply < RANDOM_PLIES {
            moves[(random(state) % moves.len() as u64) as usize]
        } else {
            let limits = Limits::depth(3);
            let off = Techniques::NONE;
            think(&mut game, &limits, off, &mut table, &stop, |_| {}).best?
        };
        game.play(mv);
    }
    let limits = Limits::depth(4);
    let off = Techniques::NONE;
    let report = think(&mut game, &limits, off, &mut table, &stop, |_| {});
    let useful = game.status() == Status::Ongoing && report.score.abs() <= MAX_IMBALANCE;
    useful.then_some(game)
}

/// Positions visited in each game, and the search time added over all threads.
fn measure(games: &[Game], depth: u32, techniques: Techniques) -> (Vec<u64>, Duration) {
    let work = |games: &[Game]| {
        let mut table = Table::new(DEFAULT_HASH);
        let stop = AtomicBool::new(false);
        let mut time = Duration::ZERO;
        let nodes = games.iter().map(|game| {
            table.clear();
            let start = Instant::now();
            let limits = Limits::depth(depth);
            let mut game = game.clone();
            let report = think(&mut game, &limits, techniques, &mut table, &stop, |_| {});
            time += start.elapsed();
            report.nodes
        });
        (nodes.collect::<Vec<_>>(), time)
    };
    std::thread::scope(|scope| {
        let parts: Vec<_> = games
            .chunks(games.len().div_ceil(THREADS))
            .map(|part| scope.spawn(move || work(part)))
            .collect();
        let mut total = (Vec::new(), Duration::ZERO);
        for part in parts {
            let (nodes, time) = part.join().expect("measuring should not fail");
            total.0.extend(nodes);
            total.1 += time;
        }
        total
    })
}

fn combination(names: &str) -> Techniques {
    let mut techniques = Techniques::NONE;
    for name in names.split('+').filter(|&name| name != "none") {
        *techniques.switch(name).expect("unknown technique") = true;
    }
    techniques
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        args.len() >= 3,
        "usage: measure <positions> <depth> <seed> [combination...]"
    );
    let number = |index: usize| -> u64 { args[index].parse().expect("not a number") };
    let (count, depth, mut state) = (number(0), number(1), number(2));
    let mut names: Vec<&str> = args[3..].iter().map(String::as_str).collect();
    if names.is_empty() {
        names = vec!["none", "Killers", "History", "Killers+History"];
    }
    let mut games = Vec::new();
    while (games.len() as u64) < count {
        games.extend(random_position(&mut state));
    }

    println!("{count} positions, depth {depth}");
    println!(
        "{:24}       nodes  nodes/base  typical/base  seconds  nodes/s",
        "techniques"
    );
    let mut base: Vec<u64> = Vec::new();
    for name in names {
        let techniques = combination(name);
        let (nodes, time) = measure(&games, depth as u32, techniques);
        if base.is_empty() {
            base.clone_from(&nodes);
        }
        // The geometric mean gives every position the same weight.
        let ratios = nodes
            .iter()
            .zip(&base)
            .map(|(&new, &old)| new as f64 / old as f64);
        let typical = (ratios.map(f64::ln).sum::<f64>() / nodes.len() as f64).exp();
        let total: u64 = nodes.iter().sum();
        println!(
            "{name:24} {total:11} {:10.3}x {typical:12.3}x {:8.1} {:8.0}",
            total as f64 / base.iter().sum::<u64>() as f64,
            time.as_secs_f64(),
            total as f64 / time.as_secs_f64(),
        );
    }
}
