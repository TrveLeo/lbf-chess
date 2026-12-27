//! Searches fixed positions. The total of visited positions identifies the
//! engine's behavior: if it changes, the search or the evaluation changed.

use std::sync::atomic::AtomicBool;

use crate::engine;
use crate::game::Game;
use crate::search::Limits;
use crate::table::Table;

const DEPTH: u32 = 5;

const POSITIONS: [&str; 10] = [
    crate::fen::START_FEN,
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
    "rnbqkb1r/ppp2ppp/4pn2/3p4/2PP4/2N5/PP2PPPP/R1BQKBNR w KQkq - 2 4",
    "4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18",
    "8/5pk1/6p1/3p4/3P4/6P1/5PK1/8 w - - 0 40",
    "8/8/4k3/8/2Q5/4K3/8/3r4 b - - 0 60",
];

/// Total of positions visited, with a transposition table of `megabytes`.
pub fn bench(megabytes: usize) -> u64 {
    let mut table = Table::new(megabytes);
    let stop = AtomicBool::new(false);
    POSITIONS
        .iter()
        .map(|fen| {
            table.clear();
            let position = fen.parse().expect("bench positions are valid");
            let limits = Limits::depth(DEPTH);
            engine::think(&mut Game::new(position), &limits, &mut table, &stop, |_| {}).nodes
        })
        .sum()
}
