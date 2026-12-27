//! UCI: the text protocol chess programs use to talk to engines.

use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine::{self, DEFAULT_DEPTH};
use crate::game::Game;
use crate::position::Position;
use crate::search::{MAX_DEPTH, Report, mate_in};

/// Reads commands until `quit` or the end of the input.
pub fn run(input: impl BufRead) {
    let mut game = Game::new(Position::start());
    let mut running: Option<Running> = None;

    for line in input.lines() {
        let Ok(line) = line else { break };
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&command, args)) = words.split_first() else {
            continue;
        };
        match command {
            "uci" => {
                println!("id name {}", crate::ENGINE_ID);
                println!("id author the LBF Chess authors");
                println!("uciok");
            }
            "isready" => println!("readyok"),
            "ucinewgame" => {
                stop(&mut running);
                game = Game::new(Position::start());
            }
            "position" => match parse_position(args) {
                Ok(new) => game = new,
                Err(message) => println!("info string {message}"),
            },
            "go" => {
                stop(&mut running);
                running = Some(Running::start(game.clone(), Limits::parse(args)));
            }
            "stop" => stop(&mut running),
            "quit" => break,
            _ => {}
        }
    }
    stop(&mut running);
}

fn stop(running: &mut Option<Running>) {
    if let Some(search) = running.take() {
        search.stop();
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Limits {
    depth: u32,
    /// Hold the answer until `stop`, as UCI asks for `go infinite`.
    infinite: bool,
}

impl Limits {
    /// This version always searches to a fixed depth, so clock times are
    /// accepted and ignored.
    fn parse(args: &[&str]) -> Limits {
        let infinite = args.contains(&"infinite");
        let asked = args
            .iter()
            .position(|&word| word == "depth")
            .and_then(|i| args.get(i + 1)?.parse().ok());
        let default = if infinite { MAX_DEPTH } else { DEFAULT_DEPTH };
        Limits {
            depth: asked.unwrap_or(default).clamp(1, MAX_DEPTH),
            infinite,
        }
    }
}

/// A search on its own thread, so that `stop` can be read meanwhile.
struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Running {
    fn start(mut game: Game, limits: Limits) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let start = Instant::now();
            let report = engine::think(&mut game, limits.depth, &flag);
            let stopped = flag.load(Ordering::Relaxed);
            // A stopped search did not complete its depth, so do not claim it.
            let depth = if stopped { 0 } else { limits.depth };
            println!("{}", info(&report, depth, start.elapsed()));
            while limits.infinite && !flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            match report.best {
                Some(mv) => println!("bestmove {mv}"),
                None => println!("bestmove 0000"),
            }
        });
        Running { stop, thread }
    }

    /// Ends the search and waits for its `bestmove`.
    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.thread.join().is_err() {
            println!("info string search failed");
        }
    }
}

fn info(report: &Report, depth: u32, time: Duration) -> String {
    let score = match mate_in(report.score) {
        Some(moves) => format!("mate {moves}"),
        None => format!("cp {}", report.score),
    };
    let nps = (report.nodes as f64 / time.as_secs_f64().max(1e-6)) as u64;
    let mut text = format!(
        "info depth {depth} score {score} nodes {} nps {nps} time {}",
        report.nodes,
        time.as_millis()
    );
    if !report.line.is_empty() {
        text.push_str(" pv");
        for mv in &report.line {
            text.push_str(&format!(" {mv}"));
        }
    }
    text
}

/// Parses `startpos | fen <fen>`, optionally followed by `moves <move>...`.
fn parse_position(args: &[&str]) -> Result<Game, String> {
    let split = args.iter().position(|&word| word == "moves");
    let (setup, moves) = match split {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let position = match setup.split_first() {
        Some((&"startpos", [])) => Position::start(),
        Some((&"fen", fen)) => fen
            .join(" ")
            .parse()
            .map_err(|error| format!("invalid FEN: {error}"))?,
        _ => return Err("expected startpos or fen".to_string()),
    };
    let mut game = Game::new(position);
    for text in moves {
        let mv = game
            .position()
            .find_move(text)
            .ok_or_else(|| format!("illegal move: {text}"))?;
        game.play(mv);
    }
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    #[test]
    fn parses_positions_with_moves() {
        let game = parse_position(&words("startpos moves e2e4 e7e5")).unwrap();
        assert_eq!(
            game.position().to_string(),
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"
        );
        let fen = "8/P6k/8/8/8/8/8/K7 w - - 0 1";
        let game = parse_position(&words(&format!("fen {fen} moves a7a8q"))).unwrap();
        assert_eq!(game.position().to_string(), "Q7/7k/8/8/8/8/8/K7 b - - 0 1");
    }

    #[test]
    fn rejects_bad_positions() {
        for text in ["", "e4", "startpos moves e2e5", "fen 8/8 w - -"] {
            assert!(parse_position(&words(text)).is_err(), "{text}");
        }
    }

    #[test]
    fn parses_limits() {
        let limits = |text| {
            let limits = Limits::parse(&words(text));
            (limits.depth, limits.infinite)
        };
        assert_eq!(limits(""), (DEFAULT_DEPTH, false));
        assert_eq!(limits("depth 3"), (3, false));
        assert_eq!(limits("depth 0"), (1, false));
        assert_eq!(limits("wtime 1000 btime 1000"), (DEFAULT_DEPTH, false));
        assert_eq!(limits("infinite"), (MAX_DEPTH, true));
    }
}
