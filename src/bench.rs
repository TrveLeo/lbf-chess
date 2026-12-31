//! Searches fixed positions. The total of visited positions identifies the
//! engine's behavior: if it changes, the search or the evaluation changed.

use std::sync::atomic::AtomicBool;

use crate::engine::{self, Techniques};
use crate::game::Game;
use crate::search::Limits;
use crate::table::Table;

const DEPTH: u32 = 5;

const POSITIONS: [&str; 10] = [
    crate::fen::START_FEN,
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
    "rnbqkb1r/ppp2ppp/4pn2/3p4/2PP4/2N5/PP2PPPP/R1BQKBNR w KQkq - 2 4",
    "4rrk1/pp3ppp/2p5/3p4/3P4/2P5/PP3PPP/R3R1K1 b - - 0 18",
    "8/5pk1/6p1/3p4/3P4/6P1/5PK1/8 w - - 0 40",
    "8/8/4k3/8/2Q5/4K3/8/3r4 b - - 0 60",
];

/// Total of positions visited, with a transposition table of `megabytes`.
pub fn bench(megabytes: usize, techniques: Techniques) -> u64 {
    let mut table = Table::new(megabytes);
    let stop = AtomicBool::new(false);
    POSITIONS
        .iter()
        .map(|fen| {
            table.clear();
            let position = fen.parse().expect("bench positions are valid");
            let limits = Limits::depth(DEPTH);
            let mut game = Game::new(position);
            engine::think(&mut game, &limits, techniques, &mut table, &stop, |_| {}).nodes
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Techniques must not change the engine while they are off, so these
    /// totals only change when a version adopts a technique, or a new network:
    /// the engine has only the latest one, so versions 1.3.0 to 1.3.2, which
    /// used the first, are no longer here.
    #[test]
    fn each_technique_keeps_its_total() {
        let version_1_0 = Techniques::NONE;
        assert_eq!(bench(engine::DEFAULT_HASH, version_1_0), 942_344);
        let version_1_1 = Techniques {
            history: true,
            ..Techniques::NONE
        };
        assert_eq!(bench(engine::DEFAULT_HASH, version_1_1), 864_294);
        let version_1_2 = Techniques {
            lmr: true,
            ..version_1_1
        };
        assert_eq!(bench(engine::DEFAULT_HASH, version_1_2), 385_200);
        let network = Techniques {
            nnue: true,
            ..version_1_2
        };
        assert_eq!(bench(engine::DEFAULT_HASH, network), 238_548);
        let repetition = Techniques {
            repetition: true,
            ..network
        };
        assert_eq!(bench(engine::DEFAULT_HASH, repetition), 238_546);
        let lone_king = Techniques {
            lone_king: true,
            ..repetition
        };
        assert_eq!(bench(engine::DEFAULT_HASH, lone_king), 238_526);
        let null_move = Techniques {
            null_move: true,
            ..lone_king
        };
        assert_eq!(bench(engine::DEFAULT_HASH, null_move), 222_805);
        let pvs = Techniques {
            pvs: true,
            ..null_move
        };
        assert_eq!(bench(engine::DEFAULT_HASH, pvs), 165_571);
        assert_eq!(pvs, Techniques::default());
    }

    #[test]
    fn techniques_give_repeatable_results() {
        const COMBINATIONS: usize = 1 << Techniques::NAMES.len();
        // These positions hardly ever repeat or lead to a lone king, so the
        // techniques about that may leave the total as it was.
        let is_rare = |name: &str| ["Repetition", "LoneKing"].contains(&name);
        let has_rare = |bits: usize| {
            let mut names = Techniques::NAMES.into_iter().enumerate();
            names.any(|(index, name)| is_rare(name) && bits >> index & 1 != 0)
        };
        let total = |bits: usize| {
            let mut techniques = Techniques::NONE;
            for (index, name) in Techniques::NAMES.into_iter().enumerate() {
                *techniques.switch(name).unwrap() = bits >> index & 1 != 0;
            }
            let total = bench(16, techniques);
            assert_eq!(total, bench(16, techniques), "{techniques:?}");
            total
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let totals = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism().map_or(1, |count| count.get()) {
                scope.spawn(|| {
                    loop {
                        let bits = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if bits >= COMBINATIONS {
                            break;
                        }
                        let total = total(bits);
                        if !has_rare(bits) {
                            totals.lock().unwrap().push(total);
                        }
                    }
                });
            }
        });
        let mut totals = totals.into_inner().unwrap();
        totals.sort();
        totals.dedup();
        assert_eq!(
            totals.len(),
            COMBINATIONS / 4,
            "each combination should search differently"
        );
    }
}
