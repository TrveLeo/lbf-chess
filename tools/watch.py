#!/usr/bin/env python3
"""Shows the games being played, in a small window.

Example:
    taskset -c 8-11 tools/watch.py

It follows matches played by fastchess and games that examples/selfplay.rs plays
to collect training samples, or the training itself, whichever is the latest.

fastchess records each game when it ends, so this replays the latest finished
one and then moves on to the next. The bar shows the scores the engines gave
while playing, and the chart shows the summaries that fastchess writes every few
games: nothing is calculated again and the match is not disturbed. In a
collection, the charts show the statistics that selfplay writes for each batch.
In a match of run_ladder.py, the score has a line for each level.
While examples/train.rs trains a network, there is no game to show, and the
window has the errors of each pass.

With --review ENGINE, a strong engine and the two players judge every move, as in
tools/review.py. The next game is reviewed while the current one is shown, on
the same CPUs as the window.

Needs PyGObject with GTK 3. Window text is in Portuguese.
"""

import argparse
import math
import os
import pathlib
import re
import shutil
import time

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk

import collection
import ladder
import live_review
import matches
import replay

MATCHES = matches.ROOT / "matches"
CELL, BAR, MARGIN, LINE = 60, 22, 14, 24
BOARD = 8 * CELL
LEFT, TOP = 2 * MARGIN + BAR, MARGIN + LINE
# The chart goes to the right of the board; its left margin holds the scale.
CHART_LEFT, CHART_WIDTH = LEFT + BOARD + 70, 400
TALLY = 132  # The score over the charts.
LEVELS, LEVEL = 40, 54  # The score by level: its header and each line.
CHART_GAP = 56  # Between two charts, for the scale of one and the title of the other.
WIDTH = CHART_LEFT + CHART_WIDTH + 2 * MARGIN
HEIGHT = TOP + BOARD + 5 * LINE + MARGIN
LIGHT, DARK, RECENT = (0.93, 0.93, 0.87), (0.46, 0.58, 0.36), (0.96, 0.86, 0.35)
PAPER, INK, FAINT = (0.13, 0.13, 0.13), (0.95, 0.95, 0.95), (0.65, 0.65, 0.65)
ELO, ELO_BAND = (0.20, 0.55, 0.93), (0.14, 0.25, 0.37)
ORANGE = (0.91, 0.40, 0.14)
PIECES = dict(zip("kqrbnp", "♚♛♜♝♞♟"))
# Seconds per move. None plays each move in the time it really took.
SPEEDS = [None, 0.25, 0.5, 1, 2, 4]
END_PAUSE = 4
REFRESH = 2  # Seconds between looks at the match log.
TAIL = 60_000  # Bytes; a game takes a few thousand.
# The panel under the board, with --review.
PANEL = 5 * LINE + 10
LABELS = {
    "brilliant": ("!!", "Brilhante", (0.06, 0.54, 0.50)),
    "great": ("!", "Excelente", (0.18, 0.44, 0.71)),
    "best": ("★", "Melhor", (0.25, 0.49, 0.13)),
    "excellent": ("✓✓", "Ótimo", (0.30, 0.49, 0.20)),
    "good": ("✓", "Bom", (0.37, 0.48, 0.33)),
    "book": ("≡", "Abertura", (0.49, 0.40, 0.31)),
    "forced": ("→", "Único possível", (0.42, 0.42, 0.40)),
    "inaccuracy": ("?!", "Imprecisão", (0.60, 0.42, 0.0)),
    "mistake": ("?", "Erro", (0.72, 0.33, 0.10)),
    "missed": ("✕", "Chance perdida", (0.66, 0.20, 0.43)),
    "blunder": ("??", "Capivarada", (0.75, 0.18, 0.18)),
}
STOPPED = 60  # Seconds without a new game that mean the collection stopped.


def tail(path):
    with open(path, "rb") as file:
        file.seek(max(path.stat().st_size - TAIL, 0))
        return file.read().decode("utf-8", errors="ignore")


def current_match():
    files = [*MATCHES.glob("*/games.pgn"), *MATCHES.glob("*/training.jsonl")]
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


