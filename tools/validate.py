#!/usr/bin/env python3
"""Takes a version through every layer of validation, in order.

Example:
    tools/validate.py 1.7.0 start experiments/name
    tools/validate.py 1.7.0 run --cpus 0,2,4,6 --stockfish BIN --candidate REVISION
    tools/validate.py 1.7.0 cheap "what was measured and why it passed"

`run` goes on from the first layer that has not passed, and stops when one
fails or needs a person. The layers and the rules are in validations/README.md.

The first four layers test a technique: the two sides described by the
experiment. The last two test a version: the program to be published, with the
technique on. Both must have the same bench.

A version that fails against Stockfish must be corrected or improved, with an
experiment of its own (`correct`), and goes through every layer again. If it
fails a second time, the technique is kept on record, but off, and `off` checks
that it is.

Writes validations/VERSION.json. The games stay in matches/, outside version
control, and must not be used for training.
"""

import argparse
import datetime
import json
import pathlib
import subprocess
import sys
import tomllib

import matches
import run_experiment
import run_ladder

ROOT = matches.ROOT
LADDER = "experiments/escada-stockfish"
LAYERS = (
    "registration", "correctness", "robustness", "cheap_test", "strength",
    "outside", "release",
)  # fmt: skip
TECHNIQUE = LAYERS[:5]  # Layers that lose their value when the engine changes.
GAIN, NO_REGRESSION = (0, 10), (-10, 0)
SPRTS = {GAIN: "gain", NO_REGRESSION: "no regression"}
QUICK = "1+0.01"
ROBUSTNESS_GAMES, RELEASE_GAMES = 200, 80
CHECKS = (
    ("cargo", "fmt", "--check"),
    ("cargo", "clippy", "--locked", "--all-targets", "--", "-D", "warnings"),
    ("cargo", "test", "--locked"),
    ("python3", "-B", "-m", "unittest", "discover", "tools"),
)


class Refused(Exception):
    """The request breaks a rule or needs something else first."""


def now():
    return datetime.datetime.now().astimezone().isoformat(timespec="seconds")


def source(revision):
    """What identifies the code of the engine in a revision."""
    paths = ("src", "Cargo.toml", "Cargo.lock")
    return matches.git("rev-parse", *(f"{revision}:{path}" for path in paths)).split()


def config_of(state):
    return tomllib.loads((ROOT / state["experiment"] / "experiment.toml").read_text())


def new_state(version, experiment, reference=False):
    return {
        "version": version,
        "status": "in progress",
        "reference": reference,
        "attempt": 1,
        "ladder_round": 1,
        "experiment": experiment,
        "source": None,
        "layers": {},
        "history": [],
    }


def passed(state, layer):
    return state["layers"].get(layer, {}).get("passed", False)


def failed_layer(state):
    return next((x for x in LAYERS if x in state["layers"] and not passed(state, x)), None)


def record(state, layer, ok, evidence):
    state["layers"][layer] = {"passed": ok, "when": now(), **evidence}
    if ok:
        if all(passed(state, x) for x in LAYERS):
            state["status"] = "approved"
    elif layer == "correctness":
        pass  # Automatic checks have no luck: they can be repeated at will.
    elif layer == "outside":
        state["status"] = "shelved" if state["attempt"] > 1 else "needs correction"
    elif layer in ("cheap_test", "strength") and not evidence.get("defects"):
        state["status"] = "shelved"
    else:
        state["status"] = "needs correction"


def forget(state, layers, reason):
    """Takes results out of the way. They stay in the history."""
    dropped = {x: state["layers"].pop(x) for x in layers if x in state["layers"]}
    if dropped:
        state["history"].append(
            {
                "when": now(),
                "reason": reason,
                "attempt": state["attempt"],
                "experiment": state["experiment"],
                "source": state["source"],
                "layers": dropped,
            }
        )


def correct(state, experiment, what, code):
    """Starts over with a corrected or improved engine."""
    layer = failed_layer(state)
    if state["status"] != "needs correction":
        raise Refused(f"nothing to correct: {state['status']}")
    if code == state["source"]:
        raise Refused("the engine has not changed: playing again would be a second chance")
    if experiment == state["experiment"] and passed(state, "strength"):
        raise Refused("the correction needs an experiment of its own")
    state["ladder_round"] += "outside" in state["layers"]
    forget(state, LAYERS, f"{layer} failed; correction: {what}")
    state["attempt"] += layer == "outside"
    state.update(status="in progress", experiment=experiment, source=code)


