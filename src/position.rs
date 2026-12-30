//! A chess position: where the pieces are and what the rules remember.

use crate::attacks;
use crate::bitboard::Bitboard;
use crate::types::{Color, Move, MoveKind, Piece, PieceKind, Square};
use crate::zobrist;

/// Castling rights as a set of flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastlingRights(u8);

impl CastlingRights {
    pub const NONE: CastlingRights = CastlingRights(0);

    pub const fn king_side(color: Color) -> CastlingRights {
        CastlingRights(1 << (color.index() * 2))
    }

    pub const fn queen_side(color: Color) -> CastlingRights {
        CastlingRights(2 << (color.index() * 2))
    }

    pub const fn contains(self, other: CastlingRights) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn with(self, other: CastlingRights) -> CastlingRights {
        CastlingRights(self.0 | other.0)
    }

    const fn without(self, other: CastlingRights) -> CastlingRights {
        CastlingRights(self.0 & !other.0)
    }

    /// Rights lost when a piece leaves or lands on `square`.
    fn lost_at(square: Square) -> CastlingRights {
        let color = match square.rank() {
            0 => Color::White,
            7 => Color::Black,
            _ => return CastlingRights::NONE,
        };
        match square.file() {
            0 => CastlingRights::queen_side(color),
            4 => CastlingRights::queen_side(color).with(CastlingRights::king_side(color)),
            7 => CastlingRights::king_side(color),
            _ => CastlingRights::NONE,
        }
    }
}

/// What `unmake` needs and cannot work out from the move itself.
#[derive(Clone, Copy, Debug)]
pub struct Undo {
    captured: Option<Piece>,
    castling: CastlingRights,
    en_passant: Option<Square>,
    halfmove_clock: u16,
    fullmove_number: u16,
    hash: u64,
}

impl Undo {
    /// Hash of the position before the move.
    pub fn hash(&self) -> u64 {
        self.hash
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    board: [Option<Piece>; 64],
    by_color: [Bitboard; 2],
    by_kind: [Bitboard; 6],
    pub(crate) side_to_move: Color,
    pub(crate) castling: CastlingRights,
    /// The square behind a pawn that just advanced two squares, kept only if
    /// a legal en passant capture exists. This way, equal positions compare
    /// equal and have equal hashes, as the repetition rule needs.
    pub(crate) en_passant: Option<Square>,
    /// Half-moves since the last capture or pawn move.
    pub(crate) halfmove_clock: u16,
    pub(crate) fullmove_number: u16,
    hash: u64,
}

impl Position {
    pub(crate) fn empty() -> Position {
        Position {
            board: [None; 64],
            by_color: [Bitboard::EMPTY; 2],
            by_kind: [Bitboard::EMPTY; 6],
            side_to_move: Color::White,
            castling: CastlingRights::NONE,
            en_passant: None,
            halfmove_clock: 0,
            fullmove_number: 1,
            hash: 0,
        }
    }

    pub fn side_to_move(&self) -> Color {
        self.side_to_move
    }

    pub fn castling(&self) -> CastlingRights {
        self.castling
    }

    pub fn en_passant(&self) -> Option<Square> {
        self.en_passant
    }

    pub fn halfmove_clock(&self) -> u16 {
        self.halfmove_clock
    }

    pub fn hash(&self) -> u64 {
        self.hash
    }

    pub fn piece_on(&self, square: Square) -> Option<Piece> {
        self.board[square.index()]
    }

    pub fn occupied(&self) -> Bitboard {
        self.by_color[0] | self.by_color[1]
    }

    pub fn colored(&self, color: Color) -> Bitboard {
        self.by_color[color.index()]
    }

    pub fn kind(&self, kind: PieceKind) -> Bitboard {
        self.by_kind[kind.index()]
    }

    pub fn pieces(&self, color: Color, kind: PieceKind) -> Bitboard {
        self.colored(color) & self.kind(kind)
    }

    /// Panics if there is no such king; valid positions always have both.
    pub fn king_square(&self, color: Color) -> Square {
        self.pieces(color, PieceKind::King)
            .first()
            .expect("both kings are always on the board")
    }