def signed(value):
    return number(value, 0) if value else "0"


def standing(folder):
    """How the match is going, from the last summary in the log."""
    log = tail(folder / "fastchess.log") if (folder / "fastchess.log").exists() else ""
    elo = matches.elo_history(log)
    games = re.findall(r"Games: (\d+), Wins: (\d+), Losses: (\d+), Draws: (\d+)", log)
    names = re.findall(r"Results of (.+) vs (.+) \(", log)
    evidence = matches.sprt_history(log)
    if not (games and names):
        return "Aguardando o primeiro resumo", ""
    total, wins, losses, draws = games[-1]
    first = f"{names[-1][0]}: {wins} V, {draws} E, {losses} D em {total} partidas"
    if not elo:
        return first, "Elo sem margem: poucas partidas ou placar desigual demais"
    _, value, margin = elo[-1]
    second = f"Elo {number(value, 0)} ± {margin:.0f}"
    if evidence:
        _, now, low, high, *_ = evidence[-1]
        second += f" · evidência {number(now)} (termina em {number(low)} ou {number(high)})"
    return first, second


def percent(value):
    return "–" if value is None else f"{value:.1f}%".replace(".", ",")


def thousands(value):
    return f"{value:,.0f}".replace(",", ".")


def millions(value):
    return f"{value / 1e6:.2f} milhões".replace(".", ",")


def duration(seconds):
    minutes = round(seconds / 60)
    if minutes < 60:
        return f"{minutes} min"
    return f"{minutes // 60} h {minutes % 60:02} min"


def round_step(span, count):
    """A round distance between the marks of a scale with about `count` marks."""
    rough = max(span, 1) / count
    power = 10 ** math.floor(math.log10(rough))
    step = next(power * n for n in (1, 2, 5, 10) if power * n >= rough)
    return max(int(step), 1)


