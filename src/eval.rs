//! Static evaluation: how good a position looks without searching further.

use crate::position::Position;
use crate::types::{Color, Move, PieceKind, Square};

/// A swappable evaluation, in centipawns.
///
/// The search tells it every move, so that it may keep part of its work from
/// one position to the next. By default, it keeps nothing.
pub trait Evaluator {
    /// A search starts from this position.
    fn start(&mut self, _position: &Position) {}

    /// The search is about to play a move in this position.
    fn play(&mut self, _position: &Position, _mv: Move) {}

    /// The search took back the last move.
    fn take_back(&mut self) {}

    /// Positive when the side to move is better. The position is the one
    /// reached by the moves played since the start.
    fn evaluate(&mut self, position: &Position) -> i32;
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
    fn evaluate(&mut self, position: &Position) -> i32 {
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

/// Material plus a bonus or penalty for the square each piece stands on.
///
/// Kings and pawns want different squares as pieces leave the board, so each
/// square has one value for the middlegame and one for the endgame, blended by
/// how many pieces are left. The numbers were chosen by hand, not tuned.
#[derive(Clone, Copy, Debug, Default)]
pub struct PieceSquares;

/// (middlegame, endgame)
type Score = (i32, i32);

/// Values for White, by piece kind and square, including material.
static TABLES: [[Score; 64]; 6] = tables();

/// How much each piece kind counts towards the middlegame.
const PHASE_WEIGHTS: [(PieceKind, i32); 4] = [
    (PieceKind::Knight, 1),
    (PieceKind::Bishop, 1),
    (PieceKind::Rook, 2),
    (PieceKind::Queen, 4),
];
/// The sum of the weights with all pieces on the board.
const FULL_PHASE: i32 = 24;

const fn tables() -> [[Score; 64]; 6] {
    let mut tables = [[(0, 0); 64]; 6];
    let mut kind = 0;
    while kind < 6 {
        let material = if kind < VALUES.len() {
            VALUES[kind].1
        } else {
            0
        };
        let mut index = 0;
        while index < 64 {
            let (middle, end) = square_value(PieceKind::ALL[kind], Square::new(index as u8));
            tables[kind][index] = (material + middle, material + end);
            index += 1;
        }
        kind += 1;
    }
    tables
}

const fn square_value(kind: PieceKind, square: Square) -> Score {
    let (file, rank) = (square.file() as usize, square.rank() as usize);
    // Distance to the nearest edge: 0 on the rim, 3 on the four center squares.
    let file_depth = if file < 4 { file } else { 7 - file };
    let rank_depth = if rank < 4 { rank } else { 7 - rank };
    let depth = if file_depth < rank_depth {
        file_depth
    } else {
        rank_depth
    };

    match kind {
        PieceKind::Pawn => {
            const ADVANCE_MIDDLE: [i32; 8] = [0, 0, 0, 5, 15, 30, 50, 0];
            const ADVANCE_END: [i32; 8] = [0, 0, 5, 15, 35, 60, 100, 0];
            // Center pawns should leave home and take the middle.
            let center = match (file_depth, rank) {
                (3, 1) => -15,
                (3, 3) => 20,
                (3, 2 | 4) | (2, 3) => 10,
                _ => 0,
            };
            (ADVANCE_MIDDLE[rank] + center, ADVANCE_END[rank])
        }
        PieceKind::Knight => {
            let value = [-40, -10, 10, 20][depth];
            (value, value)
        }
        PieceKind::Bishop => {
            // Staying on the first rank means not being developed.
            let home = if rank == 0 { -10 } else { 0 };
            let value = [-5, 5, 10, 10][depth];
            (value + home, value)
        }
        PieceKind::Rook => {
            let seventh = if rank == 6 { 20 } else { 0 };
            let central = if file_depth >= 2 { 5 } else { 0 };
            (seventh + central, seventh)
        }
        PieceKind::Queen => {
            let value = [-5, 0, 5, 5][depth];
            (value, value * 2)
        }
        PieceKind::King => {
            // Behind its pawns near a corner first, in the center later.
            let shelter = match rank {
                0 => [15, 25, 10, -10][file_depth],
                1 => [0, 0, -15, -25][file_depth],
                _ => -40,
            };
            (shelter, [-30, -5, 10, 25][depth])
        }
    }
}

impl Evaluator for PieceSquares {
    fn evaluate(&mut self, position: &Position) -> i32 {
        let (mut middle, mut end) = (0, 0);
        for kind in PieceKind::ALL {
            let table = &TABLES[kind.index()];
            for square in position.pieces(Color::White, kind) {
                let value = table[square.index()];
                middle += value.0;
                end += value.1;
            }
            for square in position.pieces(Color::Black, kind) {
                // Flipping the rank shows the board from Black's side.
                let value = table[square.index() ^ 56];
                middle -= value.0;
                end -= value.1;
            }
        }
        // Early promotions can exceed the full set.
        let phase = PHASE_WEIGHTS
            .iter()
            .map(|&(kind, weight)| position.kind(kind).count() as i32 * weight)
            .sum::<i32>()
            .min(FULL_PHASE);
        let white = (middle * phase + end * (FULL_PHASE - phase)) / FULL_PHASE;
        match position.side_to_move() {
            Color::White => white,
            Color::Black => -white,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(fen: &str) -> i32 {
        PieceSquares.evaluate(&fen.parse().expect(fen))
    }

    /// The same position with the colors exchanged.
    fn mirrored(fen: &str) -> String {
        let (board, rest) = fen.split_once(' ').unwrap();
        let flipped: Vec<String> = board
            .split('/')
            .rev()
            .map(|rank| rank.chars().map(swap_case).collect())
            .collect();
        let side = if rest.starts_with('w') { "b" } else { "w" };
        format!("{} {side} - - 0 1", flipped.join("/"))
    }

    fn swap_case(c: char) -> char {
        if c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c.to_ascii_uppercase()
        }
    }

    #[test]
    fn both_colors_are_judged_alike() {
        assert_eq!(score(crate::fen::START_FEN), 0);
        for fen in [
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w - - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
            "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w - - 1 8",
        ] {
            assert_ne!(score(fen), 0, "{fen}");
            assert_eq!(score(fen), score(&mirrored(fen)), "{fen}");
        }
    }

    #[test]
    fn prefers_sensible_squares() {
        for (better, worse) in [
            // A knight in the center to one in the corner.
            (
                "4k3/8/8/8/3N4/8/8/4K3 w - - 0 1",
                "4k3/8/8/8/8/8/8/N3K3 w - - 0 1",
            ),
            // With many pieces, a castled king to one that walked out.
            (
                "rnbq1rk1/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1RK1 w - - 0 1",
                "rnbq1rk1/pppppppp/8/8/4K3/8/PPPPPPPP/RNBQ1R2 w - - 0 1",
            ),
            // With only pawns, the opposite.
            (
                "4k3/pp6/8/8/4K3/8/PP6/8 w - - 0 1",
                "4k3/pp6/8/8/8/8/PP6/6K1 w - - 0 1",
            ),
            // A pawn about to promote to one at home.
            (
                "4k3/P7/8/8/8/8/8/4K3 w - - 0 1",
                "4k3/8/8/8/8/8/P7/4K3 w - - 0 1",
            ),
        ] {
            assert!(score(better) > score(worse), "{better} over {worse}");
        }
    }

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
