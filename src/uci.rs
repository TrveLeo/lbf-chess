//! UCI: the text protocol chess programs use to talk to engines.

use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine;
use crate::game::Game;
use crate::position::Position;
use crate::search::{Limits, MAX_DEPTH, Report, mate_in};
use crate::time::Budget;
use crate::types::Color;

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
                running = Some(Running::start(
                    game.clone(),
                    Go::parse(args, game.position().side_to_move()),
                ));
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

/// Depth used when `go` comes without any limit.
const DEFAULT_DEPTH: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
struct Go {
    limits: Limits,
    /// Hold the answer until `stop`, as UCI asks for `go infinite`.
    infinite: bool,
}

impl Go {
    fn parse(args: &[&str], side: Color) -> Go {
        let number = |name: &str| -> Option<i64> {
            let index = args.iter().position(|&word| word == name)?;
            args.get(index + 1)?.parse().ok()
        };
        // Some programs send negative times when the clock ran out.
        let time = |name| number(name).map(|ms| Duration::from_millis(ms.max(0) as u64));
        let (clock, increment) = match side {
            Color::White => ("wtime", "winc"),
            Color::Black => ("btime", "binc"),
        };

        let infinite = args.contains(&"infinite");
        let nodes = number("nodes").map(|nodes| nodes.max(1) as u64);
        let time = if let Some(fixed) = time("movetime") {
            Some(Budget::exactly(fixed))
        } else {
            time(clock).map(|remaining| {
                let moves = number("movestogo").map(|n| n.clamp(1, 1000) as u32);
                Budget::from_clock(remaining, time(increment).unwrap_or_default(), moves)
            })
        };
        let limited = infinite || nodes.is_some() || time.is_some();
        let default = if limited { MAX_DEPTH } else { DEFAULT_DEPTH };
        let depth = number("depth").map_or(default, |n| n.clamp(1, MAX_DEPTH.into()) as u32);
        Go {
            limits: Limits { depth, nodes, time },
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
    fn start(mut game: Game, go: Go) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let start = Instant::now();
            let report = engine::think(&mut game, &go.limits, &flag, |step| {
                println!("{}", info(step, start.elapsed()));
            });
            while go.infinite && !flag.load(Ordering::Relaxed) {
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

fn info(report: &Report, time: Duration) -> String {
    let score = match mate_in(report.score) {
        Some(moves) => format!("mate {moves}"),
        None => format!("cp {}", report.score),
    };
    let nps = (report.nodes as f64 / time.as_secs_f64().max(1e-6)) as u64;
    let mut text = format!(
        "info depth {} score {score} nodes {} nps {nps} time {}",
        report.depth,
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
        let ms = Duration::from_millis;
        let go = |text| Go::parse(&words(text), Color::White);
        assert_eq!(go("").limits, Limits::depth(DEFAULT_DEPTH));
        assert_eq!(go("depth 3").limits, Limits::depth(3));
        assert_eq!(go("depth 0").limits, Limits::depth(1));
        assert_eq!(go("nodes 500").limits.nodes, Some(500));
        assert_eq!(go("nodes 500").limits.depth, MAX_DEPTH);
        assert!(go("infinite").infinite && go("infinite").limits.time.is_none());
        assert_eq!(
            go("movetime 200").limits.time,
            Some(Budget::exactly(ms(200)))
        );
    }

    #[test]
    fn uses_the_clock_of_the_side_to_move() {
        let ms = Duration::from_millis;
        let text = "wtime 9000 btime 5000 winc 100 binc 50 movestogo 7";
        for (side, time, increment) in [(Color::White, 9000, 100), (Color::Black, 5000, 50)] {
            assert_eq!(
                Go::parse(&words(text), side).limits.time,
                Some(Budget::from_clock(ms(time), ms(increment), Some(7)))
            );
        }
        let late = Go::parse(&words("wtime -20 btime 5000"), Color::White);
        assert_eq!(
            late.limits.time,
            Some(Budget::from_clock(ms(0), ms(0), None))
        );
    }
}