class Window(Gtk.Window):
    def __init__(self, match, reviewer=None):
        super().__init__(title="LBF Chess: partidas")
        self.match = match
        self.shown = None
        self.tags, self.steps, self.index = {}, [], -1
        self.start = replay.START
        self.status, self.place = ("", ""), ("", "")
        self.folder, self.log_size = None, None
        self.history, self.evidence, self.new_engine = [], [], ""
        self.tally = None
        self.ladder, self.ladders = None, ladder.Reader()
        self.collection, self.progress_size = None, None
        self.training = []
        self.reviewer, self.review = reviewer, None
        self.speed, self.paused, self.timer = 2, False, None
        self.set_resizable(False)
        self.area = Gtk.DrawingArea()
        self.area.set_size_request(WIDTH, HEIGHT + (PANEL if reviewer else 0))
        self.area.connect("draw", self.draw)
        self.add(self.area)
        self.connect("destroy", Gtk.main_quit)
        self.connect("key-press-event", self.key)
        self.advance()
        GLib.timeout_add_seconds(REFRESH, self.refresh)

    def refresh(self):
        """Reads the statistics again if they grew, whatever game is on screen."""
        progress = self.folder / "progress.jsonl" if self.folder else None
        if progress and progress.exists():
            if self.progress_size != (progress, progress.stat().st_size):
                self.progress_size = (progress, progress.stat().st_size)
                self.collection = collection.read(progress.read_text(errors="ignore"))
            self.area.queue_draw()  # The time left changes on its own.
        elif self.progress_size:
            self.collection, self.progress_size = None, None
        log = self.folder / "fastchess.log" if self.folder else None
        if log and log.exists() and self.log_size != (log, log.stat().st_size):
            self.log_size = (log, log.stat().st_size)
            text = log.read_text(errors="ignore")
            self.history = matches.elo_history(text)
            self.evidence = matches.sprt_history(text)
            names = re.findall(r"Results of (.+) vs .+ \(", text)
            self.new_engine = names[-1] if names else ""
            self.status = standing(self.folder)
            self.tally = matches.tally(text)
            self.area.queue_draw()
        found = self.ladders.read(self.folder) if self.folder else None
        if found != self.ladder:
            self.ladder = found
            self.area.queue_draw()
        return True

    def load(self):
        """Opens the latest game if it is not the one just shown."""
        path = current_match()
        if self.match:
            names = ("training.jsonl", "games.pgn")
            path = next((self.match / n for n in names if (self.match / n).exists()), None)
        if path is None:
            return False
        self.folder, self.training = path.parent, []
        if path.name == "training.jsonl":
            text = path.read_text(errors="ignore")
            self.training = list(collection.json_lines(text))
            return False
        self.refresh()
        found, reviewed = self.next_game(path)
        if found is None or found[1] == self.shown:
            return False
        self.tags, self.shown = found
        self.review = reviewed
        self.place = self.find_place()
        self.start = replay.start(self.shown)[0]
        try:
            self.steps = replay.steps(self.shown)
        except (ValueError, AttributeError):  # E.g. a move that is not legal.
            self.steps = []
        self.index = -1
        return bool(self.steps)

    def next_game(self, path):
        """The game to show and its review, if there is to be one."""
        # Collections have too many games, and no opponents to compare.
        if not self.reviewer or (path.parent / "progress.jsonl").exists():
            return latest_game(path), None
        taken = self.reviewer.take(path)
        self.reviewer.prepare(path)
        return taken or (None, None)

    @property
    def collecting(self):
        return self.tags.get("Event") == "Self-play"

    def find_place(self):
        if self.collecting:
            return f"Partida {thousands(int(self.tags['Round']))}", ""
        return place_in_pair(self.folder, self.tags)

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
            self.place = self.find_place()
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
        if self.folder and (self.folder / "training.jsonl").exists():
            self.draw_training(context)
            return
        step = self.steps[self.index] if 0 <= self.index < len(self.steps) else None
        board = step.board if step else self.start
        self.draw_board(context, board, step.squares if step else ())
        if self.review:
            self.draw_review(context, step)
        else:
            # Opening moves have no score; the bar keeps the last one known.
            scores = [s.score for s in self.steps[: self.index + 1] if s.score is not None]
            score = scores[-1] if scores else 0
            label = ("+" if score > 0 else "−") + "M" if math.isinf(score) else number(score)
            self.draw_bar(context, replay.white_share(score), label)
            if self.reviewer and not self.collecting:
                text = self.reviewer.error or "Analisando a primeira partida..."
                self.text(context, text, LEFT, HEIGHT + 14, FAINT)
        if self.collecting:
            self.draw_collection(context)
        else:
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
        """How the estimated Elo changed during the match, like elo.png.

        Under it, in a test that decides when to stop, the evidence, like sprt.png.
        """
        rows = self.history
        title = "Diferença de força estimada (Elo)"
        start = TOP
        if self.ladder:
            self.draw_ladder(context)
            start += LEVELS + LEVEL * len(self.ladder.levels) + CHART_GAP - LINE
        elif self.tally:
            self.draw_tally(context)
            start += TALLY
        if len(rows) < 2:
            self.text(context, title, CHART_LEFT, start - 9, INK)
            text = "Começa quando houver dois resumos com margem."
            self.text(context, text, CHART_LEFT, start + 18, FAINT)
            return
        last, value, margin = rows[-1]
        # Early estimates swing too much to fit in the chart.
        settled = [row for row in rows if row[0] >= last * 0.1]
        low = min(0, *(value - margin for _, value, margin in settled))
        high = max(0, *(value + margin for _, value, margin in settled))
        evidence = self.evidence
        room = TOP + BOARD - start
        height = (room - CHART_GAP) // 2 if evidence else room
        self.text(context, title, CHART_LEFT, start - 9, INK)
        now = f"{number(value, 0)} ± {margin:.0f}"
        self.text(context, now, CHART_LEFT + CHART_WIDTH, start - 9, INK, True)
        band = [(games, value + margin) for games, value, margin in rows]
        band += [(games, value - margin) for games, value, margin in reversed(rows)]
        line = [(games, value) for games, value, _ in rows]
        self.draw_plot(context, start, height, last, (low, high), line, band, {0: ""})
        notes = [
            "Linha: estimativa. Faixa: margem de 95%.",
            "Tracejado: forças iguais.",
            f"Acima de 0: {self.new_engine} na frente.",
        ]
        if evidence:
            _, ratio, lower, upper, elo0, elo1 = evidence[-1]
            top = start + height + CHART_GAP
            self.text(context, "Evidência acumulada (SPRT)", CHART_LEFT, top - 9, INK)
            self.text(context, number(ratio), CHART_LEFT + CHART_WIDTH, top - 9, INK, True)
            line = [(0, 0), *((row[0], row[1]) for row in evidence)]
            ratios = [ratio for _, ratio in line]
            limits = {
                upper: f"Aceita {signed(elo1)} Elo",
                lower: f"Aceita {signed(elo0)} Elo",
            }
            span = min(lower, *ratios), max(upper, *ratios)
            self.draw_plot(context, top, height, last, span, line, [], limits)
            notes = [
                f"Elo: faixa de 95%; acima de 0, {self.new_engine} na frente.",
                "Evidência: o teste termina quando a linha",
                "cruza um dos limites tracejados.",
            ]
        self.text(context, "Partidas", CHART_LEFT, TOP + BOARD + 18 + LINE, FAINT)
        for row, note in enumerate(notes, 2):
            y = TOP + BOARD + 18 + row * LINE
            self.text(context, note, CHART_LEFT, y, FAINT)

    def draw_tally(self, context):
        """The score in large type, counted game by game, over the charts."""
        name, wins, draws, losses, planned = self.tally
        games = wins + draws + losses
        self.text(context, f"Placar de {name}", CHART_LEFT, TOP - 9, INK)
        progress = f"{games} de {planned} partidas"
        self.text(context, progress, CHART_LEFT + CHART_WIDTH, TOP - 9, INK, True)
        columns = [("vitórias", wins, ELO), ("empates", draws, FAINT), ("derrotas", losses, ORANGE)]
        left = CHART_LEFT
        for column, (label, count, color) in enumerate(columns):
            x = CHART_LEFT + column * CHART_WIDTH / 4
            self.text(context, str(count), x, TOP + 40, color, size=38)
            self.text(context, label, x, TOP + 60, INK)
            width = CHART_WIDTH * count / max(games, 1)
            context.set_source_rgb(*color)
            context.rectangle(left, TOP + 74, width, 14)
            context.fill()
            left += width
        share = percent(100 * (wins + draws / 2) / max(games, 1))
        right = CHART_LEFT + CHART_WIDTH
        self.text(context, share, right, TOP + 40, INK, True, size=24)
        self.text(context, "dos pontos", right, TOP + 60, INK, True)

    def draw_ladder(self, context):
        """The score in every level, next to the reference and the least to pass."""
        found, right = self.ladder, CHART_LEFT + CHART_WIDTH
        self.text(context, f"{found.name} contra {found.opponent}", CHART_LEFT, TOP - 9, INK)
        progress = f"{found.games} de {found.planned * len(found.levels)}"
        self.text(context, progress, right, TOP - 9, INK, True)

        def line(y, cells):
            # Each column ends in one of these places, but the first starts in it.
            for x, (text, color, size) in zip((0, 105, 150, 195, 270, 340, 400), cells):
                self.text(context, text, CHART_LEFT + x, y, color, x > 0, size)

        names = ("nível", "vitórias", "emp.", "derr.", "pontos", "referência", "mínimo")
        line(TOP + 16, [(name, FAINT, 11) for name in names])
        for row, level in enumerate(found.levels):
            y = TOP + LEVELS + row * LEVEL
            ink = INK if level.started else FAINT
            cells = [
                (str(level.elo), ink, 18),
                (str(level.wins), ELO, 18),
                (str(level.draws), ink, 18),
                (str(level.losses), ORANGE, 18),
                (percent(level.share), ink, 18),
                (percent(level.reference), FAINT, 13),
                (percent(level.fail_below), FAINT, 13),
            ]
            line(y, cells)
            context.set_source_rgb(0.22, 0.22, 0.22)
            context.rectangle(CHART_LEFT, y + 9, CHART_WIDTH, 10)
            context.fill()
            left = CHART_LEFT
            counts = ((level.wins, ELO), (level.draws, FAINT), (level.losses, ORANGE))
            for count, color in counts:
                width = CHART_WIDTH * count / found.planned
                context.set_source_rgb(*color)
                context.rectangle(left, y + 9, width, 10)
                context.fill()
                left += width
            if level.games < found.planned:
                note = f"{level.games} de {found.planned}" if level.started else "aguardando"
                self.text(context, note, right, y + 32, FAINT, True, size=11)

    def draw_plot(self, context, top, height, last, span, line, band, limits):
        """A line, with a band behind it, over the games played.

        `limits` has the heights of the dashed lines and the text of each one.
        """
        space = 0.08 * (span[1] - span[0])
        low, high = span[0] - space, span[1] + space

        def across(games):
            return CHART_LEFT + CHART_WIDTH * games / last

        def down(value):
            return top + height * (high - value) / (high - low)

        step = round_step(high - low, height / 70)
        marks = range(math.ceil(low / step) * step, math.floor(high) + 1, step)
        for mark in marks:
            label = "0" if mark == 0 else number(mark, 0)
            self.text(context, label, CHART_LEFT - 8, down(mark) + 4, FAINT, True)
        step = round_step(last, 4)
        for mark in range(0, last + 1, step):
            label = f"{mark:,}".replace(",", ".")
            end = mark == last
            x = across(mark) + (4 if end else 4 * len(label) if mark else 0)
            self.text(context, label, x, top + height + 18, FAINT, mark > 0)

        context.save()
        context.rectangle(CHART_LEFT, top, CHART_WIDTH, height)
        context.clip()
        if band:
            for games, value in band:
                context.line_to(across(games), down(value))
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
        for limit in limits:
            context.move_to(CHART_LEFT, down(limit))
            context.line_to(CHART_LEFT + CHART_WIDTH, down(limit))
            context.stroke()
        context.set_dash([])
        context.set_source_rgb(*ELO)
        context.set_line_width(2)
        for games, value in line:
            context.line_to(across(games), down(value))
        context.stroke()
        context.restore()
        # Inside the limits, on the left, where the line starts far from both.
        for limit, text in limits.items():
            y = down(limit) + (16 if limit > 0 else -7)
            self.text(context, text, CHART_LEFT + 4, y, FAINT)

    def draw_training(self, context):
        """How the errors of the network change from one pass to the next."""
        left, right, top = 70, WIDTH - 2 * MARGIN, 110
        width, height = right - left, HEIGHT - top - 100
        title = f"Treino da rede: {self.folder.name}"
        self.text(context, title, left, TOP - 9, INK)
        rows = self.training
        if not rows:
            self.text(context, "Aguardando a primeira volta.", left, TOP + 18, FAINT)
            return
        now, passes = rows[-1], rows[-1]["passes"]
        share = now["pass"] / passes
        recent = rows[-5:]
        pace = sum(row["seconds"] for row in recent) / len(recent)
        ending = "terminado"
        if share < 1:
            ending = f"faltam {duration((passes - now['pass']) * pace)}"
        self.text(context, ending, right, TOP - 9, INK, True)
        for color, size in ((ELO_BAND, 1), (ELO, share)):
            context.set_source_rgb(*color)
            context.rectangle(left, TOP, width * size, 12)
            context.fill()
        speed = f"{millions(now['samples'] / pace)} de posições por segundo"
        done = f"volta {now['pass']} de {passes}  ·  {speed}"
        rate = f"{now['rate']:.6f}".replace(".", ",")
        self.text(context, f"{done}  ·  passo {rate}", left, TOP + 30, FAINT)
        gain = 1 - now["held_out"] / now["current"]
        gain = f"Erro {abs(gain):.1%} {'menor' if gain > 0 else 'maior'}".replace(".", ",")
        self.text(context, f"{gain} que o da avaliação atual", right, TOP + 30, INK, True)

        lines = [
            ("Partidas separadas", "held_out", ELO),
            ("Partidas do treino", "training", ORANGE),
            ("Avaliação atual, nas partidas separadas", "current", FAINT),
        ]
        values = [row[name] for row in rows for _, name, _ in lines]
        space = 0.08 * (max(values) - min(values)) or 0.001
        low, high = min(values) - space, max(values) + space

        def down(error):
            return top + height * (high - error) / (high - low)

        step = round_step((high - low) * 1e6, 7) / 1e6
        for mark in range(math.ceil(low / step), math.floor(high / step) + 1):
            context.set_source_rgba(1, 1, 1, 0.1)
            context.rectangle(left, round(down(mark * step)), width, 1)
            context.fill()
            label = f"{mark * step:.5f}".replace(".", ",")
            self.text(context, label, left - 8, down(mark * step) + 4, FAINT, True)
        self.text(context, "Volta 1", left, top + height + 18, FAINT)
        self.text(context, f"{passes}", right, top + height + 18, FAINT, True)
        x = left
        for name, field, color in lines:
            context.set_source_rgb(*color)
            context.set_line_width(2)
            context.new_path()  # Texts leave a point behind.
            for row in rows:
                across = left + width * (row["pass"] - 1) / max(passes - 1, 1)
                context.line_to(across, down(row[field]))
            context.stroke()
            context.arc(across, down(now[field]), 4, 0, 2 * math.pi)
            context.fill()
            y = top + height + 48
            context.rectangle(x, y - 5, 16, 3)
            context.fill()
            label = f"{name}: {now[field]:.5f}".replace(".", ",")
            self.text(context, label, x + 22, y, INK)
            x += 60 + context.text_extents(label).x_advance
        note = "Erro médio ao prever a mistura de nota e resultado. Menor é melhor."
        self.text(context, note, left, top + height + 74, FAINT)

    def draw_collection(self, context):
        """How the collection of training samples is going."""
        right = CHART_LEFT + CHART_WIDTH
        self.text(context, "Coleta de posições para o treino", CHART_LEFT, TOP - 9, INK)
        now = self.collection
        if now is None:
            text = "Os gráficos começam depois do primeiro lote de partidas."
            self.text(context, text, CHART_LEFT, TOP + 18, FAINT)
            return
        idle = time.time() - (self.folder / "games.pgn").stat().st_mtime
        since_batch = time.time() - (self.folder / "progress.jsonl").stat().st_mtime
        if now.finished:
            state, left = "terminada", ""
        elif idle > STOPPED:
            state, left = f"parada há {duration(idle)}", ""
        else:
            seconds = now.seconds_left(since_batch)
            end = time.localtime(time.time() + seconds)
            state = time.strftime("termina perto das %H:%M", end)
            left = f"faltam {duration(seconds)}"
        self.text(context, state, right, TOP - 9, INK, True)

        share = min(now.games / now.goal, 1)
        context.set_source_rgb(*ELO_BAND)
        context.rectangle(CHART_LEFT, TOP, CHART_WIDTH, 12)
        context.fill()
        context.set_source_rgb(*ELO)
        context.rectangle(CHART_LEFT, TOP, CHART_WIDTH * share, 12)
        context.fill()
        done = f"{thousands(now.games)} de {thousands(now.goal)} partidas ({share:.0%})"
        self.text(context, done, CHART_LEFT, TOP + 30, INK)
        self.text(context, left, right, TOP + 30, INK, True)
        averages = [
            f"{thousands(now.samples)} posições",
            f"{now.plies / 2:.0f} lances por partida",
            f"distância {now.depth:.1f}".replace(".", ","),
        ]
        self.text(context, "  ·  ".join(averages), CHART_LEFT, TOP + 50, FAINT)

        self.draw_speeds(context, TOP + 84, now.speeds)
        self.draw_outcomes(context, TOP + 232, now)
        pawns = {column: number(column - 10, 0) for column in (5, 15)}
        pawns |= {0: "≤ −10", 10: "0", 20: "≥ +10"}
        title = "Notas, em peões (acima de 0: brancas melhores)"
        self.draw_columns(context, TOP + 310, title, now.scores, pawns)
        pieces = {n - 2: str(n) for n in (2, 8, 14, 20, 26, 32)}
        title = "Peças no tabuleiro"
        self.draw_columns(context, TOP + 458, title, now.pieces[2:], pieces)

    def draw_speeds(self, context, y, speeds):
        """Samples per hour in each batch. `y` is the line of the title."""
        self.text(context, "Posições por hora, em cada lote", CHART_LEFT, y, INK)
        last, speed = speeds[-1]
        right = CHART_LEFT + CHART_WIDTH
        self.text(context, f"agora {millions(speed)}", right, y, INK, True)
        top, height = y + 10, 90
        high = 1.1 * max(speed for _, speed in speeds)
        step = round_step(high, 3)
        for mark in range(0, int(high) + 1, step):
            level = top + height * (1 - mark / high)
            context.set_source_rgba(1, 1, 1, 0.1)
            context.rectangle(CHART_LEFT, round(level), CHART_WIDTH, 1)
            context.fill()
            label = f"{mark / 1e6:g} mi".replace(".", ",") if mark else "0"
            self.text(context, label, CHART_LEFT - 8, level + 4, FAINT, True)
        context.set_source_rgb(*ELO)
        context.set_line_width(2)
        context.new_path()  # Texts leave a point behind.
        for games, speed in speeds:
            context.line_to(
                CHART_LEFT + CHART_WIDTH * games / last, top + height * (1 - speed / high)
            )
        context.stroke()
        if len(speeds) == 1:
            context.arc(right - 4, top + height * (1 - speed / high), 4, 0, 2 * math.pi)
            context.fill()
        self.text(context, "0", CHART_LEFT, top + height + 16, FAINT)
        label = f"{thousands(last)} partidas"
        self.text(context, label, right, top + height + 16, FAINT, True)

    def draw_outcomes(self, context, y, now):
        self.text(context, "Resultados das partidas", CHART_LEFT, y, INK)
        outcomes = [
            ("Brancas", now.white, (0.93, 0.93, 0.93)),
            ("Empates", now.draws, (0.55, 0.55, 0.55)),
            ("Pretas", now.black, (0.30, 0.30, 0.30)),
        ]
        x = CHART_LEFT
        for place, (name, games, color) in enumerate(outcomes):
            width = CHART_WIDTH * games / now.games
            context.set_source_rgb(*color)
            context.rectangle(x, y + 10, max(width - 2, 0), 16)
            context.fill()
            x += width
            # Names stay in fixed places, so that they never overlap.
            left = CHART_LEFT + place * CHART_WIDTH / 3
            context.rectangle(left, y + 35, 9, 9)
            context.fill()
            label = f"{name} {100 * games / now.games:.1f}%".replace(".", ",")
            self.text(context, label, left + 15, y + 44, FAINT)

    def draw_columns(self, context, y, title, values, labels):
        """A column for each value; `labels` has the names of some of them."""
        self.text(context, title, CHART_LEFT, y, INK)
        top, height, width = y + 10, 90, CHART_WIDTH / len(values)
        total, high = max(sum(values), 1), max(*values, 1)
        peak = f"{100 * high / total:.0f}%"
        self.text(context, peak, CHART_LEFT - 8, top + 8, FAINT, True)
        self.text(context, "0", CHART_LEFT - 8, top + height + 4, FAINT, True)
        context.set_source_rgba(1, 1, 1, 0.1)
        for level in (top, top + height):
            context.rectangle(CHART_LEFT, level, CHART_WIDTH, 1)
        context.fill()
        context.set_source_rgb(*ELO)
        for column, value in enumerate(values):
            size = height * value / high
            context.rectangle(
                CHART_LEFT + column * width + 1, top + height - size, width - 2, size
            )
        context.fill()
        for column, label in labels.items():
            context.set_font_size(12)
            size = context.text_extents(label).x_advance
            x = CHART_LEFT + (column + 0.5) * width - size / 2
            x = min(max(x, CHART_LEFT), CHART_LEFT + CHART_WIDTH - size)
            self.text(context, label, x, top + height + 16, FAINT)

    def draw_review(self, context, step):
        """The bar, the mark on the board and what each engine thinks."""
        views = [self.review, *self.review["also"]]
        if step is None:
            share, label = self.review["startShare"], self.review["startScore"]
        else:
            move = self.review["moves"][self.index]
            share, label = move["share"], move["score"]
        self.draw_bar(context, share / 100, label)

        top = HEIGHT + 14
        self.text(context, "Este lance, segundo cada engine", LEFT, top, INK)
        for row, view in enumerate(views, 1):
            y = top + row * LINE
            self.text(context, view["name"][:22], LEFT, y, FAINT)
            if step is None:
                continue
            opinion = view["moves"][self.index]
            self.mark(context, opinion["label"], LEFT + 168, y - 4, 10)
            self.text(context, LABELS[opinion["label"]][1], LEFT + 186, y, INK)
            self.text(context, opinion["score"], LEFT + 340, y, INK, True)
            if opinion["best"]:
                self.text(context, f"melhor: {opinion['line'][0]}", LEFT + 356, y, FAINT)
        if step:
            x = LEFT + (step.squares[1] % 8 + 1) * CELL - 7
            y = TOP + (7 - step.squares[1] // 8) * CELL + 7
            self.mark(context, move["label"], min(x, LEFT + BOARD - 8), max(y, TOP + 8), 14)

        columns = CHART_LEFT + CHART_WIDTH - 90, CHART_LEFT + CHART_WIDTH
        self.text(context, "Precisão na partida", CHART_LEFT, top, INK)
        for x, title in zip(columns, ("Brancas", "Pretas")):
            self.text(context, title, x, top, FAINT, True)
        for row, view in enumerate(views, 1):
            y = top + row * LINE
            self.text(context, view["name"][:30], CHART_LEFT, y, FAINT)
            for x, side in zip(columns, ("white", "black")):
                self.text(context, percent(view["accuracy"][side]), x, y, INK, True)

    def mark(self, context, label, x, y, radius):
        sign, _, color = LABELS[label]
        context.new_path()
        context.arc(x, y, radius, 0, 2 * math.pi)
        context.set_source_rgb(*color)
        context.fill_preserve()
        context.set_source_rgb(1, 1, 1)
        context.set_line_width(1.5 if radius > 10 else 0)
        context.stroke()
        context.select_font_face("DejaVu Sans")
        context.set_font_size(radius * (0.85 if len(sign) > 1 else 1.1))
        box = context.text_extents(sign)
        context.move_to(
            x - box.width / 2 - box.x_bearing, y - box.height / 2 - box.y_bearing
        )
        context.show_text(sign)
        context.new_path()

    def draw_bar(self, context, share, label):
        context.set_source_rgb(0.25, 0.25, 0.25)
        context.rectangle(MARGIN, TOP, BAR, BOARD)
        context.fill()
        context.set_source_rgb(0.96, 0.96, 0.96)
        context.rectangle(MARGIN, TOP + BOARD * (1 - share), BAR, BOARD * share)
        context.fill()
        context.set_source_rgb(0.85, 0.35, 0.25)
        context.rectangle(MARGIN, TOP + BOARD / 2 - 0.5, BAR, 1)
        context.fill()
        self.text(context, label, MARGIN - 6, TOP + BOARD + 18, INK)

    @staticmethod
    def text(context, text, x, y, color, align_right=False, size=12):
        context.select_font_face("DejaVu Sans")
        context.set_font_size(size)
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
        help="folder to follow; by default, the latest one in matches/",
    )
    parser.add_argument("--review", metavar="ENGINE", help="judge the moves with it")
    parser.add_argument("--nodes", type=int, default=30_000, help="per position, to judge")
    parser.add_argument("--workers", type=int, default=3, help="positions at a time")
    args = parser.parse_args()
    reviewer = None
    if args.review:
        engine = shutil.which(os.path.expanduser(args.review))
        if engine is None:
            parser.error(f"engine not found: {args.review}")
        reviewer = live_review.Reviewer(engine, args.nodes, args.workers, latest_game)
    os.nice(19)  # The games always come first.
    Window(args.match, reviewer).show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
