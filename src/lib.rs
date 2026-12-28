//! LBF Chess: a from-scratch chess engine used as an open lab for experiments.

pub mod attacks;
pub mod bench;
pub mod bitboard;
pub mod engine;
pub mod eval;
pub mod fen;
pub mod game;
pub mod movegen;
pub mod network;
pub mod ordering;
pub mod perft;
pub mod position;
pub mod sample;
pub mod san;
pub mod search;
pub mod table;
pub mod time;
pub mod types;
pub mod uci;
pub mod zobrist;

/// Engine name and version, as shown to users.
pub const ENGINE_ID: &str = concat!("LBF Chess ", env!("CARGO_PKG_VERSION"));
