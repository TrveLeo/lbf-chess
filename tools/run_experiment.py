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

An experiment may register a second test, in [second], for when the first one
does not find the gain. `--second` plays it, with its own openings, and writes
to the folder segundo-teste. The games of the first test do not count in it.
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
import stats

BUILDS = matches.ROOT / "target/revisions"
BENCH_HASH = 16  # What the engine uses when not told otherwise.
SECOND = "segundo-teste"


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


def defects(result):
    endings = result["endings"].items()
    return {end: n for end, n in endings if end not in matches.CLEAN_ENDINGS}


def finished(result, sprt):
    """Whether the test stopped by its own rule, and not by an interruption."""
    return result["accepted"] is not None or result["games"] >= sprt["max_games"]


def why_not_second(config, first):
    """What forbids the second test after this first result, or None."""
    if "second" not in config:
        return "no second test was registered"
    if first is None or not finished(first, config["sprt"]):
        return "the first test has not finished"
    if first["config"] != config:
        return "the experiment changed after its first test"
    if defects(first):
        return "the first test had defects"
    if first["accepted"] == "elo1":
        return "the first test already found the gain"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("experiment", type=pathlib.Path)
    parser.add_argument("--fastchess", default="fastchess")
    parser.add_argument(
        "--cpus", required=True, help="CPUs to use, one game each, e.g. 0,2,4,6"
    )
    parser.add_argument(
        "--second", action="store_true", help="play the second test registered"
    )
    args = parser.parse_args()
    fastchess = matches.find_fastchess(parser, args.fastchess)
    folder = args.experiment.resolve()
    config = tomllib.loads((folder / "experiment.toml").read_text())
    test, sprt, out, name = config["test"], config["sprt"], folder, folder.name
    registration = [folder]
    if args.second:
        file = folder / "result.json"
        first = json.loads(file.read_text()) if file.exists() else None
        if reason := why_not_second(config, first):
            parser.error(reason)
        sprt = config["second"]
        test = {**test, "seed": sprt["seed"]}
        out, name = folder / SECOND, f"{name}-{SECOND}"
        # The result of the first test may still be waiting for a commit.
        registration = [folder / "README.md", folder / "experiment.toml"]
    if matches.git("status", "--porcelain", "--", *map(str, registration), "tools"):
        parser.error("commit the experiment and the tools first")
    if (out / "result.json").exists():
        parser.error("this experiment already has a result")

    registered = matches.git("rev-parse", "HEAD")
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

    raw = matches.ROOT / "matches" / name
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
    out.mkdir(exist_ok=True)
    (out / "result.json").write_text(
        json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    )
    import plot  # needs matplotlib, which the tests do without

    plot.draw(results.pairs, limits, out)
    print(json.dumps(result, indent=2, ensure_ascii=False))
    if results.problems:
        sys.exit(f"games with problems, the result is not valid: {results.problems}")


if __name__ == "__main__":
    main()
