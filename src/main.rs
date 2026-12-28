use std::process::ExitCode;
use std::time::Instant;

use lbf_chess::engine::{DEFAULT_HASH, Techniques};
use lbf_chess::perft::divide;
use lbf_chess::position::Position;

const USAGE: &str =
    "usage: lbf-chess [bench [hash MB [technique[=false]...]] | perft <depth> [fen]]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        None => {
            println!("{}", lbf_chess::ENGINE_ID);
            lbf_chess::uci::run(std::io::stdin().lock());
            Ok(())
        }
        Some((command, rest)) if command == "bench" => run_bench(rest),
        Some((command, rest)) if command == "perft" => run_perft(rest),
        Some(_) => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run_bench(args: &[String]) -> Result<(), String> {
    let (megabytes, names) = match args.split_first() {
        None => (DEFAULT_HASH, args),
        Some((size, names)) => (size.parse().map_err(|_| USAGE)?, names),
    };
    let mut techniques = Techniques::default();
    for argument in names {
        let (name, value) = argument.split_once('=').unwrap_or((argument, "true"));
        *techniques
            .switch(name)
            .ok_or_else(|| format!("unknown technique: {name}"))? =
            value.parse().map_err(|_| USAGE)?;
    }
    let start = Instant::now();
    let nodes = lbf_chess::bench::bench(megabytes, techniques);
    let seconds = start.elapsed().as_secs_f64();
    println!("nodes: {nodes}");
    println!("nodes per second: {:.0}", nodes as f64 / seconds);
    Ok(())
}

/// The FEN may come as one quoted argument or as separate ones.
fn run_perft(args: &[String]) -> Result<(), String> {
    let (depth, fen) = args.split_first().ok_or(USAGE)?;
    let depth: u32 = depth.parse().map_err(|_| USAGE)?;
    let mut position = if fen.is_empty() {
        Position::start()
    } else {
        fen.join(" ")
            .parse()
            .map_err(|error| format!("invalid FEN: {error}"))?
    };

    let start = Instant::now();
    let split = divide(&mut position, depth);
    let seconds = start.elapsed().as_secs_f64();
    for (mv, count) in &split {
        println!("{mv}: {count}");
    }
    let total: u64 = if depth == 0 {
        1
    } else {
        split.iter().map(|(_, count)| count).sum()
    };
    println!("\ntotal: {total} ({seconds:.2} s)");
    Ok(())
}
