//! LBF Chess: a from-scratch chess engine used as an open lab for experiments.

pub mod attacks;
pub mod bitboard;
pub mod fen;
pub mod game;
pub mod movegen;
pub mod perft;
pub mod position;
pub mod types;
pub mod zobrist;

/// Engine name and version, as shown to users.
pub const ENGINE_ID: &str = concat!("LBF Chess ", env!("CARGO_PKG_VERSION"));
