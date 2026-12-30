//! Prints random openings for test games as PGN.
//!
//! Usage: cargo run --release --example openings -- <count> <seed>
//!
//! Each opening is 8 random half-moves. Openings where a shallow search wins
//! more than a pawn for either side are skipped.

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

use lbf_chess::eval::Material;
use lbf_chess::game::{Game, Status};
use lbf_chess::ordering::CapturesFirst;
use lbf_chess::position::Position;
use lbf_chess::san::san;
use lbf_chess::search::{Limits, search};
use lbf_chess::table::Table;

const PLIES: usize = 8;
const CHECK_LIMITS: Limits = Limits::depth(4);
const MAX_IMBALANCE: i32 = 100;

/// SplitMix64.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Returns the final position and the moves that lead to it.
fn random_opening(state: &mut u64) -> Option<(Position, Vec<String>)> {
    let mut game = Game::new(Position::start());
    let mut line = Vec::new();
    for _ in 0..PLIES {
        let moves = game.position().legal_moves();
        if moves.is_empty() {
            return None;
        }
        let mv = moves[(random(state) % moves.len() as u64) as usize];
        line.push(san(game.position(), mv));
        game.play(mv);
    }
    if game.status() != Status::Ongoing || game.position().in_check() {
        return None;
    }
    let stop = AtomicBool::new(false);
    let report = search::<false, false, false, false>(
        &mut game,
        &CHECK_LIMITS,
        &mut Material,
        &mut CapturesFirst,
        &mut Table::new(0),
        &stop,
        |_| {},
    );
    (report.score.abs() <= MAX_IMBALANCE).then(|| (game.position().clone(), line))
}

fn main() {
    let args: Vec<u64> = std::env::args()
        .skip(1)
        .map(|arg| arg.parse().expect("arguments must be numbers"))
        .collect();
    let [count, mut state] = args[..] else {
        panic!("usage: openings <count> <seed>");
    };
    let mut seen = HashSet::new();
    while (seen.len() as u64) < count {
        if let Some((position, line)) = random_opening(&mut state)
            && seen.insert(position.hash())
        {
            println!("[Event \"Opening {}\"]", seen.len());
            println!("[Result \"*\"]\n");
            for (number, pair) in line.chunks(2).enumerate() {
                print!("{}. {} ", number + 1, pair.join(" "));
            }
            println!("*\n");
        }
    }
}
