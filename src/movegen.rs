//! Legal move generation.
//!
//! Checks and pins are worked out first, so every generated move is legal and
//! nothing has to be played and taken back to verify it.

use std::ops::{Deref, DerefMut};

use crate::attacks;
use crate::bitboard::Bitboard;
use crate::position::{CastlingRights, Position};
use crate::types::{Color, Move, MoveKind, PieceKind, Square};

/// No position reachable from a valid `Position` has more than 218 moves.
const MAX_MOVES: usize = 256;

const PROMOTIONS: [PieceKind; 4] = [
    PieceKind::Queen,
    PieceKind::Rook,
    PieceKind::Bishop,
    PieceKind::Knight,
];

/// A list of moves that lives on the stack. Use it as a slice.
pub struct MoveList {
    moves: [Move; MAX_MOVES],
    len: usize,
}

impl MoveList {
    fn new() -> MoveList {
        let filler = Move {
            from: Square::new(0),
            to: Square::new(0),
            kind: MoveKind::Normal,
        };
        MoveList {
            moves: [filler; MAX_MOVES],
            len: 0,
        }
    }

    fn push(&mut self, from: Square, to: Square, kind: MoveKind) {
        self.moves[self.len] = Move { from, to, kind };
        self.len += 1;
    }

    fn push_all(&mut self, from: Square, targets: Bitboard) {
        for to in targets {
            self.push(from, to, MoveKind::Normal);
        }
    }
}

impl Deref for MoveList {
    type Target = [Move];

    fn deref(&self) -> &[Move] {
        &self.moves[..self.len]
    }
}

impl DerefMut for MoveList {
    fn deref_mut(&mut self) -> &mut [Move] {
        &mut self.moves[..self.len]
    }
}

impl Position {
    /// Every legal move for the side to move.
    pub fn legal_moves(&self) -> MoveList {
        let mut list = MoveList::new();
        let us = self.side_to_move();
        let king = self.king_square(us);
        let checkers = self.checkers();

        self.king_moves(&mut list, king);
        // In check, other pieces must capture the checker or block its path.
        let targets = match checkers.count() {
            0 => {
                self.castling_moves(&mut list, king);
                Bitboard::ALL
            }
            1 => checkers.fold(Bitboard::EMPTY, |all, checker| {
                all | attacks::between(king, checker) | Bitboard::of(checker)
            }),
            _ => return list,
        };

        let pinned = self.pinned(king);
        // A pinned piece may only move along the line of its pin.
        let allowed = |from: Square| {
            if pinned.contains(from) {
                targets & attacks::line(king, from)
            } else {
                targets
            }
        };
        self.piece_moves(&mut list, allowed);
        self.pawn_moves(&mut list, allowed);
        self.en_passant_moves(&mut list);
        list
    }

    /// Finds a legal move by its UCI text, such as `e2e4` or `a7a8q`.
    pub fn find_move(&self, uci: &str) -> Option<Move> {
        self.legal_moves()
            .iter()
            .copied()
            .find(|mv| mv.to_string() == uci)
    }

    /// Our pieces that alone shield our king from an enemy slider.
    fn pinned(&self, king: Square) -> Bitboard {
        let us = self.side_to_move();
        let queens = self.kind(PieceKind::Queen);
        let straight = self.kind(PieceKind::Rook) | queens;
        let diagonal = self.kind(PieceKind::Bishop) | queens;
        let snipers = attacks::rook(king, Bitboard::EMPTY) & straight
            | attacks::bishop(king, Bitboard::EMPTY) & diagonal;

        let mut pinned = Bitboard::EMPTY;
        for sniper in snipers & self.colored(us.opposite()) {
            let shield = attacks::between(king, sniper) & self.occupied();
            if shield.count() == 1 {
                pinned |= shield & self.colored(us);
            }
        }
        pinned
    }

    fn is_attacked(&self, square: Square, occupied: Bitboard) -> bool {
        let them = self.side_to_move().opposite();
        !self.attackers(them, square, occupied).is_empty()
    }

    fn king_moves(&self, list: &mut MoveList, king: Square) {
        // The king must not hide behind itself from a slider.
        let occupied = self.occupied() ^ Bitboard::of(king);
        for to in attacks::king(king) & !self.colored(self.side_to_move()) {
            if !self.is_attacked(to, occupied) {
                list.push(king, to, MoveKind::Normal);
            }
        }
    }

    /// Assumes the king is not in check.
    fn castling_moves(&self, list: &mut MoveList, king: Square) {
        let us = self.side_to_move();
        let occupied = self.occupied();
        // Files of the rook, of the king's path and of its target.
        for (right, rook, path, target) in [
            (CastlingRights::king_side(us), 7, 5, 6),
            (CastlingRights::queen_side(us), 0, 3, 2),
        ] {
            if !self.castling().contains(right) {
                continue;
            }
            let rank = king.rank();
            let rook = Square::at(rook, rank);
            let path = Square::at(path, rank);
            let target = Square::at(target, rank);
            if (attacks::between(king, rook) & occupied).is_empty()
                && !self.is_attacked(path, occupied)
                && !self.is_attacked(target, occupied)
            {
                list.push(king, target, MoveKind::Castle);
            }
        }
    }

    fn piece_moves(&self, list: &mut MoveList, allowed: impl Fn(Square) -> Bitboard) {
        let us = self.side_to_move();
        let occupied = self.occupied();
        let not_ours = !self.colored(us);

        for from in self.pieces(us, PieceKind::Knight) {
            list.push_all(from, attacks::knight(from) & not_ours & allowed(from));
        }
        let queens = self.pieces(us, PieceKind::Queen);
        for from in self.pieces(us, PieceKind::Bishop) | queens {
            list.push_all(
                from,
                attacks::bishop(from, occupied) & not_ours & allowed(from),
            );
        }
        for from in self.pieces(us, PieceKind::Rook) | queens {
            list.push_all(
                from,
                attacks::rook(from, occupied) & not_ours & allowed(from),
            );
        }
    }

    fn pawn_moves(&self, list: &mut MoveList, allowed: impl Fn(Square) -> Bitboard) {
        let us = self.side_to_move();
        let occupied = self.occupied();
        let enemies = self.colored(us.opposite());
        let (start_rank, last_rank) = match us {
            Color::White => (1, 7),
            Color::Black => (6, 0),
        };
        let ahead = |square: Square| match us {
            Color::White => Square::at(square.file(), square.rank() + 1),
            Color::Black => Square::at(square.file(), square.rank() - 1),
        };

        for from in self.pieces(us, PieceKind::Pawn) {
            let allowed = allowed(from);
            let mut targets = attacks::pawn(us, from) & enemies;
            let one = ahead(from);
            if !occupied.contains(one) {
                targets |= Bitboard::of(one);
                if from.rank() == start_rank {
                    let two = ahead(one);
                    if !occupied.contains(two) && allowed.contains(two) {
                        list.push(from, two, MoveKind::DoublePush);
                    }
                }
            }
            for to in targets & allowed {
                if to.rank() == last_rank {
                    for kind in PROMOTIONS {
                        list.push(from, to, MoveKind::Promotion(kind));
                    }
                } else {
                    list.push(from, to, MoveKind::Normal);
                }
            }
        }
    }

    fn en_passant_moves(&self, list: &mut MoveList) {
        if let Some(target) = self.en_passant() {
            for from in self.en_passant_candidates(target) {
                if self.en_passant_is_legal(from, target) {
                    list.push(from, target, MoveKind::EnPassant);
                }
            }
        }
    }
}
