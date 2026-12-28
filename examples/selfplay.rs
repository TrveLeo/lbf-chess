//! Plays games of the current version against itself and stores the positions
//! as training samples (see src/sample.rs).
//!
//! Usage: cargo run --release --example selfplay -- <folder> <games> <seed>
//!
//! The folder gets one file of samples per batch of games, plus two files for
//! tools/watch.py: progress.jsonl, with one line of statistics per batch, and
//! games.pgn, with the latest game only. Batches that already have a file are
//! skipped, so an interrupted run goes on from where it stopped.
//!
//! Each game starts with 8 random half-moves; after that, every move gets the
//! same number of visited positions. A game depends only on its number and the
//! seed, so the same command always writes the same samples, on any computer.
//!
//! Left out: positions in check, positions where the best move captures or
//! promotes, and forced mates. There, calculation matters more than judgement.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use lbf_chess::engine::{Techniques, think};
use lbf_chess::game::{Game, Status};
use lbf_chess::position::Position;
use lbf_chess::sample::{Outcome, Sample};
use lbf_chess::san::san;
use lbf_chess::search::{Limits, MATE_RANGE, MAX_DEPTH};
use lbf_chess::table::Table;
use lbf_chess::types::{Color, Move};

const RANDOM_PLIES: usize = 8;
const NODES_PER_MOVE: u64 = 20_000;
/// Openings that already favor one side more than this are skipped.
const MAX_IMBALANCE: i32 = 300;
/// A side this far ahead for this many half-moves in a row wins the game.
const DECIDED: i32 = 1500;
const DECIDED_PLIES: u32 = 6;
/// Games never get this long, unless something is wrong.
const MAX_PLIES: usize = 1000;
const TABLE_MEGABYTES: usize = 8;
const BATCH: u64 = 500;
/// How often the game shown by tools/watch.py may change.
const SHOW_INTERVAL: Duration = Duration::from_secs(1);
/// Width of the columns of the score histogram, which ends at 10 of them.
const SCORE_STEP: i32 = 100;

/// SplitMix64.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A finished game.
struct Played {
    samples: Vec<Sample>,
    /// `None` is a draw.
    winner: Option<Color>,
    plies: u32,
    /// Sum of the depths reached, and how many searches there were.
    depths: u32,
    searches: u32,
    /// Moves with the comments that fastchess writes.
    text: String,
}

/// Counts over the games of a batch.
struct Statistics {
    samples: u64,
    white: u32,
    draws: u32,
    black: u32,
    plies: u32,
    depths: u32,
    searches: u32,
    /// Samples by number of pieces on the board.
    pieces: [u32; 33],
    /// Samples by score, from White's side, in columns of `SCORE_STEP`.
    scores: [u32; 21],
}

impl Statistics {
    fn new() -> Statistics {
        Statistics {
            samples: 0,
            white: 0,
            draws: 0,
            black: 0,
            plies: 0,
            depths: 0,
            searches: 0,
            pieces: [0; 33],
            scores: [0; 21],
        }
    }

    fn add(&mut self, game: &Played) {
        self.samples += game.samples.len() as u64;
        match game.winner {
            Some(Color::White) => self.white += 1,
            Some(Color::Black) => self.black += 1,
            None => self.draws += 1,
        }
        self.plies += game.plies;
        self.depths += game.depths;
        self.searches += game.searches;
        for sample in &game.samples {
            self.pieces[sample.pieces.len()] += 1;
            let score = match sample.side_to_move {
                Color::White => i32::from(sample.score),
                Color::Black => -i32::from(sample.score),
            };
            let column = (score as f32 / SCORE_STEP as f32).round() as i32;
            self.scores[(column.clamp(-10, 10) + 10) as usize] += 1;
        }
    }

    fn to_json(&self, first: u64, games: u64, goal: u64, seconds: f64) -> String {
        format!(
            "{{\"first\": {first}, \"games\": {games}, \"goal\": {goal}, \"seconds\": {seconds:.1}, \
             \"samples\": {}, \"white\": {}, \"draws\": {}, \"black\": {}, \"plies\": {}, \
             \"depth\": {:.2}, \"pieces\": {:?}, \"scores\": {:?}}}",
            self.samples,
            self.white,
            self.draws,
            self.black,
            self.plies,
            f64::from(self.depths) / f64::from(self.searches),
            self.pieces,
            self.scores,
        )
    }
}

fn random_opening(state: &mut u64, text: &mut String) -> Option<Game> {
    let mut game = Game::new(Position::start());
    for ply in 0..RANDOM_PLIES {
        let moves = game.position().legal_moves();
        if moves.is_empty() {
            return None;
        }
        let mv = moves[(random(state) % moves.len() as u64) as usize];
        write_move(text, &game, ply, mv, "book");
        game.play(mv);
    }
    (game.status() == Status::Ongoing).then_some(game)
}

fn write_move(text: &mut String, game: &Game, ply: usize, mv: Move, comment: &str) {
    if ply.is_multiple_of(2) {
        write!(text, "{}. ", ply / 2 + 1).expect("writing to a string");
    }
    let mv = san(game.position(), mv);
    write!(text, "{mv} {{{comment}}} ").expect("writing to a string");
}

