//! Perft: counts every sequence of legal moves of a given length.
//!
//! The totals are known for many positions, so a wrong total reveals a bug in
//! the rules.

use crate::position::Position;
use crate::types::Move;

pub fn perft(position: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = position.legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut total = 0;
    for &mv in moves.iter() {
        let undo = position.make(mv);
        total += perft(position, depth - 1);
        position.unmake(mv, undo);
    }
    total
}

/// The perft total split by first move. Empty at depth 0.
pub fn divide(position: &mut Position, depth: u32) -> Vec<(Move, u64)> {
    if depth == 0 {
        return Vec::new();
    }
    let moves = position.legal_moves();
    moves
        .iter()
        .map(|&mv| {
            let undo = position.make(mv);
            let total = perft(position, depth - 1);
            position.unmake(mv, undo);
            (mv, total)
        })
        .collect()
}
