#!/usr/bin/env python3
"""Shows the games of the match being played, in a small window.

Example:
    taskset -c 8-11 tools/watch.py

fastchess records each game when it ends, so this replays the latest finished
one and then moves on to the next. The bar shows the scores the engines gave
while playing, and the chart shows the summaries that fastchess writes every few
games: nothing is calculated again and the match is not disturbed.

Needs PyGObject with GTK 3. Window text is in Portuguese.
"""

import argparse
import math
import os
import pathlib
import re

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

import matches
import replay

MATCHES = matches.ROOT / "matches"
CELL, BAR, MARGIN, LINE = 60, 22, 14, 24
BOARD = 8 * CELL
LEFT, TOP = 2 * MARGIN + BAR, MARGIN + LINE
# The chart goes to the right of the board; its left margin holds the scale.
CHART_LEFT, CHART_WIDTH = LEFT + BOARD + 70, 400
WIDTH = CHART_LEFT + CHART_WIDTH + 2 * MARGIN
HEIGHT = TOP + BOARD + 5 * LINE + MARGIN
LIGHT, DARK, RECENT = (0.93, 0.93, 0.87), (0.46, 0.58, 0.36), (0.96, 0.86, 0.35)
PAPER, INK, FAINT = (0.13, 0.13, 0.13), (0.95, 0.95, 0.95), (0.65, 0.65, 0.65)
ELO, ELO_BAND = (0.20, 0.55, 0.93), (0.14, 0.25, 0.37)
PIECES = dict(zip("kqrbnp", "♚♛♜♝♞♟"))
# Seconds per move. None plays each move in the time it really took.
SPEEDS = [None, 0.25, 0.5, 1, 2, 4]
END_PAUSE = 4
REFRESH = 2  # Seconds between looks at the match log.
TAIL = 60_000  # Bytes; a game takes a few thousand.


def tail(path):
    with open(path, "rb") as file:
        file.seek(max(path.stat().st_size - TAIL, 0))
        return file.read().decode("utf-8", errors="ignore")


def current_match():
    files = list(MATCHES.glob("*/games.pgn"))
    return max(files, key=lambda path: path.stat().st_mtime, default=None)


def latest_game(path):
    """The last complete game in the file: its tags and text."""
    games = re.split(r"(?m)^(?=\[Event )", tail(path))
    for game in reversed(games):
        tags = dict(re.findall(r'(?m)^\[(\w+) "(.*)"\]$', game))
        if tags.get("Event") and re.search(r"(1-0|0-1|1/2-1/2)\s*$", game):
            return tags, game
    return None


def place_in_pair(folder, tags):
    """Which opening this is and, in its second game, how the first one ended."""
    log = folder / "fastchess.log"
    if not log.exists():
        return "", ""
    # Games 1 and 2 use the first opening, games 3 and 4 the second, and so on.
    pair = int(tags["Round"])
    first, second = 2 * pair - 1, 2 * pair
    players = f"({tags['White']} vs {tags['Black']})"
    swapped = f"({tags['Black']} vs {tags['White']})"
    text = tail(log)
    if f"Finished game {first} {players}" in text:
        return f"1ª partida da abertura {pair}", ""
    if f"Finished game {second} {players}" not in text:
        return f"Abertura {pair}", ""
    found = re.search(rf"Finished game {first} {re.escape(swapped)}: (\S+)", text)
    endings = {
        "1-0": f"{tags['Black']} venceu, de brancas",
        "0-1": f"{tags['White']} venceu, de pretas",
        "1/2-1/2": "empate",
    }
    ending = endings.get(found[1], "sem resultado") if found else "ainda em jogo"
    return f"2ª partida da abertura {pair}", f"Na 1ª partida: {ending}"


def number(value, places=1):
    return f"{value:+.{places}f}".replace(".", ",").replace("-", "−")


