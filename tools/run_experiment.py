#!/usr/bin/env python3
"""Runs the strength test described by an experiment's experiment.toml.

Example:
    tools/run_experiment.py experiments/name --cpus 0,2,4,6

Both engines are built from the revisions named in the file, and the test
stops by the rule written there. It refuses to start if the experiment or the
tools have uncommitted changes: hypothesis, parameters and stopping rule must
be on record before the games.

Writes result.json and two charts to the experiment folder. The games and the
full log stay in matches/name, outside version control.
"""

import argparse
import datetime
import json
import pathlib
import re
import subprocess
import sys
import tarfile
import tomllib

import matches
import plot
import stats

BUILDS = matches.ROOT / "target/revisions"
BENCH_HASH = 16  # What the engine uses when not told otherwise.


def build(revision):
    """Builds the engine as it was in `revision`; returns the binary and commit."""
    commit = matches.git("rev-parse", "--verify", f"{revision}^{{commit}}")
    folder = BUILDS / commit
    binary = folder / "target/release/lbf-chess"
    if not binary.exists():
        folder.mkdir(parents=True, exist_ok=True)
        archive = folder / "source.tar"
        matches.git("archive", "--output", str(archive), commit)
        with tarfile.open(archive) as source:
            source.extractall(folder, filter="data")
        subprocess.run(
            ["cargo", "build", "--release", "--locked", "--target-dir", "target"],
            cwd=folder,
            check=True,
        )
    return binary, commit


def settings(engine, common):
    """fastchess settings of one engine: its own values win over the common ones."""
    options = {"Hash": common["hash"], **engine.get("options", {})}
    return [
        f"tc={engine.get('tc', common['tc'])}",
        *matches.option_settings(options),
    ]


def bench(binary, engine):
    """Node count that identifies the engine with its techniques."""
    options = engine.get("options", {})
    techniques = [
        name if value else f"{name}=false"
        for name, value in options.items()
        if isinstance(value, bool)
    ]
    # Older versions do not know techniques, so name them only when needed.
    arguments = [str(BENCH_HASH), *techniques] if techniques else []
    return int(matches.output(binary, "bench", *arguments).split()[1])


def fastchess_verdict(log):
    """Which hypothesis fastchess accepted: "elo0", "elo1" or None."""
    found = re.search(r"SPRT .*completed - H([01]) was accepted", log)
    return f"elo{found[1]}" if found else None


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("experiment", type=pathlib.Path)
    parser.add_argument("--fastchess", default="fastchess")
    parser.add_argument(
        "--cpus", required=True, help="CPUs to use, one game each, e.g. 0,2,4,6"
    )
    args = parser.parse_args()
    fastchess = matches.find_fastchess(parser, args.fastchess)
    folder = args.experiment.resolve()
    config = tomllib.loads((folder / "experiment.toml").read_text())
    if matches.git("status", "--porcelain", "--", str(folder), "tools"):
        parser.error("commit the experiment and the tools first")
    if (folder / "result.json").exists():
        parser.error("this experiment already has a result")

    registered = matches.git("rev-parse", "HEAD")
    test, sprt = config["test"], config["sprt"]
    limits = {key: sprt[key] for key in ("elo0", "elo1", "alpha", "beta")}
    # The first engine is the one under test.
    sides = [config["new"], config["base"]]
    engines, versions = [], []
    for side in sides:
        binary, commit = build(side["revision"])
        engines.append((side["name"], binary, settings(side, test)))
        versions.append(
            {
                "name": side["name"],
                "revision": side["revision"],
                "commit": commit,
                "options": side.get("options", {}),
                "bench": bench(binary, side),
                "sha256": matches.sha256(binary),
            }
        )

    raw = matches.ROOT / "matches" / folder.name
    raw.mkdir(parents=True)  # Never overwrite earlier games.
    started = datetime.datetime.now().astimezone()
    line = matches.command(
        fastchess,
        engines,
        rounds=sprt["max_games"] // 2,
        seed=test["seed"],
        openings=matches.OPENINGS,
        games_file=raw / "games.pgn",
        cpus=args.cpus,
        sprt=limits,
    )
    matches.play(line, raw)
    hours = (datetime.datetime.now().astimezone() - started).total_seconds() / 3600

    results = matches.read_results(raw / "games.pgn", sides[0]["name"])
    value, low, high = stats.estimate_elo(results.pairs)
    result = {
        "accepted": fastchess_verdict((raw / "fastchess.log").read_text()),
        "elo": value,
        "elo_95_low": low,
        "elo_95_high": high,
        "games": results.games,
        "wins": results.wins,
        "draws": results.draws,
        "losses": results.losses,
        "pairs_by_points": stats.count_pairs(results.pairs),
        "log_likelihood_ratio": round(
            stats.log_likelihood_ratio(results.pairs, sprt["elo0"], sprt["elo1"]), 2
        ),
        "endings": results.endings,
        "started": started.isoformat(timespec="seconds"),
        "hours": round(hours, 2),
        "concurrent_games": len(args.cpus.split(",")),
        "engines": versions,
        "experiment_commit": registered,
        "openings_sha256": matches.sha256(matches.OPENINGS),
        "compiler": matches.output("rustc", "--version"),
        "fastchess": matches.output(fastchess, "--version"),
        "processor": matches.processor(),
        "config": config,
    }
    (folder / "result.json").write_text(
        json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    )
    plot.draw(results.pairs, limits, folder)
    print(json.dumps(result, indent=2, ensure_ascii=False))
    if results.problems:
        sys.exit(f"games with problems, the result is not valid: {results.problems}")


if __name__ == "__main__":
    main()
