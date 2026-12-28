//! UCI: the text protocol chess programs use to talk to engines.

use std::io::BufRead;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine::{self, DEFAULT_HASH, Techniques};
use crate::game::Game;
use crate::position::Position;
use crate::search::{Limits, MAX_DEPTH, Report, mate_in};
use crate::table::Table;
use crate::time::Budget;
use crate::types::Color;

/// Reads commands until `quit` or the end of the input.
pub fn run(input: impl BufRead) {
    let mut game = Game::new(Position::start());
    let mut worker = Worker::Idle(Table::new(DEFAULT_HASH));
    let mut techniques = Techniques::default();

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
                println!("option name Hash type spin default {DEFAULT_HASH} min 1 max {MAX_HASH}");
                let mut defaults = Techniques::default();
                for name in Techniques::NAMES {
                    let on = defaults.switch(name).is_some_and(|on| *on);
                    println!("option name {name} type check default {on}");
                }
                println!("uciok");
            }
            "isready" => println!("readyok"),
            "setoption" => {
                if let Some(megabytes) = parse_hash(args) {
                    worker.stop();
                    worker = Worker::Idle(Table::new(megabytes));
                } else {
                    // Applies from the next search on.
                    set_technique(args, &mut techniques);
                }
            }
            "ucinewgame" => {
                worker.table().clear();
                game = Game::new(Position::start());
            }
            "position" => match parse_position(args) {
                Ok(new) => game = new,
                Err(message) => println!("info string {message}"),
            },
            "go" => {
                let go = Go::parse(args, game.position().side_to_move());
                worker = worker.search(game.clone(), go, techniques);
            }
            "stop" => worker.stop(),
            "quit" => break,
            _ => {}
        }
    }
    worker.stop();
}

/// Reads `name Hash value <megabytes>`; anything else is not an option here.
fn parse_hash(args: &[&str]) -> Option<usize> {
    match args {
        [name, option, value, size]
            if *name == "name" && option.eq_ignore_ascii_case("hash") && *value == "value" =>
        {
            Some(size.parse::<usize>().ok()?.clamp(1, MAX_HASH))
        }
        _ => None,
    }
}

/// Reads `name <technique> value <true | false>` and ignores anything else.
fn set_technique(args: &[&str], techniques: &mut Techniques) {
    if let ["name", option, "value", value] = args
        && let Some(switch) = techniques.switch(option)
        && let Ok(value) = value.parse()
    {
        *switch = value;
    }
}

/// Largest transposition table offered, in megabytes.
const MAX_HASH: usize = 4096;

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

/// Owns the transposition table, which moves to the search thread and back.
/// Searching on its own thread lets `stop` be read meanwhile.
enum Worker {
    Idle(Table),
    Searching {
        stop: Arc<AtomicBool>,
        thread: JoinHandle<Table>,
    },
}

impl Worker {
    fn search(mut self, mut game: Game, go: Go, techniques: Techniques) -> Worker {
        self.stop();
        let Worker::Idle(mut table) = self else {
            unreachable!("a stopped worker is idle");
        };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let start = Instant::now();
            let on_step = |step: &Report| println!("{}", info(step, start.elapsed()));
            let limits = &go.limits;
            let report = engine::think(&mut game, limits, techniques, &mut table, &flag, on_step);
            while go.infinite && !flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            match report.best {
                Some(mv) => println!("bestmove {mv}"),
                None => println!("bestmove 0000"),
            }
            table
        });
        Worker::Searching { stop, thread }
    }

    /// Ends a running search, if any, and waits for its `bestmove`.
    fn stop(&mut self) {
        // The empty table stands in only until the real one comes back.
        let current = std::mem::replace(self, Worker::Idle(Table::new(0)));
        *self = match current {
            Worker::Searching { stop, thread } => {
                stop.store(true, Ordering::Relaxed);
                Worker::Idle(thread.join().unwrap_or_else(|_| {
                    println!("info string search failed");
                    Table::new(DEFAULT_HASH)
                }))
            }
            idle => idle,
        };
    }

    /// The table, after ending any running search.
    fn table(&mut self) -> &mut Table {
        self.stop();
        match self {
            Worker::Idle(table) => table,
            Worker::Searching { .. } => unreachable!("a stopped worker is idle"),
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
    fn parses_the_hash_option() {
        for (text, expected) in [
            ("name Hash value 64", Some(64)),
            ("name hash value 0", Some(1)),
            ("name Hash value 999999", Some(MAX_HASH)),
            ("name Hash value x", None),
            ("name Threads value 1", None),
        ] {
            assert_eq!(parse_hash(&words(text)), expected, "{text}");
        }
    }

    #[test]
    fn switches_techniques() {
        let mut techniques = Techniques::NONE;
        set_technique(&words("name Killers value true"), &mut techniques);
        set_technique(&words("name History value maybe"), &mut techniques);
        set_technique(&words("name Threads value true"), &mut techniques);
        assert!(techniques.killers && !techniques.history);
        set_technique(&words("name killers value false"), &mut techniques);
        assert_eq!(techniques, Techniques::NONE);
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
