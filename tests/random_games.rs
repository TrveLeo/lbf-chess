//! Plays random games and compares our rules with an independent library.

use lbf_chess::game::{Game, Status};
use lbf_chess::types::MoveKind;

const SEED: u64 = 20_261_226;
const POSITIONS: usize = 50_000;
const STARTS: [&str; 6] = [
    lbf_chess::fen::START_FEN,
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "4k3/pppppppp/8/8/8/8/PPPPPPPP/4K3 w - - 0 1",
    // Every pawn advance by two squares allows en passant.
    "4k3/p1p1p1p1/8/1P1P1P1P/1p1p1p1p/8/P1P1P1P1/4K3 w - - 0 1",
];

/// Small deterministic generator (SplitMix64), so failures can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % limit as u64) as usize
    }
}

fn library_moves(fen: &str) -> Vec<String> {
    let board: cozy_chess::Board = fen.parse().expect(fen);
    let mut moves = Vec::new();
    board.generate_moves(|group| {
        for mv in group {
            moves.push(cozy_chess::util::display_uci_move(&board, mv).to_string());
        }
        false
    });
    moves.sort();
    moves
}

#[test]
fn random_games_match_the_reference_library() {
    let mut random = Random(SEED);
    let (mut castles, mut en_passants, mut promotions, mut checks) = (0, 0, 0, 0);
    let mut positions = 0;
    let mut games = 0;

    while positions < POSITIONS {
        let mut game = Game::new(STARTS[games % STARTS.len()].parse().unwrap());
        games += 1;
        loop {
            let position = game.position();
            let fen = position.to_string();
            let moves = position.legal_moves();
            positions += 1;
            checks += usize::from(position.in_check());

            let mut ours: Vec<String> = moves.iter().map(|mv| mv.to_string()).collect();
            ours.sort();
            assert_eq!(ours, library_moves(&fen), "{fen}");
            assert_eq!(fen.parse().as_ref(), Ok(position), "{fen}");

            let mut copy = position.clone();
            for &mv in moves.iter() {
                let undo = copy.make(mv);
                assert_eq!(copy.hash(), copy.compute_hash(), "{fen} {mv}");
                copy.unmake(mv, undo);
                assert_eq!(&copy, position, "{fen} {mv}");
                match mv.kind {
                    MoveKind::Castle => castles += 1,
                    MoveKind::EnPassant => en_passants += 1,
                    MoveKind::Promotion(_) => promotions += 1,
                    _ => {}
                }
            }

            if game.status() != Status::Ongoing {
                break;
            }
            game.play(moves[random.below(moves.len())]);
        }
    }

    println!(
        "{positions} positions, {games} games, {checks} checks, \
         {castles} castles, {en_passants} en passant, {promotions} promotions"
    );
    // The comparison only means something if the special rules came up.
    assert!(castles > 100 && en_passants > 100 && promotions > 100 && checks > 100);
}
