#!/usr/bin/env python3
"""Validates one version against Stockfish at several limited strengths.

Example:
    tools/run_ladder.py experiments/escada-stockfish --engine BIN --stockfish BIN --cpus 0,2,4,6

It plays all the levels in the folder's escada.toml and compares the points in
each with the bands written there. Without bands, it calibrates: it suggests
them and gives no verdict. This never decides if a technique is accepted, which
is up to run_experiment.py, and its games must not be used for training.

Each version is validated once. Another round (--round 2) needs a corrected
engine; validate.py says when it is allowed. A level played while other programs used the
computer does not count: its games are set aside without showing the score, and
running the same command again plays only what is missing. The same happens to a
level that was interrupted. Everything set aside is listed in the result.

Writes VERSION.json to the experiment folder. The games stay in
matches/FOLDER-VERSION-LEVEL, outside version control.
"""

import argparse
import collections
import datetime
import json
import math
import pathlib
import sys
import tomllib

import load
import matches
import pgn
import replay
import stats

WINNING = 3  # Pawns.
BANDS = ("fail_below", "attention_below", "up_above", "max_wasted")
# One chance in 100 and one in 10 of a result this low without a real difference.
FAIL, ATTENTION = 2.33, 1.28


def wasted(game, white):
    """If both engines saw a player 3 pawns ahead and it did not win."""
    tags, text = game
    if tags["Result"] == ("1-0" if white else "0-1"):
        return False
    scores = [step.score for step in replay.steps(text)]
    side = 1 if white else -1
    return any(
        None not in pair and min(side * score for score in pair) >= WINNING
        for pair in zip(scores, scores[1:])
    )


def read_level(games_file, name):
    """What the version did in a level, given the name it played with."""
    results = matches.read_results(games_file, name)
    # A crash, an illegal move or a loss on time belongs to who lost the game.
    defects, opponent = collections.Counter(), collections.Counter()
    squandered = []
    for tags, text in pgn.read_games(games_file):
        white = tags["White"] == name
        won = tags["Result"] == ("1-0" if white else "0-1")
        ending = tags.get("Termination", "?")
        if ending not in matches.CLEAN_ENDINGS:
            (opponent if won else defects)[ending] += 1
        if wasted((tags, text), white):
            squandered.append(f"{tags['Round']}, {'white' if white else 'black'}")
    return {
        "points": sum(results.pairs),
        "wins": results.wins,
        "draws": results.draws,
        "losses": results.losses,
        "pairs": results.pairs,
        "defects": dict(defects),
        "opponent_problems": dict(opponent),
        "wasted": squandered,
    }


def band(level, result):
    """Where a result falls: "fail", "attention", "holds" or "up"."""
    if result["defects"] or result["points"] < level["fail_below"]:
        return "fail"
    if (
        result["points"] < level["attention_below"]
        or len(result["wasted"]) > level["max_wasted"]
    ):
        return "attention"
    return "up" if result["points"] > level["up_above"] else "holds"


def verdict(bands):
    for worst in ("fail", "attention"):
        if worst in bands:
            return worst
    return "approved"


def suggest(result):
    """Bands for a level, from the result of the version used as reference.

    Both the reference and the version compared with it later have the luck of
    their own games, so the difference between them varies more than each one.
    When almost every game is won, the pairs show too little of that luck: adding
    one pair of each possible result keeps equal versions from failing too often.
    """
    pairs = result["pairs"]
    points, games = result["points"], 2 * len(pairs)
    padded = [*pairs, *stats.PAIR_POINTS]
    error = stats.standard_error(padded) * math.sqrt(2 * len(pairs) / len(padded))
    count = len(result["wasted"])

    def halves(value):
        return min(max(round(2 * value) / 2, 0), games)

    return {
        "reference": points,
        "fail_below": halves(points - FAIL * error),
        "attention_below": halves(points - ATTENTION * error),
        "up_above": halves(points + FAIL * error),
        "max_wasted": math.floor(count + FAIL * math.sqrt(2 * max(count, 1))),
    }


def set_aside(folder, reason):
    """Renames the folder of games that do not count. Nothing is deleted."""
    number = 1
    while (target := folder.with_name(f"{folder.name}-{reason}-{number}")).exists():
        number += 1
    folder.rename(target)
    return target


def result_name(version, number):
    return f"{version}.json" if number == 1 else f"{version}-{number}.json"


