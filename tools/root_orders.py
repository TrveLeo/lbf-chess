#!/usr/bin/env python3
"""Compares ways of ordering the root moves, on data from examples/root_order.rs.

Every method gets the same two shallow scores for each move and starts with the
same first move, the best one of the last search. The question is how far back
in the list each method leaves the move that a much deeper search prefers.

Examples:
    tools/root_orders.py tune data.jsonl settings.json
    tools/root_orders.py compare data.jsonl settings.json
"""

import argparse
import itertools
import json
import math
import pathlib

# A forced mate would hide every other difference, so worse scores count as
# this many centipawns below the best move.
FLOOR = 1500


def softmax(scores, temperature):
    best = max(scores)
    weights = [math.exp((score - best) / temperature) for score in scores]
    total = sum(weights)
    return [weight / total for weight in weights]


def divergences(first, second, relative):
    """How much the two scores of each move disagree. If `relative`, a change
    shared by every move does not count."""
    shift = max(second) - max(first) if relative else 0
    return [abs(b - a - shift) for a, b in zip(first, second)]


def interference(first, second, temperature, phases):
    """|a + b e^(i phase)|^2, where a^2 and b^2 are the two distributions."""
    pairs = zip(softmax(first, temperature), softmax(second, temperature), phases)
    return [max(p + q + 2 * math.sqrt(p * q) * math.cos(x), 0) for p, q, x in pairs]


def current(first, second):
    """The order of the current version, which the data already comes in."""
    return [0] * len(second)


def last_score(first, second):
    return second


def mean(first, second, temperature):
    pairs = zip(softmax(first, temperature), softmax(second, temperature))
    return [(p + q) / 2 for p, q in pairs]


def penalty(first, second, weight, relative):
    """The last score, minus part of the divergence. A negative weight rewards it."""
    pairs = zip(second, divergences(first, second, relative))
    return [score - weight * divergence for score, divergence in pairs]


def no_interference(first, second, temperature):
    """QIS with every phase at 0: the divergence is ignored."""
    return interference(first, second, temperature, [0] * len(second))


def qis(first, second, temperature, delta, relative):
    """The pilot's formula: moves whose scores disagree lose priority."""
    changes = divergences(first, second, relative)
    phases = [math.pi * min(1, change / delta) for change in changes]
    return interference(first, second, temperature, phases)


def qis_reversed(first, second, temperature, delta, relative):
    """The opposite direction: moves whose scores disagree gain priority."""
    changes = divergences(first, second, relative)
    phases = [math.pi * (1 - min(1, change / delta)) for change in changes]
    return interference(first, second, temperature, phases)


TEMPERATURES = [5, 10, 25, 50, 100, 200, 400]
DELTAS = [25, 50, 150, 300, 600, 1200]
# What the tuning may try for each method, besides which shallow depth gives
# the first score.
METHODS = {
    "current": (current, {}),
    "last score": (last_score, {}),
    "mean": (mean, {"temperature": TEMPERATURES}),
    "penalty": (
        penalty,
        {"weight": [-1, -0.5, -0.25, -0.1, 0.1, 0.25, 0.5, 1], "relative": [False, True]},
    ),
    "no interference": (no_interference, {"temperature": TEMPERATURES}),
    "QIS": (
        qis,
        {"temperature": TEMPERATURES, "delta": DELTAS, "relative": [False, True]},
    ),
    "QIS, pilot values": (
        qis,
        {"temperature": [100], "delta": [150], "relative": [False]},
    ),
    "QIS reversed": (
        qis_reversed,
        {"temperature": TEMPERATURES, "delta": DELTAS, "relative": [False, True]},
    ),
}


def rank(position, method, settings):
    """Place of the really best move in the method's list, starting from 1."""
    settings = dict(settings)
    column = settings.pop("first") - 2  # The data starts at depth 2.
    columns = (column, -1)
    first, second = (floored([row[c] for row in position["scores"]]) for c in columns)
    priorities = METHODS[method][0](first, second, **settings)
    # The sort keeps the current order between moves with the same priority.
    rest = sorted(range(1, len(priorities)), key=lambda index: -priorities[index])
    return [0, *rest].index(position["moves"].index(position["best"])) + 1


def floored(scores):
    lowest = max(scores) - FLOOR
    return [max(score, lowest) for score in scores]


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def interval(values):
    """Mean and half of its 95% interval."""
    average = sum(values) / len(values)
    variance = sum((value - average) ** 2 for value in values) / (len(values) - 1)
    return average, 1.96 * math.sqrt(variance / len(values))


