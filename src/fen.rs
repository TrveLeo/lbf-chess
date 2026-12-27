//! Reading and writing positions as FEN text.

use std::fmt;
use std::str::FromStr;

use crate::bitboard::Bitboard;
use crate::position::{CastlingRights, Position};
use crate::types::{Color, Piece, PieceKind, Square};

pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

const CASTLING_LETTERS: [(char, CastlingRights); 4] = [
    ('K', CastlingRights::king_side(Color::White)),
    ('Q', CastlingRights::queen_side(Color::White)),
    ('k', CastlingRights::king_side(Color::Black)),
    ('q', CastlingRights::queen_side(Color::Black)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FenError {
    FieldCount,
    Board,
    SideToMove,
    Castling,
    EnPassant,
    Counter,
    /// Each side needs exactly one king.
    Kings,
    /// More pieces than any game can produce, or a pawn on the first or last rank.
    Pieces,
    /// The side that just moved left its king in check.
    OpponentInCheck,
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FenError::FieldCount => "expected 4 or 6 fields",
            FenError::Board => "invalid piece placement",
            FenError::SideToMove => "side to move must be w or b",
            FenError::Castling => "invalid castling rights",
            FenError::EnPassant => "invalid en passant square",
            FenError::Counter => "invalid move counter",
            FenError::Kings => "each side needs exactly one king",
            FenError::Pieces => "impossible set of pieces",
            FenError::OpponentInCheck => "the side not to move is in check",
        })
    }
}

impl std::error::Error for FenError {}

impl Position {
    pub fn start() -> Position {
        START_FEN.parse().expect("the starting FEN is valid")
    }
}

/// Accepts the usual 6 fields, or 4 without the move counters.
impl FromStr for Position {
    type Err = FenError;

    fn from_str(fen: &str) -> Result<Position, FenError> {
        let fields: Vec<&str> = fen.split_whitespace().collect();
        let (board, side, castling, en_passant, halfmove, fullmove) = match fields[..] {
            [a, b, c, d] => (a, b, c, d, "0", "1"),
            [a, b, c, d, e, f] => (a, b, c, d, e, f),
            _ => return Err(FenError::FieldCount),
        };

        let mut position = Position::empty();
        parse_board(&mut position, board)?;
        check_pieces(&position)?;
        position.side_to_move = match side {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(FenError::SideToMove),
        };
        position.castling = parse_castling(&position, castling)?;
        position.halfmove_clock = halfmove.parse().map_err(|_| FenError::Counter)?;
        position.fullmove_number = fullmove.parse().map_err(|_| FenError::Counter)?;
        if position.fullmove_number == 0 {
            // Some programs write 0 here; the first move is number 1.
            position.fullmove_number = 1;
        }

        let us = position.side_to_move;
        let their_king = position.king_square(us.opposite());
        if !position
            .attackers(us, their_king, position.occupied())
            .is_empty()
        {
            return Err(FenError::OpponentInCheck);
        }

        position.refresh_hash();
        if en_passant != "-" {
            let target = parse_en_passant(&position, en_passant)?;
            position.set_en_passant(target);
        }
        Ok(position)
    }
}

fn parse_board(position: &mut Position, board: &str) -> Result<(), FenError> {
    let ranks: Vec<&str> = board.split('/').collect();
    if ranks.len() != 8 {
        return Err(FenError::Board);
    }
    for (rank, text) in (0..8).rev().zip(ranks) {
        let mut file = 0;
        for c in text.chars() {
            if let Some(gap @ 1..=8) = c.to_digit(10) {
                file += gap as u8;
            } else {
                let piece = Piece::from_fen_char(c).ok_or(FenError::Board)?;
                if file >= 8 {
                    return Err(FenError::Board);
                }
                position.put(piece, Square::at(file, rank));
                file += 1;
            }
            if file > 8 {
                return Err(FenError::Board);
            }
        }
        if file != 8 {
            return Err(FenError::Board);
        }
    }
    Ok(())
}

fn check_pieces(position: &Position) -> Result<(), FenError> {
    const EDGE_RANKS: Bitboard = Bitboard(0xFF00_0000_0000_00FF);
    if !(position.kind(PieceKind::Pawn) & EDGE_RANKS).is_empty() {
        return Err(FenError::Pieces);
    }
    for color in [Color::White, Color::Black] {
        let count = |kind| position.pieces(color, kind).count();
        if count(PieceKind::King) != 1 {
            return Err(FenError::Kings);
        }
        // Every piece beyond the initial set must have been a pawn.
        let promoted = count(PieceKind::Knight).saturating_sub(2)
            + count(PieceKind::Bishop).saturating_sub(2)
            + count(PieceKind::Rook).saturating_sub(2)
            + count(PieceKind::Queen).saturating_sub(1);
        if count(PieceKind::Pawn) + promoted > 8 {
            return Err(FenError::Pieces);
        }
    }
    Ok(())
}