    /// Pieces of `color` that attack `square`, if only `occupied` blocks.
    pub fn attackers(&self, color: Color, square: Square, occupied: Bitboard) -> Bitboard {
        let queens = self.kind(PieceKind::Queen);
        let straight = self.kind(PieceKind::Rook) | queens;
        let diagonal = self.kind(PieceKind::Bishop) | queens;
        let attackers = attacks::pawn(color.opposite(), square) & self.kind(PieceKind::Pawn)
            | attacks::knight(square) & self.kind(PieceKind::Knight)
            | attacks::king(square) & self.kind(PieceKind::King)
            | attacks::rook(square, occupied) & straight
            | attacks::bishop(square, occupied) & diagonal;
        attackers & self.colored(color)
    }

    /// Enemy pieces giving check to the side to move.
    pub fn checkers(&self) -> Bitboard {
        let us = self.side_to_move;
        self.attackers(us.opposite(), self.king_square(us), self.occupied())
    }

    pub fn in_check(&self) -> bool {
        !self.checkers().is_empty()
    }

    /// Whether the side to move may capture en passant from `from` to `target`
    /// without exposing its king. Two pawns leave their squares at once, so
    /// this looks at the board as it would be after the capture.
    pub(crate) fn en_passant_is_legal(&self, from: Square, target: Square) -> bool {
        let us = self.side_to_move;
        let captured = Bitboard::of(Square::at(target.file(), from.rank()));
        let occupied = (self.occupied() ^ Bitboard::of(from) ^ captured) | Bitboard::of(target);
        let attackers = self.attackers(us.opposite(), self.king_square(us), occupied);
        (attackers & !captured).is_empty()
    }

    /// Pawns of the side to move that attack the en passant `target`.
    pub(crate) fn en_passant_candidates(&self, target: Square) -> Bitboard {
        let us = self.side_to_move;
        attacks::pawn(us.opposite(), target) & self.pieces(us, PieceKind::Pawn)
    }

    /// Sets the en passant square, unless no legal capture uses it.
    pub(crate) fn set_en_passant(&mut self, target: Square) {
        let usable = self
            .en_passant_candidates(target)
            .any(|from| self.en_passant_is_legal(from, target));
        if usable {
            self.en_passant = Some(target);
            self.hash ^= zobrist::EN_PASSANT_FILE[usize::from(target.file())];
        }
    }

    pub(crate) fn put(&mut self, piece: Piece, square: Square) {
        self.board[square.index()] = Some(piece);
        self.by_color[piece.color.index()] |= Bitboard::of(square);
        self.by_kind[piece.kind.index()] |= Bitboard::of(square);
        self.hash ^= zobrist::piece(piece, square);
    }

    fn take(&mut self, square: Square) -> Option<Piece> {
        let piece = self.board[square.index()].take()?;
        self.by_color[piece.color.index()] ^= Bitboard::of(square);
        self.by_kind[piece.kind.index()] ^= Bitboard::of(square);
        self.hash ^= zobrist::piece(piece, square);
        Some(piece)
    }

    fn relocate(&mut self, from: Square, to: Square) {
        if let Some(piece) = self.take(from) {
            self.put(piece, to);
        }
    }

    /// Plays a move, which must be legal in this position.
    pub fn make(&mut self, mv: Move) -> Undo {
        let us = self.side_to_move;
        let mover = self.take(mv.from).expect("a legal move starts on a piece");
        let hash_before = self.hash ^ zobrist::piece(mover, mv.from);
        let captured = self.take(capture_square(mv));
        let undo = Undo {
            captured,
            castling: self.castling,
            en_passant: self.en_passant,
            halfmove_clock: self.halfmove_clock,
            fullmove_number: self.fullmove_number,
            hash: hash_before,
        };

        let kind = match mv.kind {
            MoveKind::Promotion(kind) => kind,
            _ => mover.kind,
        };
        self.put(Piece { color: us, kind }, mv.to);
        if mv.kind == MoveKind::Castle {
            let (rook_from, rook_to) = castling_rook(mv.to);
            self.relocate(rook_from, rook_to);
        }

        if mover.kind == PieceKind::Pawn || captured.is_some() {
            self.halfmove_clock = 0;
        } else {
            self.halfmove_clock = self.halfmove_clock.saturating_add(1);
        }
        if us == Color::Black {
            self.fullmove_number = self.fullmove_number.saturating_add(1);
        }

        self.hash ^= zobrist::CASTLING[usize::from(self.castling.0)];
        self.castling = self
            .castling
            .without(CastlingRights::lost_at(mv.from))
            .without(CastlingRights::lost_at(mv.to));
        self.hash ^= zobrist::CASTLING[usize::from(self.castling.0)];

        if let Some(old) = self.en_passant.take() {
            self.hash ^= zobrist::EN_PASSANT_FILE[usize::from(old.file())];
        }
        self.side_to_move = us.opposite();
        self.hash ^= zobrist::BLACK_TO_MOVE;
        if mv.kind == MoveKind::DoublePush {
            let passed = (mv.from.rank() + mv.to.rank()) / 2;
            self.set_en_passant(Square::at(mv.from.file(), passed));
        }
        undo
    }

