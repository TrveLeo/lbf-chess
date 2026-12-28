#!/usr/bin/env python3
"""Draws the charts of an experiment again, from the games in matches/name.

Example:
    tools/plot.py experiments/name

Needs matplotlib. Chart text is in Portuguese, like the experiment documents.
"""

import argparse
import pathlib
import tomllib

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

import matches
import stats

LINE, BAND = "#257de0", "#cce3fd"
INK, MUTED, GRID = "#191919", "#666666", "#e4e4e4"
POINTS = 400


def new_chart(title, subtitle, ylabel):
    figure, axes = plt.subplots(figsize=(8, 4.5), dpi=150, layout="constrained")
    axes.set_title(f"{title}\n", loc="left", color=INK, fontsize=13, weight="bold")
    axes.text(0, 1.03, subtitle, transform=axes.transAxes, color=MUTED, fontsize=10)
    axes.set_xlabel("Partidas", color=MUTED)
    axes.set_ylabel(ylabel, color=MUTED)
    axes.grid(axis="y", color=GRID, linewidth=0.8)
    axes.set_axisbelow(True)
    axes.spines[:].set_visible(False)
    axes.tick_params(colors=MUTED, length=0)
    axes.xaxis.set_major_formatter(lambda x, _: f"{x:,.0f}".replace(",", "."))
    axes.yaxis.set_major_formatter(lambda y, _: f"{y:g}".replace(".", ","))
    return figure, axes


def reference(axes, height, text, below=False):
    axes.axhline(height, color=MUTED, linewidth=1, linestyle=(0, (4, 3)))
    axes.annotate(
        text, (1, height), xycoords=axes.get_yaxis_transform(),
        xytext=(-2, -4 if below else 4), textcoords="offset points",
        ha="right", va="top" if below else "bottom", color=MUTED, fontsize=9,
    )  # fmt: skip


def save(figure, path):
    figure.savefig(path, facecolor="white", metadata={"Software": None})
    plt.close(figure)


def draw(pairs, sprt, folder):
    """Saves elo.png and sprt.png: how both values changed during the test."""
    step = max(len(pairs) // POINTS, 1)
    ends = [*range(step, len(pairs), step), len(pairs)]
    elo0, elo1 = sprt["elo0"], sprt["elo1"]

    # Early estimates swing too much to fit in the chart.
    rows = [(2 * n, *stats.estimate_elo(pairs[:n])) for n in ends if n >= 20]
    rows = [row for row in rows if None not in row]
    if rows:
        games, value, low, high = zip(*rows)
        figure, axes = new_chart(
            "Diferença de força estimada",
            "Linha: estimativa. Faixa: intervalo de 95% até aquele momento.",
            "Elo",
        )
        axes.fill_between(games, low, high, color=BAND, linewidth=0)
        axes.plot(games, value, color=LINE, linewidth=2)
        settled = [row for row in rows if row[0] >= games[-1] * 0.1]
        bottom = min(elo0, *(row[2] for row in settled))
        top = max(elo1, *(row[3] for row in settled))
        axes.set_ylim(bottom - 0.1 * (top - bottom), top + 0.1 * (top - bottom))
        axes.set_xlim(0, games[-1])
        # Below the zero line when the estimate ends just above it.
        close_above = 0 <= value[-1] < (top - bottom) / 10
        reference(axes, 0, "Forças iguais", below=close_above)
        save(figure, folder / "elo.png")

    lower, upper = stats.sprt_bounds(sprt["alpha"], sprt["beta"])
    ratios = [stats.log_likelihood_ratio(pairs[:n], elo0, elo1) for n in ends]
    figure, axes = new_chart(
        "Evidência acumulada (SPRT)",
        "O teste termina quando a linha cruza um dos limites.",
        "Razão de verossimilhança (log)",
    )
    axes.plot([0, *(2 * n for n in ends)], [0, *ratios], color=LINE, linewidth=2)
    axes.set_xlim(0, 2 * len(pairs))
    axes.set_ylim(min(lower, *ratios) - 0.8, max(upper, *ratios) + 0.8)
    reference(axes, upper, f"Aceita {elo1:+g} Elo")
    reference(axes, lower, f"Aceita {elo0:g} Elo", below=True)
    save(figure, folder / "sprt.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("experiment", type=pathlib.Path)
    folder = parser.parse_args().experiment.resolve()
    config = tomllib.loads((folder / "experiment.toml").read_text())
    games_file = matches.ROOT / "matches" / folder.name / "games.pgn"
    results = matches.read_results(games_file, config["new"]["name"])
    draw(results.pairs, config["sprt"], folder)


if __name__ == "__main__":
    main()