def standing(folder):
    """How the match is going, from the last summary in the log."""
    log = tail(folder / "fastchess.log") if (folder / "fastchess.log").exists() else ""
    elo = matches.elo_history(log)
    games = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", log)
    names = re.findall(r"Results of (.+) vs (.+) \(", log)
    ratio = re.findall(r"LLR: (-?[\d.]+) .*?\((-?[\d.]+), (-?[\d.]+)\)", log)
    if not (elo and games and names):
        return "Aguardando o primeiro resumo", ""
    total, wins, losses, draws = games[-1]
    first = f"{names[-1][0]}: {wins} V, {draws} E, {losses} D em {total} partidas"
    _, value, margin = elo[-1]
    second = f"Elo {number(value, 0)} ± {margin:.0f}"
    if ratio:
        now, low, high = map(float, ratio[-1])
        second += f" · evidência {number(now)} (termina em {number(low)} ou {number(high)})"
    return first, second


def round_step(span, count):
    """A round distance between the marks of a scale with about `count` marks."""
    rough = max(span, 1) / count
    power = 10 ** math.floor(math.log10(rough))
    step = next(power * n for n in (1, 2, 5, 10) if power * n >= rough)
    return max(int(step), 1)


class Window(Gtk.Window):
    def __init__(self, match):
        super().__init__(title="LBF Chess: partidas do teste")
        self.match = match
        self.shown = None
        self.tags, self.steps, self.index = {}, [], -1
        self.status, self.place = ("", ""), ("", "")
        self.folder, self.log_size = None, None
        self.history, self.new_engine = [], ""
        self.speed, self.paused, self.timer = 2, False, None
        self.set_resizable(False)
        self.area = Gtk.DrawingArea()
        self.area.set_size_request(WIDTH, HEIGHT)
        self.area.connect("draw", self.draw)
        self.add(self.area)
        self.connect("destroy", Gtk.main_quit)
        self.connect("key-press-event", self.key)
        self.advance()
        GLib.timeout_add_seconds(REFRESH, self.refresh)

    def refresh(self):
        """Reads the match log again if it grew, whatever game is on screen."""
        log = self.folder / "fastchess.log" if self.folder else None
        if log and log.exists() and self.log_size != (log, log.stat().st_size):
            self.log_size = (log, log.stat().st_size)
            text = log.read_text(errors="ignore")
            self.history = matches.elo_history(text)
            names = re.findall(r"Results of (.+) vs .+ \(", text)
            self.new_engine = names[-1] if names else ""
            self.status = standing(self.folder)
            self.area.queue_draw()
        return True

    def load(self):
        """Opens the latest game if it is not the one just shown."""
        path = self.match / "games.pgn" if self.match else current_match()
        if path is None or not path.exists():
            return False
        self.folder = path.parent
        self.refresh()
        found = latest_game(path)
        if found is None or found[1] == self.shown:
            return False
        self.tags, self.shown = found
        self.place = place_in_pair(self.folder, self.tags)
        try:
            self.steps = replay.steps(self.shown)
        except (ValueError, AttributeError):  # E.g. does not start from move 1.
            self.steps = []
        self.index = -1
        return bool(self.steps)

    def advance(self):
        """Shows the next move and schedules the one after it."""
        self.timer = None
        if self.index + 1 < len(self.steps):
            self.index += 1
        elif not self.load():
            self.schedule(2)
            self.area.queue_draw()
            return
        self.area.queue_draw()
        if self.index + 1 == len(self.steps):
            # The first game of the pair may have ended in the meantime.
            self.place = place_in_pair(self.folder, self.tags)
            self.schedule(END_PAUSE)
        else:
            pace = SPEEDS[self.speed]
            self.schedule(self.steps[self.index + 1].seconds if pace is None else pace)

    def schedule(self, seconds):
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = None
        if not self.paused:
            self.timer = GLib.timeout_add(max(int(seconds * 1000), 30), self.advance)

    def key(self, _, event):
        name = Gdk.keyval_name(event.keyval)
        if name == "space":
            self.paused = not self.paused
        elif name == "Up":
            self.speed = max(self.speed - 1, 0)
        elif name == "Down":
            self.speed = min(self.speed + 1, len(SPEEDS) - 1)
        elif name in ("Left", "Right"):
            self.paused = True
            change = 1 if name == "Right" else -1
            self.index = min(max(self.index + change, -1), len(self.steps) - 1)
        elif name in ("n", "N"):
            self.steps, self.index, self.paused = [], -1, False
        elif name == "Escape":
            self.destroy()
            return
        self.schedule(0)
        self.area.queue_draw()

    def draw(self, _, context):
        context.set_source_rgb(*PAPER)
        context.paint()
        step = self.steps[self.index] if 0 <= self.index < len(self.steps) else None
        board = step.board if step else replay.START
        self.draw_board(context, board, step.squares if step else ())
        # Opening moves have no score; the bar keeps the last one known.
        scores = [s.score for s in self.steps[: self.index + 1] if s.score is not None]
        self.draw_bar(context, scores[-1] if scores else 0)
        self.draw_chart(context)

        def line(row, text, color=FAINT, right=None):
            y = TOP - 9 if row < 0 else TOP + BOARD + 18 + row * LINE
            self.text(context, text, LEFT, y, color)
            if right:
                self.text(context, right, LEFT + BOARD, y, color, align_right=True)

        line(-1, f"Pretas: {self.tags.get('Black', '')}", INK, self.place[0])
        over = bool(self.steps) and self.index + 1 == len(self.steps)
        count = f"lance {self.index // 2 + 1} de {(len(self.steps) + 1) // 2}"
        moves = f"{step.move}  ·  {count}" if step else ""
        result = self.tags.get("Result", "") if over else moves
        line(0, f"Brancas: {self.tags.get('White', '')}", INK, result)
        line(1, self.place[1], INK)
        line(2, self.status[0])
        line(3, self.status[1])
        pace = SPEEDS[self.speed]
        pace = "ritmo real" if pace is None else f"{pace:g} s por lance".replace(".", ",")
        state = "pausado" if self.paused else pace
        line(4, f"{state}  ·  espaço pausa  ·  ↑↓ ritmo  ·  ←→ lance  ·  N próxima")

    def draw_board(self, context, board, recent):
        for index, piece in enumerate(board):
            x, y = LEFT + index % 8 * CELL, TOP + (7 - index // 8) * CELL
            shade = LIGHT if (index % 8 + index // 8) % 2 else DARK
            context.set_source_rgb(*(RECENT if index in recent else shade))
            context.rectangle(x, y, CELL, CELL)
            context.fill()
            if piece == ".":
                continue
            context.select_font_face("DejaVu Sans")
            context.set_font_size(CELL * 0.82)
            glyph = PIECES[piece.lower()]
            box = context.text_extents(glyph)
            context.move_to(
                x + (CELL - box.width) / 2 - box.x_bearing,
                y + (CELL - box.height) / 2 - box.y_bearing,
            )
            context.text_path(glyph)
            white = piece.isupper()
            context.set_source_rgb(*((1, 1, 1) if white else (0.12, 0.12, 0.12)))
            context.fill_preserve()
            context.set_source_rgb(*((0.12, 0.12, 0.12) if white else (0.85, 0.85, 0.85)))
            context.set_line_width(1.4 if white else 0.6)
            context.stroke()

    def draw_chart(self, context):
        """How the estimated Elo changed during the match, like elo.png."""
        self.text(context, "Diferença de força estimada (Elo)", CHART_LEFT, TOP - 9, INK)
        rows = self.history
        if len(rows) < 2:
            text = "O gráfico começa depois de dois resumos."
            self.text(context, text, CHART_LEFT, TOP + 18, FAINT)
            return
        last, value, margin = rows[-1]
        now = f"{number(value, 0)} ± {margin:.0f}"
        self.text(context, now, CHART_LEFT + CHART_WIDTH, TOP - 9, INK, True)
        # Early estimates swing too much to fit in the chart.
        settled = [row for row in rows if row[0] >= last * 0.1]
        low = min(0, *(value - margin for _, value, margin in settled))
        high = max(0, *(value + margin for _, value, margin in settled))
        space = 0.08 * (high - low)
        low, high = low - space, high + space

        def across(games):
            return CHART_LEFT + CHART_WIDTH * games / last

        def down(elo):
            return TOP + BOARD * (high - elo) / (high - low)

        step = round_step(high - low, 7)
        marks = range(math.ceil(low / step) * step, math.floor(high) + 1, step)
        for mark in marks:
            label = "0" if mark == 0 else number(mark, 0)
            self.text(context, label, CHART_LEFT - 8, down(mark) + 4, FAINT, True)
        step = round_step(last, 4)
        for mark in range(0, last + 1, step):
            label = f"{mark:,}".replace(",", ".")
            end = mark == last
            x = across(mark) + (4 if end else 4 * len(label) if mark else 0)
            self.text(context, label, x, TOP + BOARD + 18, FAINT, mark > 0)
        self.text(context, "Partidas", CHART_LEFT, TOP + BOARD + 18 + LINE, FAINT)

        context.save()
        context.rectangle(CHART_LEFT, TOP, CHART_WIDTH, BOARD)
        context.clip()
        for games, value, margin in rows:
            context.line_to(across(games), down(value + margin))
        for games, value, margin in reversed(rows):
            context.line_to(across(games), down(value - margin))
        context.close_path()
        context.set_source_rgb(*ELO_BAND)
        context.fill()
        context.set_source_rgba(1, 1, 1, 0.1)
        for mark in marks:
            context.rectangle(CHART_LEFT, round(down(mark)), CHART_WIDTH, 1)
            context.fill()
        context.set_source_rgb(*FAINT)
        context.set_line_width(1)
        context.set_dash([4, 3])
        context.move_to(CHART_LEFT, down(0))
        context.line_to(CHART_LEFT + CHART_WIDTH, down(0))
        context.stroke()
        context.set_dash([])
        context.set_source_rgb(*ELO)
        context.set_line_width(2)
        for games, value, _ in rows:
            context.line_to(across(games), down(value))
        context.stroke()
        context.restore()

        notes = [
            "Linha: estimativa. Faixa: margem de 95%.",
            "Tracejado: forças iguais.",
            f"Acima de 0: {self.new_engine} na frente.",
        ]
        for row, note in enumerate(notes, 2):
            y = TOP + BOARD + 18 + row * LINE
            self.text(context, note, CHART_LEFT, y, FAINT)

    def draw_bar(self, context, score):
        share = replay.white_share(score)
        context.set_source_rgb(0.25, 0.25, 0.25)
        context.rectangle(MARGIN, TOP, BAR, BOARD)
        context.fill()
        context.set_source_rgb(0.96, 0.96, 0.96)
        context.rectangle(MARGIN, TOP + BOARD * (1 - share), BAR, BOARD * share)
        context.fill()
        context.set_source_rgb(0.85, 0.35, 0.25)
        context.rectangle(MARGIN, TOP + BOARD / 2 - 0.5, BAR, 1)
        context.fill()
        label = ("+" if score > 0 else "−") + "M" if math.isinf(score) else number(score)
        self.text(context, label, MARGIN - 6, TOP + BOARD + 18, INK)

    @staticmethod
    def text(context, text, x, y, color, align_right=False):
        context.select_font_face("DejaVu Sans")
        context.set_font_size(12)
        if align_right:
            x -= context.text_extents(text).x_advance
        context.set_source_rgb(*color)
        context.move_to(x, y)
        context.show_text(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "match",
        type=pathlib.Path,
        nargs="?",
        help="folder with games.pgn; by default, the match that is being played",
    )
    os.nice(19)  # The games always come first.
    Window(parser.parse_args().match).show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