def allow(state, reason):
    """An exception made by the author, kept on record."""
    layer = failed_layer(state)
    if layer is None:
        raise Refused("no layer has failed")
    state["layers"][layer].update(passed=True, exception=reason)
    state["status"] = "in progress"


# The layers. Each one returns whether it passed and the evidence.


def check_second(config):
    """A second test may only ask if a technique without a gain does harm."""
    first, second = config["sprt"], config["second"]
    if (first["elo0"], first["elo1"]) != GAIN:
        raise Refused("only a test of gain may have a second test")
    if (second["elo0"], second["elo1"]) != NO_REGRESSION:
        raise Refused(f"the second test must be {NO_REGRESSION}")
    if max(second["alpha"], second["beta"]) > 0.05:
        raise Refused("the second test must have 5% risks")
    if second["seed"] == config["test"]["seed"]:
        raise Refused("the second test needs another seed")


def registration(state, args):
    folder = ROOT / state["experiment"]
    files = [f"{state['experiment']}/{name}" for name in ("README.md", "experiment.toml")]
    if matches.git("status", "--porcelain", "--", *files):
        raise Refused("commit the experiment first")
    matches.git("ls-files", "--error-unmatch", *files)
    config = config_of(state)
    sprt = config["sprt"]
    kind = SPRTS.get((sprt["elo0"], sprt["elo1"]))
    commit = matches.git("log", "-1", "--format=%H", "--", files[1])
    if (folder / "result.json").exists():
        # The games were already played: the rule must have come before them.
        commit = json.loads((folder / "result.json").read_text())["experiment_commit"]
        before = tomllib.loads(matches.git("show", f"{commit}:{files[1]}"))
        matches.git("cat-file", "-e", f"{commit}:{files[0]}")
        if before != config:
            raise Refused("the experiment changed after its games")
    if kind is None or max(sprt["alpha"], sprt["beta"]) > 0.05:
        raise Refused(f"the strength test must be one of {list(SPRTS)}, with 5% risks")
    evidence = {"commit": commit, "kind": kind, "sprt": sprt}
    if "second" in config:
        check_second(config)
        evidence["second"] = config["second"]
    return True, evidence


def check_code(revision):
    """Runs every automatic check on a clean copy of a revision."""
    binary, commit = run_experiment.build(revision)
    folder = binary.parents[2]
    log = folder / "checks.log"
    failures = []
    with open(log, "w") as output:
        for command in CHECKS:
            print("  " + " ".join(command), flush=True)
            result = subprocess.run(command, cwd=folder, stdout=output, stderr=output)
            if result.returncode:
                failures.append(" ".join(command))
    if failures:
        print(f"  see {log}")
    return binary, commit, failures


def correctness(state, args):
    _, commit, failures = check_code(config_of(state)["new"]["revision"])
    return not failures, {"commit": commit, "failures": failures}


def quick_games(state, layer, engines, games, args):
    """Plays quick games that only show if something breaks."""
    name = f"validacao-{state['version']}-{state['attempt']}-{layer}"
    out = ROOT / "matches" / name
    if out.exists():
        run_ladder.set_aside(out, "earlier")
    out.mkdir(parents=True)
    line = matches.command(
        args.fastchess, engines, rounds=games // 2, seed=7, openings=matches.OPENINGS,
        games_file=out / "games.pgn", cpus=args.cpus,
    )  # fmt: skip
    matches.play(line, out)
    results = matches.read_results(out / "games.pgn", engines[0][0])
    if results.games != games:
        raise Refused(f"only {results.games} of {games} games: see {out}")
    return {"games": games, "defects": results.problems, "folder": f"matches/{name}"}


def sides(state):
    """The two engines of the experiment, ready for quick games."""
    config = config_of(state)
    common = {**config["test"], "tc": QUICK}
    engines = []
    for side in (config["new"], config["base"]):
        binary, _ = run_experiment.build(side["revision"])
        settings = run_experiment.settings({**side, "tc": QUICK}, common)
        engines.append((side["name"], binary, settings))
    return engines


def robustness(state, args):
    evidence = quick_games(state, "robustez", sides(state), ROBUSTNESS_GAMES, args)
    return not evidence["defects"], evidence


def cheap_test(state, args):
    raise Refused('say what the cheap test showed: cheap "..." or cheap --failed "..."')


