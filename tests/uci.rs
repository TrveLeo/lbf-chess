//! Talks to the real binary the way a chess program would.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Engine {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Engine {
    fn start() -> Engine {
        let mut process = Command::new(env!("CARGO_BIN_EXE_lbf-chess"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("engine binary should start");
        let input = process.stdin.take().unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        Engine {
            process,
            input,
            output,
        }
    }

    fn send(&mut self, command: &str) {
        writeln!(self.input, "{command}").unwrap();
    }

    /// Reads up to a line starting with `prefix` and returns all lines read.
    fn read_until(&mut self, prefix: &str) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            let size = self.output.read_line(&mut line).unwrap();
            assert!(size > 0, "output ended before {prefix}: {lines:?}");
            lines.push(line.trim_end().to_string());
            if line.starts_with(prefix) {
                return lines;
            }
        }
    }

    fn quit(mut self) {
        self.send("quit");
        assert!(self.process.wait().unwrap().success());
    }
}

#[test]
fn identifies_itself_and_plays() {
    let mut engine = Engine::start();
    engine.send("uci");
    assert!(
        engine
            .read_until("uciok")
            .contains(&format!("id name {}", lbf_chess::ENGINE_ID))
    );
    engine.send("isready");
    engine.read_until("readyok");
    engine.send("ucinewgame");
    engine.send("position startpos moves f2f3 e7e5 g2g4");
    engine.send("go depth 3");
    let lines = engine.read_until("bestmove");
    assert_eq!(lines.last().unwrap(), "bestmove d8h4");
    assert!(lines[0].contains("score mate 1"), "{lines:?}");
    engine.quit();
}

#[test]
fn answers_isready_while_searching_and_obeys_stop() {
    let mut engine = Engine::start();
    engine.send("position startpos");
    engine.send("go infinite");
    engine.send("isready");
    engine.read_until("readyok");
    engine.send("stop");
    engine.read_until("bestmove");
    engine.quit();
}

#[test]
fn infinite_search_answers_only_after_stop() {
    let mut engine = Engine::start();
    engine.send("position fen 7k/8/8/8/8/8/8/K7 w - - 0 1");
    engine.send("go infinite depth 1");
    std::thread::sleep(std::time::Duration::from_millis(100));
    engine.send("isready");
    let before = engine.read_until("readyok");
    assert!(!before.iter().any(|line| line.starts_with("bestmove")));
    engine.send("stop");
    engine.read_until("bestmove");
    engine.quit();
}

#[test]
fn quit_ends_a_running_search() {
    let mut engine = Engine::start();
    engine.send("go infinite");
    engine.quit();
}

#[test]
fn keeps_answering_across_games_and_options() {
    let mut engine = Engine::start();
    for command in ["setoption name Hash value 2", "ucinewgame", "isready"] {
        engine.send("go infinite");
        engine.send(command);
        engine.send("position startpos moves e2e4");
        engine.send("stop");
        engine.read_until("bestmove");
        engine.send("go depth 3");
        engine.read_until("bestmove");
    }
    engine.quit();
}