def play_level(line, out, setup, limits, every=30):
    """Plays a level and says if the computer was free all the time."""
    out.mkdir(parents=True)
    (out / "setup.json").write_text(json.dumps(setup, indent=2) + "\n")
    load_seen = load.Load()
    matches.play(line, out, load_seen.sample, every)
    samples = load_seen.samples
    free = not load.disturbed(samples, limits["limit"], limits["share"])
    summary = {"free": free, "load": samples}
    (out / "load.json").write_text(json.dumps(summary) + "\n")
    return free


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("experiment", type=pathlib.Path)
    parser.add_argument("--engine", type=pathlib.Path, required=True)
    parser.add_argument("--stockfish", type=pathlib.Path, required=True)
    parser.add_argument("--fastchess", default="fastchess")
    parser.add_argument(
        "--cpus", required=True, help="CPUs to use, one game each, e.g. 0,2,4,6"
    )
    parser.add_argument("--round", type=int, default=1, help="more than 1: corrected")
    args = parser.parse_args()
    fastchess = matches.find_fastchess(parser, args.fastchess)
    folder = args.experiment.resolve()
    config = tomllib.loads((folder / "escada.toml").read_text())
    match, levels = config["match"], config["level"]
    engine, stockfish = args.engine.resolve(), args.stockfish.resolve()
    name = matches.output(engine).splitlines()[0]
    version = name.split()[-1]
    result_file = folder / result_name(version, args.round)
    if matches.git("status", "--porcelain", "--", str(folder), "tools"):
        parser.error("commit the experiment and the tools first")
    if result_file.exists():
        parser.error(f"{version} was already validated")
    for number in range(1, args.round):
        earlier = folder / result_name(version, number)
        if not earlier.exists():
            parser.error(f"round {number} was not played")
        if json.loads(earlier.read_text())["engine_sha256"] == matches.sha256(engine):
            parser.error(f"the engine has not changed since round {number}")
    if matches.sha256(stockfish) != config["stockfish"]["sha256"]:
        parser.error("this is not the Stockfish of the bands")
    calibrated = [all(key in level for key in BANDS) for level in levels]
    if any(calibrated) and not all(calibrated):
        parser.error("some levels have no bands")

    setup = {
        "commit": matches.git("rev-parse", "HEAD"),
        "engine_sha256": matches.sha256(engine),
        "config": config,
    }
    raw = matches.ROOT / "matches"
    label = f"{folder.name}-{pathlib.Path(result_file).stem}"
    found, disturbed = {}, []
    for level in levels:
        elo = level["elo"]
        out = raw / f"{label}-{elo}"
        if out.exists() and not (out / "load.json").exists():
            moved = set_aside(out, "interrupted")
            print(f"{elo}: interrupted before, set aside as {moved.name}")
        if not out.exists():
            line = matches.command(
                fastchess,
                [
                    (name, engine, []),
                    (
                        f"{config['stockfish']['name']} ({elo})",
                        stockfish,
                        ["option.UCI_LimitStrength=true", f"option.UCI_Elo={elo}"],
                    ),
                ],
                rounds=match["pairs"],
                seed=match["seed"],
                openings=folder / match["openings"],
                games_file=out / "games.pgn",
                cpus=args.cpus,
            )
            at = line.index("proto=uci") + 1
            line[at:at] = [f"tc={match['tc']}", f"option.Hash={match['hash']}"]
            started = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
            now = {**setup, "started": started, "command": [str(x) for x in line]}
            print(f"{elo}: started at {started}", flush=True)
            if not play_level(line, out, now, config["load"]):
                disturbed.append(elo)
                moved = set_aside(out, "disturbed")
                print(f"{elo}: computer in use, set aside as {moved.name}")
                continue
        played = json.loads((out / "setup.json").read_text())
        if any(played[key] != setup[key] for key in ("engine_sha256", "config")):
            parser.error(f"{out.name} was played with another engine or configuration")
        result = read_level(out / "games.pgn", name)
        if len(result["pairs"]) != match["pairs"]:
            parser.error(f"{out.name} does not have {match['pairs']} pairs of games")
        result["load"] = json.loads((out / "load.json").read_text())["load"]
        result["started"] = played["started"]
        found[elo] = result
    if disturbed:
        sys.exit(f"play again with the computer free: {disturbed}")

    report = {
        "version": version,
        "round": args.round,
        "verdict": "calibration",
        "equilibrium_95": stats.equilibrium({e: r["pairs"] for e, r in found.items()}),
        "levels": found,
        "set_aside": sorted(
            path.name
            for reason in ("interrupted", "disturbed")
            for path in raw.glob(f"{label}-????-{reason}-*")
        ),
        **setup,
        "openings_sha256": matches.sha256(folder / match["openings"]),
        "fastchess": matches.output(fastchess, "--version"),
        "processor": matches.processor(),
        "concurrent_games": len(args.cpus.split(",")),
    }
    for level in levels:
        result = found[level["elo"]]
        if all(calibrated):
            result["band"] = band(level, result)
        else:
            result["suggested"] = suggest(result)
    if all(calibrated):
        report["verdict"] = verdict([result["band"] for result in found.values()])
    result_file.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")

    for elo, result in found.items():
        print(
            f"{elo}: {result['points']:g} points, "
            f"{result['wins']}/{result['draws']}/{result['losses']}, "
            f"wasted {len(result['wasted'])}, defects {result['defects'] or 0}, "
            f"{result.get('band') or result['suggested']}"
        )
    print(f"equilibrium (95%): {report['equilibrium_95']}")
    print(f"verdict: {report['verdict']}")
    if any(result["opponent_problems"] for result in found.values()):
        sys.exit("the opponent had problems in some games: see the result")


if __name__ == "__main__":
    main()