def strength_test(state, args, second=False):
    """Plays one of the registered tests, if needed. Returns pass and evidence."""
    config, folder = config_of(state), ROOT / state["experiment"]
    file = folder / (run_experiment.SECOND if second else "") / "result.json"
    if not file.exists():
        command = [
            sys.executable, "-B", ROOT / "tools/run_experiment.py", folder,
            "--cpus", args.cpus, "--fastchess", args.fastchess,
        ]  # fmt: skip
        # Its result tells if there were defects.
        subprocess.run([*command, "--second"] if second else command)
    if not file.exists():
        raise Refused("the strength test did not finish")
    result = json.loads(file.read_text())
    if result["config"] != config:
        raise Refused("the result belongs to another configuration")
    if not run_experiment.finished(result, config["second" if second else "sprt"]):
        raise Refused("the strength test was interrupted")
    evidence = {
        key: result[key]
        for key in ("accepted", "elo", "elo_95_low", "elo_95_high", "games")
    }
    evidence["bench"] = [engine["bench"] for engine in result["engines"]]
    evidence["defects"] = run_experiment.defects(result)
    return result["accepted"] == "elo1" and not evidence["defects"], evidence


def strength(state, args):
    ok, first = strength_test(state, args)
    if ok or first["defects"] or "second" not in config_of(state):
        return ok, first
    # No gain, but the experiment said beforehand what to try in this case.
    print("strength: no gain found, going on to the second test", flush=True)
    ok, second = strength_test(state, args, second=True)
    return ok, {**second, "kind": SPRTS[NO_REGRESSION], "first_test": first}


def outside(state, args):
    if not args.candidate or not args.stockfish:
        raise Refused("this layer needs --candidate and --stockfish")
    binary, commit, failures = check_code(args.candidate)
    if failures:
        raise Refused(f"the candidate has failures: {failures}")
    binary = args.binary.resolve() if args.binary else binary
    name, bench = matches.output(binary), run_experiment.bench(binary, {})
    if name.splitlines()[0].split()[-1] != state["version"]:
        raise Refused(f"the candidate says it is {name}")
    if bench != state["layers"]["strength"]["bench"][0]:
        raise Refused(f"bench {bench}: not the engine of the strength test")
    number = state["ladder_round"]
    command = [
        sys.executable, "-B", ROOT / "tools/run_ladder.py", ROOT / LADDER,
        "--engine", binary, "--stockfish", args.stockfish, "--cpus", args.cpus,
        "--fastchess", args.fastchess, "--round", str(number),
    ]  # fmt: skip
    file = ROOT / LADDER / run_ladder.result_name(state["version"], number)
    sha = matches.sha256(binary)
    if not file.exists():
        subprocess.run(command)
    if not file.exists():
        raise Refused("the match against Stockfish did not finish: run again")
    report = json.loads(file.read_text())
    if report["engine_sha256"] != sha:
        raise Refused("the match against Stockfish was played by another program")
    verdict = report["verdict"]
    if verdict == "calibration" and not state["reference"]:
        raise Refused("the bands are missing: calibrate with the reference version first")
    return verdict != "fail", {
        "verdict": verdict,
        "commit": commit,
        "bench": bench,
        "sha256": sha,
        "result": f"{LADDER}/{file.name}",
    }


def release(state, args):
    if not args.publish:
        raise Refused("this layer needs --publish, the file to be published")
    binary = args.publish.resolve()
    tested = state["layers"]["outside"]
    if matches.sha256(binary) != tested["sha256"]:
        raise Refused("this is not the program that played against Stockfish")
    bench = run_experiment.bench(binary, {})
    if bench != tested["bench"]:
        raise Refused(f"unexpected bench {bench}")
    new = (f"LBF Chess {state['version']}", binary, [f"tc={QUICK}", "option.Hash=16"])
    engines = [new, sides(state)[1]]
    evidence = quick_games(state, "lancamento", engines, RELEASE_GAMES, args)
    return not evidence["defects"], {**evidence, "sha256": tested["sha256"], "bench": bench}


def refresh(state):
    """Drops what no longer describes the engine of the experiment."""
    code = source(config_of(state)["new"]["revision"])
    if state["source"] not in (None, code):
        if state["status"] != "in progress":
            raise Refused(f"the engine changed, but the version is {state['status']}")
        forget(state, LAYERS, "the engine changed")
    state["source"] = code


