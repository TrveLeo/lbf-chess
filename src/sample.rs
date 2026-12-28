//! Training samples: a position, the score a search gave it and how the game
//! ended. Each one takes 32 bytes in a file.

use crate::bitboard::Bitboard;
use crate::position::Position;
use crate::types::{Color, PieceKind, Square};

pub const SAMPLE_BYTES: usize = 32;

/// How a game ended for the side to move in the position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Loss,
    Draw,
    Win,
}

impl Outcome {
    /// 0, half or one point.
    pub fn points(self) -> f32 {
        self as u8 as f32 / 2.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Every piece with its square, from a1 to h8.
    pub pieces: Vec<(Square, Color, PieceKind)>,
    pub side_to_move: Color,
    /// In centipawns, from the side to move.
    pub score: i16,
    pub outcome: Outcome,
    /// Samples of the same game share this number, so that a whole game can be
    /// kept out of the training.
    pub game: u32,
}

impl Sample {
    pub fn new(position: &Position, score: i16, outcome: Outcome, game: u32) -> Sample {
        let pieces = position.occupied().into_iter().filter_map(|square| {
            let piece = position.piece_on(square)?;
            Some((square, piece.color, piece.kind))
        });
        Sample {
            pieces: pieces.collect(),
            side_to_move: position.side_to_move(),
            score,
            outcome,
            game,
        }
    }

    /// Bytes 0 to 7: occupied squares. 8 to 23: one piece in each half byte, in
    /// the order of the squares. 24 and 25: score. 26: outcome. 27: side to
    /// move. 28 to 31: game. Numbers are little-endian.
    pub fn to_bytes(&self) -> [u8; SAMPLE_BYTES] {
        let mut bytes = [0; SAMPLE_BYTES];
        let mut occupied = 0u64;
        for (index, &(square, color, kind)) in self.pieces.iter().enumerate() {
            occupied |= 1 << square.index();
            let code = (color.index() * 6 + kind.index()) as u8;
            bytes[8 + index / 2] |= code << (index % 2 * 4);
        }
        bytes[..8].copy_from_slice(&occupied.to_le_bytes());
        bytes[24..26].copy_from_slice(&self.score.to_le_bytes());
        bytes[26] = self.outcome as u8;
        bytes[27] = self.side_to_move.index() as u8;
        bytes[28..].copy_from_slice(&self.game.to_le_bytes());
        bytes
    }

    /// `None` if the bytes are not a sample.
    pub fn from_bytes(bytes: &[u8; SAMPLE_BYTES]) -> Option<Sample> {
        let color = |index| (index < 2).then(|| [Color::White, Color::Black][index]);
        let occupied = u64::from_le_bytes(bytes[..8].try_into().ok()?);
        if occupied.count_ones() > 32 {
            return None;
        }
        let mut pieces = Vec::with_capacity(32);
        for square in Bitboard(occupied) {
            let index = pieces.len();
            let code = usize::from(bytes[8 + index / 2] >> (index % 2 * 4) & 15);
            pieces.push((square, color(code / 6)?, PieceKind::ALL[code % 6]));
        }
        Some(Sample {
            pieces,
            side_to_move: color(usize::from(bytes[27]))?,
            score: i16::from_le_bytes(bytes[24..26].try_into().ok()?),
            outcome: match bytes[26] {
                0 => Outcome::Loss,
                1 => Outcome::Draw,
                2 => Outcome::Win,
                _ => return None,
            },
            game: u32::from_le_bytes(bytes[28..].try_into().ok()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_survive_being_written_and_read() {
        for (fen, score, outcome) in [
            (crate::fen::START_FEN, 0, Outcome::Draw),
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1",
                -1234,
                Outcome::Win,
            ),
            ("8/8/4k3/8/2Q5/4K3/8/3r4 b - - 0 60", 321, Outcome::Loss),
        ] {
            let position: Position = fen.parse().unwrap();
            let sample = Sample::new(&position, score, outcome, 123_456);
            assert_eq!(sample.pieces.len() as u32, position.occupied().count());
            assert_eq!(Sample::from_bytes(&sample.to_bytes()), Some(sample));
        }
    }

    #[test]
    fn broken_samples_are_refused() {
        let position = Position::start();
        let bytes = Sample::new(&position, 0, Outcome::Draw, 0).to_bytes();
        for (index, value) in [(8, 0xFF), (26, 3), (27, 2)] {
            let mut broken = bytes;
            broken[index] = value;
            assert_eq!(Sample::from_bytes(&broken), None, "byte {index}");
        }
        assert_eq!(Sample::from_bytes(&[0xFF; SAMPLE_BYTES]), None);
        assert_eq!(Outcome::Win.points(), 1.0);
        assert_eq!(Outcome::Draw.points(), 0.5);
    }
}
