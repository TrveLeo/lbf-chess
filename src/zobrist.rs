//! Fixed random keys that are combined into a position's hash.

use crate::types::{Piece, Square};

pub static PIECES: [[[u64; 64]; 6]; 2] = KEYS.0;
pub static CASTLING: [u64; 16] = KEYS.1;
pub static EN_PASSANT_FILE: [u64; 8] = KEYS.2;
pub static BLACK_TO_MOVE: u64 = KEYS.3;

type Keys = ([[[u64; 64]; 6]; 2], [u64; 16], [u64; 8], u64);
const KEYS: Keys = generate();

/// SplitMix64: advances `state` and returns the new state and an output.
const fn next(state: u64) -> (u64, u64) {
    let state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (state, z ^ (z >> 31))
}

const fn generate() -> Keys {
    let mut state = 2026;
    let mut pieces = [[[0; 64]; 6]; 2];
    let mut castling = [0; 16];
    let mut files = [0; 8];

    let mut i = 0;
    while i < 2 * 6 * 64 {
        (state, pieces[i / 384][i / 64 % 6][i % 64]) = next(state);
        i += 1;
    }
    i = 0;
    while i < 16 {
        (state, castling[i]) = next(state);
        i += 1;
    }
    i = 0;
    while i < 8 {
        (state, files[i]) = next(state);
        i += 1;
    }
    (pieces, castling, files, next(state).1)
}

pub fn piece(piece: Piece, square: Square) -> u64 {
    PIECES[piece.color.index()][piece.kind.index()][square.index()]
}