/// `None` if the opening is not balanced.
fn play(state: &mut u64, number: u32, table: &mut Table) -> Option<Played> {
    let mut text = String::new();
    let mut game = random_opening(state, &mut text)?;
    table.clear();
    let stop = AtomicBool::new(false);
    let limits = Limits {
        nodes: Some(NODES_PER_MOVE),
        ..Limits::depth(MAX_DEPTH)
    };
    let mut kept: Vec<(Position, i32)> = Vec::new();
    let mut decided = 0;
    let (mut plies, mut depths, mut searches) = (RANDOM_PLIES as u32, 0, 0);
    // `None` is a draw.
    let mut winner = None;
    for ply in 0.. {
        assert!(ply < MAX_PLIES, "game {number} does not end");
        let side = game.position().side_to_move();
        match game.status() {
            Status::Ongoing => {}
            Status::Checkmate => {
                winner = Some(side.opposite());
                break;
            }
            _ => break,
        }
        let techniques = Techniques::default();
        let start = Instant::now();
        let report = think(&mut game, &limits, techniques, table, &stop, |_| {});
        let (mv, score) = (report.best?, report.score);
        depths += report.depth;
        searches += 1;
        if ply == 0 && score.abs() > MAX_IMBALANCE {
            return None;
        }
        decided = if score.abs() >= DECIDED {
            decided + 1
        } else {
            0
        };
        if score.abs() >= MATE_RANGE || decided == DECIDED_PLIES {
            winner = Some(if score > 0 { side } else { side.opposite() });
            break;
        }
        let position = game.position();
        if !position.in_check() && !position.is_forcing(mv) {
            kept.push((position.clone(), score));
        }
        let comment = format!(
            "{:+.2}/{} {:.3}s",
            f64::from(score) / 100.0,
            report.depth,
            start.elapsed().as_secs_f64()
        );
        write_move(&mut text, &game, ply + RANDOM_PLIES, mv, &comment);
        game.play(mv);
        plies += 1;
    }
    let outcome = |side: Color| match winner {
        None => Outcome::Draw,
        Some(winner) if winner == side => Outcome::Win,
        Some(_) => Outcome::Loss,
    };
    let samples = kept.iter().map(|(position, score)| {
        let outcome = outcome(position.side_to_move());
        Sample::new(position, *score as i16, outcome, number)
    });
    Some(Played {
        samples: samples.collect(),
        winner,
        plies,
        depths,
        searches,
        text,
    })
}

/// The game as a file that tools/watch.py can show.
fn to_pgn(game: &Played, number: u64) -> String {
    let result = match game.winner {
        Some(Color::White) => "1-0",
        Some(Color::Black) => "0-1",
        None => "1/2-1/2",
    };
    format!(
        "[Event \"Self-play\"]\n[Round \"{number}\"]\n[White \"{0}\"]\n[Black \"{0}\"]\n\
         [Result \"{result}\"]\n\n{1}{result}\n",
        lbf_chess::ENGINE_ID,
        game.text,
    )
}

/// Writes under another name first, so nobody ever reads half a file.
fn write_whole(path: &Path, content: &[u8]) {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, content).expect("cannot write to the folder");
    std::fs::rename(&partial, path).expect("cannot write to the folder");
}

fn play_batch(folder: &Path, first: u64, count: u64, seed: u64) -> (Vec<u8>, Statistics) {
    let next = AtomicU64::new(first);
    let games = Mutex::new((0..count).map(|_| None).collect::<Vec<_>>());
    let shown = Mutex::new(Instant::now());
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut table = Table::new(TABLE_MEGABYTES);
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    if number >= first + count {
                        break;
                    }
                    let mut state = seed ^ number.wrapping_mul(0xD6E8_FEB8_6659_FD93);
                    let game = loop {
                        if let Some(game) = play(&mut state, number as u32, &mut table) {
                            break game;
                        }
                    };
                    {
                        let mut shown = shown.lock().expect("no thread should fail");
                        if shown.elapsed() >= SHOW_INTERVAL {
                            *shown = Instant::now();
                            let pgn = to_pgn(&game, number + 1);
                            write_whole(&folder.join("games.pgn"), pgn.as_bytes());
                        }
                    }
                    let index = (number - first) as usize;
                    games.lock().expect("no thread should fail")[index] = Some(game);
                }
            });
        }
    });
    let mut statistics = Statistics::new();
    let mut bytes = Vec::new();
    for game in games.into_inner().expect("no thread should fail") {
        let game = game.expect("every game was played");
        statistics.add(&game);
        bytes.extend(game.samples.iter().flat_map(Sample::to_bytes));
    }
    (bytes, statistics)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, games, seed] = &args[..] else {
        panic!("usage: selfplay <folder> <games> <seed>");
    };
    let folder = Path::new(folder);
    let goal: u64 = games.parse().expect("the number of games must be a number");
    let seed: u64 = seed.parse().expect("the seed must be a number");
    std::fs::create_dir_all(folder).expect("cannot create the folder");

    for first in (0..goal).step_by(BATCH as usize) {
        let file = folder.join(format!("samples-{first:07}.bin"));
        if file.exists() {
            continue;
        }
        let count = BATCH.min(goal - first);
        let start = Instant::now();
        let (bytes, statistics) = play_batch(folder, first, count, seed);
        write_whole(&file, &bytes);
        let line = statistics.to_json(first, count, goal, start.elapsed().as_secs_f64());
        let mut progress = std::fs::File::options()
            .create(true)
            .append(true)
            .open(folder.join("progress.jsonl"))
            .expect("cannot write to the folder");
        writeln!(progress, "{line}").expect("cannot write to the folder");
        println!(
            "games {first} to {}: {} samples",
            first + count - 1,
            statistics.samples
        );
    }
}