fn parse_castling(position: &Position, text: &str) -> Result<CastlingRights, FenError> {
    let mut rights = CastlingRights::NONE;
    if text == "-" {
        return Ok(rights);
    }
    for c in text.chars() {
        let &(_, right) = CASTLING_LETTERS
            .iter()
            .find(|(letter, _)| *letter == c)
            .ok_or(FenError::Castling)?;
        let color = if c.is_ascii_uppercase() {
            Color::White
        } else {
            Color::Black
        };
        let rank = if color == Color::White { 0 } else { 7 };
        let rook_file = if c.eq_ignore_ascii_case(&'k') { 7 } else { 0 };
        let king = Piece {
            color,
            kind: PieceKind::King,
        };
        let rook = Piece {
            color,
            kind: PieceKind::Rook,
        };
        if position.piece_on(Square::at(4, rank)) != Some(king)
            || position.piece_on(Square::at(rook_file, rank)) != Some(rook)
        {
            return Err(FenError::Castling);
        }
        rights = rights.with(right);
    }
    Ok(rights)
}

fn parse_en_passant(position: &Position, text: &str) -> Result<Square, FenError> {
    let target: Square = text.parse().map_err(|_| FenError::EnPassant)?;
    let them = position.side_to_move.opposite();
    // The pawn started on `origin`, passed over `target` and stands on `pawn`.
    let (origin_rank, target_rank, pawn_rank) = match them {
        Color::White => (1, 2, 3),
        Color::Black => (6, 5, 4),
    };
    let on_file = |rank| position.piece_on(Square::at(target.file(), rank));
    let pawn = Piece {
        color: them,
        kind: PieceKind::Pawn,
    };
    if target.rank() != target_rank
        || on_file(origin_rank).is_some()
        || on_file(target_rank).is_some()
        || on_file(pawn_rank) != Some(pawn)
    {
        return Err(FenError::EnPassant);
    }
    Ok(target)
}

/// Writes the position as FEN. The en passant square appears only if a legal
/// capture uses it.
impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for rank in (0..8).rev() {
            let mut gap = 0;
            for file in 0..8 {
                match self.piece_on(Square::at(file, rank)) {
                    None => gap += 1,
                    Some(piece) => {
                        if gap > 0 {
                            write!(f, "{gap}")?;
                            gap = 0;
                        }
                        write!(f, "{}", piece.fen_char())?;
                    }
                }
            }
            if gap > 0 {
                write!(f, "{gap}")?;
            }
            if rank > 0 {
                f.write_str("/")?;
            }
        }

        f.write_str(match self.side_to_move {
            Color::White => " w ",
            Color::Black => " b ",
        })?;
        if self.castling == CastlingRights::NONE {
            f.write_str("-")?;
        }
        for (letter, right) in CASTLING_LETTERS {
            if self.castling.contains(right) {
                write!(f, "{letter}")?;
            }
        }
        match self.en_passant {
            Some(target) => write!(f, " {target}")?,
            None => f.write_str(" -")?,
        }
        write!(f, " {} {}", self.halfmove_clock, self.fullmove_number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_fens_round_trip() {
        for fen in [
            START_FEN,
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
            "8/8/8/4k3/8/8/8/4K2R b K - 42 77",
        ] {
            let position: Position = fen.parse().unwrap();
            assert_eq!(position.to_string(), fen);
            assert_eq!(position.hash(), position.compute_hash());
        }
    }

    #[test]
    fn missing_counters_get_defaults() {
        let position: Position = "4k3/8/8/8/8/8/8/4K3 w - -".parse().unwrap();
        assert_eq!(position.to_string(), "4k3/8/8/8/8/8/8/4K3 w - - 0 1");
    }

    #[test]
    fn unusable_en_passant_square_is_dropped() {
        // No black pawn can reach e3.
        let far = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
        assert_eq!(far.parse::<Position>().unwrap().en_passant(), None);
        // Capturing would open the rank between the black king and the rook.
        let pinned = "8/8/8/8/k2pP2R/8/8/4K3 b - e3 0 1";
        assert_eq!(pinned.parse::<Position>().unwrap().en_passant(), None);
    }

    #[test]
    fn invalid_fens_are_rejected() {
        for (fen, error) in [
            ("", FenError::FieldCount),
            ("8/8/8/8/8/8/8/8 w - -", FenError::Kings),
            ("4k3/8/8/8/8/8/8 w - -", FenError::Board),
            ("4k3/9/8/8/8/8/8/4K3 w - -", FenError::Board),
            ("4k3/7/8/8/8/8/8/4K3 w - -", FenError::Board),
            ("4k3/ppppppppp/8/8/8/8/8/4K3 w - -", FenError::Board),
            ("4k3/8/8/8/8/8/8/4KX2 w - -", FenError::Board),
            ("4k3/8/8/8/8/8/8/4K3 x - -", FenError::SideToMove),
            ("4k3/8/8/8/8/8/8/4K3 w K -", FenError::Castling),
            ("4k3/8/8/8/8/8/8/4K3 w - e4", FenError::EnPassant),
            ("4k3/8/8/8/8/8/8/4K3 w - e6", FenError::EnPassant),
            ("4k3/8/8/8/8/8/8/4K3 w - - x 1", FenError::Counter),
            ("P3k3/8/8/8/8/8/8/4K3 w - -", FenError::Pieces),
            ("4k3/8/8/8/QQ6/QQQQQQQQ/8/4K3 b - -", FenError::Pieces),
            ("4k3/8/8/8/8/8/8/4RK2 w - -", FenError::OpponentInCheck),
        ] {
            assert_eq!(fen.parse::<Position>(), Err(error), "{fen}");
        }
    }
}
