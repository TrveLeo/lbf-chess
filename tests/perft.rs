//! Known perft totals. Each position is a separate test so they run in parallel.

use lbf_chess::perft::perft;

fn check(fen: &str, depth: u32, expected: u64) {
    let mut position = fen.parse().expect(fen);
    assert_eq!(perft(&mut position, depth), expected, "{fen}");
}

const START: &str = lbf_chess::fen::START_FEN;

#[test]
fn start_depth_5() {
    check(START, 5, 4_865_609);
}

#[test]
fn start_depth_6() {
    check(START, 6, 119_060_324);
}

#[test]
fn castling_and_pins() {
    let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
    check(fen, 4, 4_085_603);
}

#[test]
fn en_passant_endgame() {
    check("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 6, 11_030_083);
}

#[test]
fn promotions() {
    let fen = "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1";
    check(fen, 5, 15_833_292);
}

#[test]
fn mixed_tactics() {
    let fen = "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8";
    check(fen, 4, 2_103_487);
}