def tune(positions):
    """The settings with the lowest average rank for each method."""
    depths = range(2, len(positions[0]["scores"][0]) + 1)
    chosen = {}
    for name, (_, grid) in METHODS.items():
        options = {**grid, "first": depths} if grid else {"first": depths[-1:]}
        tries = [dict(zip(options, values)) for values in itertools.product(*options.values())]
        ranks = [sum(rank(p, name, settings) for p in positions) for settings in tries]
        best = min(range(len(tries)), key=lambda index: ranks[index])
        chosen[name] = tries[best]
        print(f"{name:16} {ranks[best] / len(positions):6.3f}  {tries[best]}")
    return chosen


def compare(positions, chosen, candidate):
    """Ranks of each method, and how much better the candidate is than each."""
    ranks = {
        name: [rank(position, name, settings) for position in positions]
        for name, settings in chosen.items()
    }
    report = {"positions": len(positions), "candidate": candidate, "methods": {}}
    for name, values in ranks.items():
        average, margin = interval(values)
        row = {
            "settings": chosen[name],
            "mean_rank": round(average, 3),
            "mean_rank_margin": round(margin, 3),
            "best_move_in_first_3": round(sum(v <= 3 for v in values) / len(values), 3),
        }
        if name != candidate:
            gains = [other - own for own, other in zip(ranks[candidate], values)]
            gain, margin = interval(gains)
            row["candidate_ahead_by"] = round(gain, 3)
            row["candidate_ahead_by_margin"] = round(margin, 3)
        report["methods"][name] = row
    return report


def cost(positions):
    """Positions visited, as shares of the whole deep search."""
    measured = [p["nodes"] for p in positions if p["nodes"]]
    if not measured:
        return None
    shares = {
        "scouting_costs": [n["scout"] / n["deep"] for n in measured],
        "perfect_order_saves": [(n["current"] - n["perfect"]) / n["deep"] for n in measured],
        "last_score_saves": [(n["current"] - n["by_score"]) / n["deep"] for n in measured],
    }
    report = {"positions": len(measured)}
    for name, values in shares.items():
        average, margin = interval(values)
        report[name] = round(average, 4)
        report[f"{name}_margin"] = round(margin, 4)
    return report


def draw(report, path):
    """Average rank of each method. Chart text is in Portuguese."""
    import matplotlib.pyplot as plt

    import plot

    names = {
        "current": "Versão atual",
        "last score": "Última nota",
        "mean": "Média",
        "penalty": "Penalização",
        "no interference": "QIS sem interferência",
        "QIS": "QIS",
        "QIS, pilot values": "QIS, valores do piloto",
        "QIS reversed": "QIS invertido",
    }
    rows = sorted(report["methods"].items(), key=lambda row: -row[1]["mean_rank"])
    figure, axes = plt.subplots(figsize=(8, 4.5), dpi=150, layout="constrained")
    title = "Em que lugar da fila fica o melhor lance"
    axes.set_title(f"{title}\n", loc="left", color=plot.INK, fontsize=13, weight="bold")
    count = f"{report['positions']:,}".replace(",", ".")
    subtitle = f"Média em {count} posições, com intervalo de 95%. Menor é melhor."
    axes.text(0, 1.03, subtitle, transform=axes.transAxes, color=plot.MUTED, fontsize=10)
    for place, (name, row) in enumerate(rows):
        value, margin = row["mean_rank"], row["mean_rank_margin"]
        color = plot.LINE if name == report["candidate"] else "#b9bec5"
        axes.barh(place, value, height=0.55, color=color)
        axes.plot([value - margin, value + margin], [place, place], color=plot.INK, linewidth=1)
        label = f"{value:.2f}".replace(".", ",")
        axes.text(value + margin + 0.08, place, label, va="center", color=plot.INK)
    axes.set_yticks(range(len(rows)), [names[name] for name, _ in rows], color=plot.INK)
    axes.set_xticks([])
    axes.tick_params(length=0)
    axes.spines[:].set_visible(False)
    plot.save(figure, path)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("tune", "compare"):
        command = commands.add_parser(name)
        command.add_argument("data", type=pathlib.Path)
        command.add_argument("settings", type=pathlib.Path)
    commands.choices["compare"].add_argument("--candidate", default="QIS")
    commands.choices["compare"].add_argument("--chart", type=pathlib.Path)
    args = parser.parse_args()
    positions = read(args.data)
    if args.command == "tune":
        chosen = tune(positions)
        args.settings.write_text(json.dumps(chosen, indent=2) + "\n")
    else:
        chosen = json.loads(args.settings.read_text())
        report = compare(positions, chosen, args.candidate)
        report["cost"] = cost(positions)
        print(json.dumps(report, indent=2))
        if args.chart:
            draw(report, args.chart)


if __name__ == "__main__":
    main()