    /// Takes back the last move, given what `make` returned for it.
    pub fn unmake(&mut self, mv: Move, undo: Undo) {
        let us = self.side_to_move.opposite();
        self.side_to_move = us;

        let moved = self.take(mv.to).expect("the moved piece is on its target");
        let kind = match mv.kind {
            MoveKind::Promotion(_) => PieceKind::Pawn,
            _ => moved.kind,
        };
        self.put(Piece { color: us, kind }, mv.from);
        if mv.kind == MoveKind::Castle {
            let (rook_from, rook_to) = castling_rook(mv.to);
            self.relocate(rook_to, rook_from);
        }
        if let Some(captured) = undo.captured {
            self.put(captured, capture_square(mv));
        }

        self.castling = undo.castling;
        self.en_passant = undo.en_passant;
        self.halfmove_clock = undo.halfmove_clock;
        self.fullmove_number = undo.fullmove_number;
        self.hash = undo.hash;
    }

    /// Gives the turn away without moving, which no rule of chess allows: only
    /// a search does it. The side to move must not be in check.
    pub(crate) fn pass(&mut self) -> Undo {
        let undo = Undo {
            captured: None,
            castling: self.castling,
            en_passant: self.en_passant,
            halfmove_clock: self.halfmove_clock,
            fullmove_number: self.fullmove_number,
            hash: self.hash,
        };
        self.halfmove_clock = self.halfmove_clock.saturating_add(1);
        if self.side_to_move == Color::Black {
            self.fullmove_number = self.fullmove_number.saturating_add(1);
        }
        if let Some(old) = self.en_passant.take() {
            self.hash ^= zobrist::EN_PASSANT_FILE[usize::from(old.file())];
        }
        self.side_to_move = self.side_to_move.opposite();
        self.hash ^= zobrist::BLACK_TO_MOVE;
        undo
    }

    /// Takes the turn back, given what `pass` returned.
    pub(crate) fn unpass(&mut self, undo: Undo) {
        self.side_to_move = self.side_to_move.opposite();
        self.en_passant = undo.en_passant;
        self.halfmove_clock = undo.halfmove_clock;
        self.fullmove_number = undo.fullmove_number;
        self.hash = undo.hash;
    }

    /// Whether a legal move captures or promotes, and so changes the material.
    pub fn is_forcing(&self, mv: Move) -> bool {
        self.piece_on(mv.to).is_some()
            || matches!(mv.kind, MoveKind::EnPassant | MoveKind::Promotion(_))
    }

    /// The hash computed from nothing; `hash` must always equal it.
    pub fn compute_hash(&self) -> u64 {
        let mut hash = zobrist::CASTLING[usize::from(self.castling.0)];
        for square in self.occupied() {
            if let Some(piece) = self.piece_on(square) {
                hash ^= zobrist::piece(piece, square);
            }
        }
        if self.side_to_move == Color::Black {
            hash ^= zobrist::BLACK_TO_MOVE;
        }
        if let Some(target) = self.en_passant {
            hash ^= zobrist::EN_PASSANT_FILE[usize::from(target.file())];
        }
        hash
    }

    pub(crate) fn refresh_hash(&mut self) {
        self.hash = self.compute_hash();
    }
}

pub(crate) fn capture_square(mv: Move) -> Square {
    match mv.kind {
        MoveKind::EnPassant => Square::at(mv.to.file(), mv.from.rank()),
        _ => mv.to,
    }
}

/// Where the rook starts and ends when the king castles to `king_to`.
pub(crate) fn castling_rook(king_to: Square) -> (Square, Square) {
    let rank = king_to.rank();
    if king_to.file() == 6 {
        (Square::at(7, rank), Square::at(5, rank))
    } else {
        (Square::at(0, rank), Square::at(3, rank))
    }
}
