//! Positions to measure the search on. They come from games that start with 8
//! random half-moves and go on for 0 to 59 more, chosen by a shallow search.

use std::sync::atomic::AtomicBool;

use lbf_chess::engine::{Techniques, think};
use lbf_chess::game::{Game, Status};
use lbf_chess::position::Position;
use lbf_chess::search::Limits;
use lbf_chess::table::Table;

const RANDOM_PLIES: u64 = 8;
const MAX_PLAYED_PLIES: u64 = 60;
/// Positions already decided are of little interest.
const MAX_IMBALANCE: i32 = 300;

/// SplitMix64.
pub fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A position worth searching, or `None` if this try gave a poor one.
pub fn random_position(state: &mut u64) -> Option<Game> {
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
