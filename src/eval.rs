//! Static evaluation: how good a position looks without searching further.

use crate::position::Position;
use crate::types::PieceKind;

/// A swappable evaluation, in centipawns.
pub trait Evaluator {
    /// Positive when the side to move is better.
    fn evaluate(&self, position: &Position) -> i32;
}

/// Counts the pieces and nothing else.
#[derive(Clone, Copy, Debug, Default)]
pub struct Material;

const VALUES: [(PieceKind, i32); 5] = [
    (PieceKind::Pawn, 100),
    (PieceKind::Knight, 300),
    (PieceKind::Bishop, 300),
    (PieceKind::Rook, 500),
    (PieceKind::Queen, 900),
];

impl Evaluator for Material {
    fn evaluate(&self, position: &Position) -> i32 {
        let us = position.side_to_move();
        VALUES
            .iter()
            .map(|&(kind, value)| {
                let ours = position.pieces(us, kind).count() as i32;
                let theirs = position.pieces(us.opposite(), kind).count() as i32;
                value * (ours - theirs)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_is_seen_from_the_side_to_move() {
        for (fen, expected) in [
            (crate::fen::START_FEN, 0),
            ("4k3/8/8/8/8/8/P7/R3K3 w - - 0 1", 600),
            ("4k3/8/8/8/8/8/P7/R3K3 b - - 0 1", -600),
            ("3qk3/8/8/8/8/8/8/2B1KN2 w - - 0 1", -300),
        ] {
            assert_eq!(Material.evaluate(&fen.parse().unwrap()), expected, "{fen}");
        }
    }
}