def run(state, args, save):
    refresh(state)
    for layer in LAYERS:
        if passed(state, layer):
            continue
        if state["status"] != "in progress":
            raise Refused(f"{state['status']}: {failed_layer(state)} did not pass")
        print(f"{layer}: started at {now()}", flush=True)
        ok, evidence = globals()[layer](state, args)
        record(state, layer, ok, evidence)
        save(state)
        print(f"{layer}: {'passed' if ok else 'FAILED'}", flush=True)
        if not ok:
            break


def off(state):
    """Checks that a technique that failed is off in the current version."""
    if state["status"] != "shelved":
        raise Refused(f"the technique did not fail: {state['status']}")
    binary, commit = run_experiment.build("HEAD")
    base = config_of(state)["base"]
    expected = run_experiment.bench(run_experiment.build(base["revision"])[0], base)
    if (bench := run_experiment.bench(binary, {})) != expected:
        raise Refused(f"bench {bench} instead of {expected}: is the technique on?")
    state["off"] = {"when": now(), "commit": commit, "bench": bench}


def describe(state):
    print(f"{state['version']}: {state['status']}, attempt {state['attempt']}")
    for number, layer in enumerate(LAYERS):
        found = state["layers"].get(layer)
        mark = "-" if found is None else "passed" if found["passed"] else "FAILED"
        note = found.get("exception") if found else None
        print(f"  {number} {layer}: {mark}{f' (exception: {note})' if note else ''}")
    if state["status"] == "needs correction":
        print("next: change the engine, register an experiment and use correct")
    if state["status"] == "shelved":
        if "off" in state:
            print(f"the technique is off (bench {state['off']['bench']})")
        else:
            print("next: write the result in the experiment, commit and use off")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version")
    commands = parser.add_subparsers(dest="command", required=True)
    start = commands.add_parser("start", help="open the record of a version")
    start.add_argument("experiment", type=pathlib.Path)
    start.add_argument(
        "--reference", action="store_true", help="it calibrates the Stockfish bands"
    )
    go = commands.add_parser("run", help="go on from the first layer not passed")
    go.add_argument("--cpus", required=True, help="one game each, e.g. 0,2,4,6")
    go.add_argument("--fastchess", default="fastchess")
    go.add_argument("--stockfish", type=pathlib.Path)
    go.add_argument("--candidate", help="revision of the version to be published")
    go.add_argument("--binary", type=pathlib.Path, help="use it instead of building")
    go.add_argument("--publish", type=pathlib.Path, help="file to be published")
    cheap = commands.add_parser("cheap", help="record the cheap test")
    cheap.add_argument("evidence")
    cheap.add_argument("--failed", action="store_true")
    fix = commands.add_parser("correct", help="start over with a corrected engine")
    fix.add_argument("experiment", type=pathlib.Path)
    fix.add_argument("what")
    exception = commands.add_parser("exception", help="only the author may decide this")
    exception.add_argument("reason")
    commands.add_parser("off", help="check that a technique that failed is off")
    commands.add_parser("status")
    args = parser.parse_args()

    file = ROOT / "validations" / f"{args.version}.json"

    def save(state):
        file.parent.mkdir(exist_ok=True)
        file.write_text(json.dumps(state, indent=2, ensure_ascii=False) + "\n")

    def relative(folder):
        return str(folder.resolve().relative_to(ROOT))

    if args.command == "start":
        if file.exists():
            parser.error(f"{args.version} already has a record")
        save(new_state(args.version, relative(args.experiment), args.reference))
    if not file.exists():
        parser.error(f"{args.version} has no record: use start")
    state = json.loads(file.read_text())
    try:
        if args.command == "run":
            args.fastchess = matches.find_fastchess(parser, args.fastchess)
            run(state, args, save)
        elif args.command == "cheap":
            if not passed(state, "robustness") or "cheap_test" in state["layers"]:
                raise Refused("it is not the turn of the cheap test")
            record(state, "cheap_test", not args.failed, {"evidence": args.evidence})
        elif args.command == "correct":
            experiment = relative(args.experiment)
            code = source(config_of({"experiment": experiment})["new"]["revision"])
            correct(state, experiment, args.what, code)
        elif args.command == "exception":
            allow(state, args.reason)
        elif args.command == "off":
            off(state)
    except (Refused, subprocess.CalledProcessError) as error:
        describe(state)
        sys.exit(f"stopped: {error}")
    save(state)
    describe(state)


if __name__ == "__main__":
    main()
