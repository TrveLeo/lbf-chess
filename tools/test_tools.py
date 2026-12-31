"""Tests of the match tools: python3 -m unittest discover tools"""

import argparse
import cmath
import json
import math
import os
import pathlib
import random
import sys
import tempfile
import unittest
import unittest.mock

import collection
import ladder
import live_review
import load
import matches
import replay
import review
import review_match
import root_orders
import run_ladder
import stats
import validate


class Statistics(unittest.TestCase):
    def test_elo_and_score_are_inverses(self):
        self.assertEqual(stats.elo(0.5), 0)
        self.assertAlmostEqual(stats.elo(stats.expected_score(35)), 35)

    def test_estimate_contains_the_truth_as_often_as_promised(self):
        generator = random.Random(1)
        weights = [1, 4, 8, 6, 3]
        mean = sum(w * p for w, p in zip(weights, stats.PAIR_POINTS)) / sum(weights) / 2
        hits = 0
        for _ in range(1000):
            pairs = generator.choices(stats.PAIR_POINTS, weights, k=300)
            _, low, high = stats.estimate_elo(pairs)
            hits += low <= stats.elo(mean) <= high
        self.assertTrue(930 <= hits <= 970, hits)

    def test_likeliest_distribution_has_the_wanted_mean(self):
        found = stats.likeliest([0.1, 0.2, 0.3, 0.2, 0.2], 0.51)
        self.assertAlmostEqual(sum(found), 1)
        mean = sum(p * points / 2 for p, points in zip(found, stats.PAIR_POINTS))
        self.assertAlmostEqual(mean, 0.51)

    def test_ratio_is_neutral_in_the_middle_and_symmetric(self):
        even = [0.5, 1, 1, 1.5] * 100
        self.assertAlmostEqual(stats.log_likelihood_ratio(even, -5, 5), 0)
        better = [1, 1, 1.5, 0.5, 1.5] * 100
        worse = [2 - points for points in better]
        ratio = stats.log_likelihood_ratio(better, -5, 5)
        self.assertGreater(ratio, 0)
        self.assertAlmostEqual(stats.log_likelihood_ratio(worse, -5, 5), -ratio)

    def test_sprt_makes_few_mistakes(self):
        # Pairs with the variance of real matches and exactly 0 or +40 Elo.
        # The hypotheses are far apart only to keep the simulation short.
        generator = random.Random(1)
        lower, upper = stats.sprt_bounds(0.05, 0.05)
        for truth in (0, 40):
            weights = stats.likeliest(
                [0.05, 0.2, 0.5, 0.2, 0.05], stats.expected_score(truth)
            )
            wrong = 0
            for _ in range(200):
                pairs, ratio = [], 0
                while lower < ratio < upper:
                    pairs += generator.choices(stats.PAIR_POINTS, weights, k=5)
                    ratio = stats.log_likelihood_ratio(pairs, 0, 40)
                wrong += (ratio > 0) != (truth > 0)
            self.assertLessEqual(wrong, 20, truth)


    def test_equilibrium_contains_the_truth_as_often_as_promised(self):
        generator = random.Random(1)
        truth, hits = 2750, 0
        weights = {
            level: stats.likeliest(
                [0.2, 0.1, 0.4, 0.1, 0.2], stats.expected_score(truth - level)
            )
            for level in (2400, 2600, 2800, 3000)
        }
        for _ in range(500):
            levels = {
                level: generator.choices(stats.PAIR_POINTS, w, k=50)
                for level, w in weights.items()
            }
            _, low, high = stats.equilibrium(levels)
            hits += low <= truth <= high
        self.assertTrue(460 <= hits <= 490, hits)

    def test_equilibrium_needs_wins_and_losses(self):
        self.assertIsNone(stats.equilibrium({2400: [2, 2], 2600: [2, 2]}))
        self.assertIsNone(stats.equilibrium({2400: [0, 0]}))
        self.assertEqual(stats.equilibrium({2400: [1, 1]}), [2400, 2400, 2400])


class Reading(unittest.TestCase):
    def test_results_are_counted_by_pair(self):
        games = [
            ("1", "New", "Old", "1-0", "normal"),
            ("2", "New", "Old", "0-1", "normal"),
            ("1", "Old", "New", "1/2-1/2", "normal"),
            ("2", "Old", "New", "1-0", "time forfeit"),
            ("3", "New", "Old", "1-0", "normal"),
        ]
        text = ""
        for number, white, black, result, ending in games:
            text += f'[Event "x"]\n[Round "{number}"]\n[White "{white}"]\n'
            text += f'[Black "{black}"]\n[Result "{result}"]\n'
            text += f'[Termination "{ending}"]\n\n1. e4 {result}\n\n'
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "games.pgn"
            path.write_text(text)
            results = matches.read_results(path, "New")
        self.assertEqual((results.wins, results.draws, results.losses), (2, 1, 2))
        self.assertEqual(results.pairs, [1.5, 0])
        self.assertEqual(results.problems, {"time forfeit": 1})


    def test_elo_history_skips_summaries_without_a_number(self):
        log = ""
        for elo, games in (("inf +/- nan", 20), ("-3.50 +/- 41.20", 40), ("8.00 +/- 30.00", 60)):
            log += f"Results of New vs Old (5+0.05, 16MB):\nElo: {elo}, nElo: 1.00 +/- 2.00\n"
            log += f"LOS: 50.00 %, DrawRatio: 30.00 %\nGames: {games}, Wins: 1, Losses: 1\n"
            log += "Started game 9 of 60 (New vs Old)\n"
        self.assertEqual(matches.elo_history(log), [(40, -3.5, 41.2), (60, 8.0, 30.0)])

    def test_tally_counts_the_games_for_the_first_engine(self):
        log = (
            "Started game 1 of 10 (New 2 vs Old)\n"
            "Finished game 1 (New 2 vs Old): 1-0 {White mates}\n"
            "Finished game 2 (Old vs New 2): 0-1 {Black mates}\n"
            "Finished game 3 (New 2 vs Old): 0-1 {Black mates}\n"
        )
        self.assertIsNone(matches.tally(log))
        log += "Results of New 2 vs Old (5+0.05, NULL, 16MB, openings.pgn):\n"
        log += "Finished game 4 (Old vs New 2): 1/2-1/2 {Draw by stalemate}\n"
        self.assertEqual(matches.tally(log), ("New 2", 2, 1, 1, 10))

    def test_sprt_history_reads_the_evidence_and_the_limits(self):
        log = "Elo: 8.00 +/- 30.00, nElo: 1.00 +/- 2.00\nLOS: 50.00 %\n"
        log += "Games: 40, Wins: 1, Losses: 1, Draws: 38, Points: 20.0 (50.00 %)\n"
        log += "Ptnml(0-2): [0, 1, 18, 1, 0], WL/DD Ratio: 0.10\n"
        self.assertEqual(matches.sprt_history(log), [])
        log += "LLR: -0.25 (-8.5%) (-2.94, 2.94) [-10.00, 0.00]\n"
        self.assertEqual(matches.sprt_history(log), [(40, -0.25, -2.94, 2.94, -10, 0)])


class Reviewing(unittest.TestCase):
    def moves(self, text, fen=None):
        tag = f'[FEN "{fen}"]\n' if fen else ""
        return review.read_moves(f'[Event "?"]\n{tag}[Result "*"]\n\n{text} *\n')

    def test_reads_moves_from_any_program(self):
        text = "1. e4! {good (or not) 1. d4} e5 $1 2. Nf3 (2. f4 exf4 (2... d5) 3. Nf3) 2... Nc6\n"
        text += "3. Bc4 ; to the end of the line\n Bc5 4. O-O Nf6"
        moves = self.moves(text)
        self.assertEqual(
            [move.uci for move in moves],
            ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5", "e1g1", "g8f6"],
        )
        self.assertEqual(moves[0].comment, "good (or not) 1. d4")

    def test_notation_goes_both_ways(self):
        games = [
            ("1. e4 d5 2. exd5 Nf6 3. Bb5+ c6 4. dxc6 Qb6 5. cxb7+ Qxb5 6. bxa8=Q", None),
            ("1. e4 a6 2. e5 d5 3. exd6 Nf6 4. dxe7 Bd7 5. exd8=N", None),
            ("1. Rad1 Kg7 2. Rd7+ Kg6 3. Rfd1", "6k1/8/8/8/8/8/6K1/R4R2 w - - 0 1"),
            ("1. R1a3 Kf7 2. Kf2", "6k1/8/8/R7/8/8/6K1/R7 w - - 0 1"),
            # The knight on c3 is pinned, so nothing needs to tell them apart.
            ("1... Kf7 2. Ne2", "6k1/8/8/8/1b6/2N5/8/4K1N1 b - - 0 1"),
            ("1. O-O-O Kf7 2. Rd7+", "6k1/8/8/8/8/8/8/R3K3 w Q - 0 1"),
        ]
        for text, fen in games:
            for move in self.moves(text, fen):
                self.assertEqual(review.to_san(move.before, move.white, move.uci), move.san)
                self.assertEqual(review.play_uci(move.before, move.white, move.uci), move.after)

    def test_reads_the_answer_of_the_engine(self):
        lines = [
            "info depth 9 multipv 1 score cp 10 nodes 5 pv a2a3\n",
            "info depth 10 multipv 1 score cp 35 lowerbound nodes 9 pv d2d4\n",
            "info depth 10 multipv 1 score cp 31 nodes 9 pv e2e4 e7e5\n",
            "info depth 10 multipv 2 score mate -3 nodes 9 pv f2f3 e7e5\n",
        ]
        first, second = review.read_choices(lines, True)
        self.assertEqual((first.score, first.mate, first.line), (0.31, None, ["e2e4", "e7e5"]))
        self.assertEqual((second.score, second.mate), (-math.inf, 3))
        self.assertEqual(review.read_choices(lines, False)[0].score, -0.31)
        (mated,) = review.read_choices(["info depth 0 score mate 0\n"], False)
        self.assertEqual((mated.score, mated.mate, mated.line), (math.inf, 0, []))

    def label(self, move, best, second, after, previous=None):
        choices = [review.Choice(best[0], None, [best[1]])]
        if second is not None:
            choices.append(review.Choice(second, None, ["a2a3"]))
        return review.judge(move, previous, choices, after)[0]

    def test_a_move_is_judged_by_the_chance_it_gives_away(self):
        (move,) = self.moves("1. e4")
        self.assertEqual(self.label(move, (0.3, "e2e4"), 0.2, 0.1), "best")
        self.assertEqual(self.label(move, (0.3, "e2e4"), -2, 0.1), "great")
        self.assertEqual(self.label(move, (0.3, "e2e4"), None, 0.3), "forced")
        for after, label in (
            (0.2, "excellent"), (-0.1, "good"), (-0.5, "inaccuracy"),
            (-1.2, "mistake"), (-4, "blunder"), (-math.inf, "blunder"),
        ):  # fmt: skip
            self.assertEqual(self.label(move, (0.3, "d2d4"), 0.2, after), label)
        # The same pawn matters less when the game is already won.
        self.assertEqual(self.label(move, (11, "d2d4"), 11, 10), "excellent")

    def test_black_is_judged_from_its_own_side(self):
        _, move = self.moves("1. e4 e5")
        self.assertEqual(self.label(move, (0, "c7c5"), 0, 4), "blunder")
        self.assertEqual(self.label(move, (0, "c7c5"), 0, -4), "excellent")

    def test_taking_back_is_not_a_great_move(self):
        moves = self.moves("1. e4 d5 2. exd5 Qxd5")
        label = self.label(moves[3], (0.3, "d8d5"), 2, 0.3, moves[2])
        self.assertEqual(label, "best")

    def test_finds_sacrifices(self):
        # A bishop for a pawn, then a move that loses nothing.
        text = "1. Bxh7+ Kh8 2. Bd3"
        fen = "rnbq1rk1/pppp1ppp/4p3/8/8/3B1N2/PPPP1PPP/RNBQK2R w KQ - 0 1"
        moves = self.moves(text, fen)
        self.assertTrue(review.is_sacrifice(moves[0]))
        self.assertFalse(review.is_sacrifice(moves[2]))
        self.assertEqual(self.label(moves[0], (1, "d3h7"), 0.5, 1), "brilliant")
        self.assertEqual(self.label(moves[0], (9, "d3h7"), 8, 9), "best")
        # A defended knight attacked by a rook is not on offer.
        (move,) = self.moves("1. Nd5", "3r2k1/8/8/8/2P5/2N5/8/6K1 w - - 0 1")
        self.assertFalse(review.is_sacrifice(move))

    def test_a_draw_by_repetition_is_not_a_blunder(self):
        game = '[Event "?"]\n[Result "1/2-1/2"]\n\n1. Nf3 {book} Nf6 1/2-1/2\n'
        won = review.Choice(5.0, None, ["a2a3"])
        even = review.Choice(0.0, None, ["g8f6"])
        data = review.review(game, [[even, even], [even, even], [won, won]])
        self.assertEqual([row["label"] for row in data["moves"]], ["book", "best"])
        self.assertEqual(data["moves"][1]["score"], "0,0")
        self.assertEqual(data["accuracy"], {"white": None, "black": 100})

    def test_shows_what_the_players_thought(self):
        game = '[Event "?"]\n[Result "*"]\n\n1. e4 {+0.30/9 0.1s} e5 {+M5/12 0.2s}\n'
        game += "2. Nf3 {[%clk 0:01:00]} Nc6 {book} *\n"
        choice = review.Choice(0.0, None, ["a2a3"])
        data = review.review(game, [[choice, choice]] * 5)
        first, second, third, fourth = (move["own"] for move in data["moves"])
        self.assertEqual((first["score"], first["depth"]), ("+0,3", 9))
        # Black sees its own mate, which is bad for White.
        self.assertEqual((second["score"], second["share"]), ("−M5", 0))
        self.assertEqual((third, fourth), (None, None))
        self.assertEqual(data["distance"], {"white": 2.8, "black": 50})

    def test_other_engines_judge_the_same_moves(self):
        game = '[Event "?"]\n[Result "*"]\n\n1. e4 {book} e5 2. Nf3 Nc6 *\n'
        two = [review.Choice(0.0, None, ["a2a3"]), review.Choice(0.0, None, ["h2h3"])]
        # The third move is the only legal one, as the main engine shows.
        data = review.review(game, [two, two, two[:1], two, two])
        # The other engine gives one choice at a time, and thinks Black errs.
        scores = (0, 0, 5, 5, 5)
        answers = [[review.Choice(score, None, ["a7a6"])] for score in scores]
        args = argparse.Namespace(nodes=9, workers=1, cpus=None)
        with unittest.mock.patch.object(review, "analyse", return_value=(answers, "x")) as run:
            review.add_analysts(data, game, [("New", "/bin/new")], args)
            (view,) = data["also"]
            labels = [move["label"] for move in view["moves"]]
            self.assertEqual(labels, ["book", "blunder", "forced", "excellent"])
            self.assertEqual(view["accuracy"]["white"], None)
            # What is already there is kept, and only what was asked for.
            review.add_analysts(data, game, [("New", "/bin/new")], args)
            self.assertEqual(run.call_count, 1)
            self.assertEqual(data["also"], [view])
            review.add_analysts(data, game, [], args)
            self.assertEqual(data["also"], [])

    def test_a_chance_is_missed_only_after_a_gift(self):
        moves = [argparse.Namespace(white=index % 2 == 0) for index in range(2)]
        for label, gift, before, after, expected in (
            ("mistake", 9, 30, 46, "missed"),  # Black could win, and is still level.
            ("blunder", 19, 28, 54, "missed"),
            ("mistake", 0, 30, 46, "mistake"),  # White had not erred.
            ("mistake", 9, 50, 64, "mistake"),  # There was not much to win.
            ("blunder", 19, 28, 90, "blunder"),  # Now Black is the one who loses.
            ("inaccuracy", 9, 30, 37, "inaccuracy"),
        ):
            rows = [
                {"label": "mistake", "loss": gift, "share": before},
                {"label": label, "loss": after - before, "share": after},
            ]
            review.mark_missed(rows, moves)
            self.assertEqual([row["label"] for row in rows], ["mistake", expected])

    def test_names_cannot_break_the_page(self):
        game = '[Event "?"]\n[Result "*"]\n\n1. e4 *\n'
        choice = review.Choice(0.3, None, ["e2e4"])
        data = review.review(game, [[choice, choice], [choice, choice]])
        page = review.page({"White": "</script><b>"}, data, "")
        self.assertEqual(page.count("</script>"), 1)
        self.assertNotIn("<b>", page.split("<main>")[0])


class ReviewingInTheBackground(unittest.TestCase):
    GAME = '[Event "?"]\n[Result "*"]\n\n1. e4 e5 *\n'

    def analyse(self, game, path, nodes, workers, cpus=None, options=()):
        self.asked.append((path, options))
        lines = (["e2e4"], ["e7e5"], ["g1f3"])
        return [[review.Choice(0.0, None, line)] * 2 for line in lines], "Judge"

    def test_the_players_judge_too_with_their_options(self):
        self.asked = []
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            self.assertEqual(live_review.players(folder), [])
            engines = [
                {"name": "New", "cmd": "/new", "options": [["LoneKing", "true"]]},
                {"name": "Judge 1 by its authors", "cmd": "/judge", "options": []},
            ]
            (folder / "config.json").write_text(json.dumps({"engines": engines}))
            found = [({"White": "New"}, self.GAME)]
            reviewer = live_review.Reviewer("/judge", 9, 1, lambda path: found[0])
            path = folder / "games.pgn"
            with unittest.mock.patch.object(review, "analyse", self.analyse):
                self.assertIsNone(reviewer.take(path))
                reviewer.prepare(path)
                reviewer.thread.join()
                (tags, text), data = reviewer.take(path)
                # The judge plays in this match, and is not asked twice.
                self.assertEqual(self.asked, [("/judge", ()), ("/new", [("LoneKing", "true")])])
                self.assertEqual([view["name"] for view in data["also"]], ["New"])
                self.assertEqual((tags, text), found[0])
                # The same game is not reviewed again.
                reviewer.prepare(path)
                reviewer.thread.join()
                self.assertIsNone(reviewer.take(path))

    def test_a_missing_engine_is_reported(self):
        reviewer = live_review.Reviewer("/no/engine", 9, 1, lambda path: ({}, self.GAME))
        reviewer.prepare(pathlib.Path("/no/match/games.pgn"))
        reviewer.thread.join()
        self.assertIn("/no/engine", reviewer.error)


class ReviewingMatches(unittest.TestCase):
    START = replay.START
    ENDING = "....K..." + "." * 40 + "........" + "....k..r"

    def game(self, start, shares, boards=None, labels=None):
        """A review with White and Black moving in turns; `shares` are White's."""
        moves = []
        for index, share in enumerate(shares[1:]):
            white = index % 2 == 0
            loss = max(0, (shares[index] - share) * (1 if white else -1))
            moves.append(
                {
                    "san": f"m{index}",
                    "white": white,
                    "board": boards[index + 1] if boards else start,
                    "label": labels[index] if labels else "blunder" if loss >= 20 else "best",
                    "loss": loss,
                    "share": share,
                    "score": "",
                    "bestScore": "",
                    "line": ["x"],
                }
            )
        names = {"white": "New", "black": "Old", "result": "*", "number": 1, "page": "p"}
        accuracy = {"white": 90, "black": 90}
        data = {"start": start, "startShare": shares[0], "firstNumber": 1}
        return {**data, "moves": moves, "accuracy": accuracy, **names}

    def test_phases_follow_the_pieces_and_the_start(self):
        self.assertEqual(review_match.phase(self.START, 0, True), "opening")
        self.assertEqual(review_match.phase(self.START, 24, True), "middlegame")
        self.assertEqual(review_match.phase(self.START, 0, False), "middlegame")
        self.assertEqual(review_match.phase(self.ENDING, 0, True), "endgame")

    def test_decided_positions_and_forced_moves_do_not_count(self):
        labels = ["book", "best", "best", "forced", "best"]
        data = self.game(self.START, [50, 50, 50, 5, 5, 5], labels=labels)
        self.assertEqual([index for _, _, index in review_match.judged(data)], [1, 2])

    def test_finds_who_got_lost_for_good_and_when(self):
        boards = [self.START] * 4 + [self.ENDING] * 3
        # White falls, comes back and falls again, now in the ending.
        data = self.game(self.START, [50, 20, 50, 50, 50, 15, 10], boards)
        self.assertEqual(review_match.turning_point(data), ("white", "endgame"))
        data = self.game(self.START, [50, 50, 90, 90])
        self.assertEqual(review_match.turning_point(data), ("black", "opening"))
        self.assertIsNone(review_match.turning_point(self.game(self.START, [50, 20, 50])))
        # A side that was already lost at the start did not lose its way.
        self.assertIsNone(review_match.turning_point(self.game(self.START, [10, 10, 5])))

    def test_summary_counts_each_player_whatever_the_color(self):
        first = self.game(self.START, [50, 20, 20])
        second = dict(self.game(self.START, [50, 50, 80]), white="Old", black="New", number=2)
        data = review_match.summarize([first, second])
        new, old = data["rows"]
        self.assertEqual((new["player"], new["phase"], new["moves"]), ("New", "opening", 2))
        self.assertEqual((new["loss"], new["errors"], new["lost"]), (30, 100, 2))
        self.assertEqual((old["loss"], old["lost"], old["interval"]), (0, 0, [0, 0]))
        self.assertEqual([move["game"] for move in data["worst"]["New"]], [1, 2])
        self.assertEqual(data["worst"]["Old"], [])

    def test_only_the_same_review_is_used_again(self):
        game = '[Event "?"]\n[White "A; B"]\n[Result "*"]\n\n1. e4 *\n'
        choice = review.Choice(0.3, None, ["e2e4"])
        data = review.review(game, [[choice, choice], [choice, choice]])
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "game.html"
            self.assertIsNone(review.saved(path, "x", game))
            path.write_text(review.page({"White": "A; B"}, data, "x"), encoding="utf-8")
            self.assertEqual(review.saved(path, "x", game)["white"], "A; B")
            self.assertIsNone(review.saved(path, "y", game))
            self.assertIsNone(review.saved(path, "x", game.replace("e4", "d4")))


class Collecting(unittest.TestCase):
    def batch(self, first, seconds, **changes):
        batch = {
            "first": first, "games": 500, "goal": 2000, "seconds": seconds,
            "samples": 36000, "white": 200, "draws": 100, "black": 200,
            "plies": 50000, "depth": 5.5, "pieces": [0] * 32 + [36000],
            "scores": [0] * 10 + [36000] + [0] * 10,
        }  # fmt: skip
        return json.dumps(batch | changes)

    def test_batches_are_added_up(self):
        lines = [self.batch(0, 100), self.batch(500, 200, white=300, draws=0)]
        found = collection.read("\n".join(lines))
        self.assertEqual((found.games, found.samples), (1000, 72000))
        self.assertEqual((found.white, found.draws, found.black), (500, 100, 400))
        self.assertEqual((found.pieces[32], found.scores[10]), (72000, 72000))
        self.assertEqual(found.speeds, [(500, 1_296_000), (1000, 648_000)])
        self.assertEqual(found.plies, 100)
        self.assertFalse(found.finished)

    def test_time_left_follows_the_pace(self):
        found = collection.read("\n".join([self.batch(0, 100), self.batch(500, 200)]))
        self.assertAlmostEqual(found.seconds_left(), 300)
        self.assertAlmostEqual(found.seconds_left(since_last_batch=60), 240)
        self.assertAlmostEqual(found.seconds_left(since_last_batch=9999), 150)

    def test_half_a_line_and_repeated_batches_do_not_count(self):
        lines = [self.batch(0, 100), self.batch(0, 100), self.batch(500, 100)[:40]]
        self.assertEqual(collection.read("\n".join(lines)).games, 500)
        self.assertIsNone(collection.read(""))


class Ladder(unittest.TestCase):
    LEVEL = {"fail_below": 38, "attention_below": 42.5, "up_above": 56, "max_wasted": 3}

    def game(self, scores, result="1/2-1/2", white="New", ending="normal", number=1):
        """A game with these scores, given by White and Black in turns."""
        text = f'[Event "x"]\n[Round "{number}"]\n[White "{white}"]\n'
        text += f'[Black "{"Old" if white == "New" else "New"}"]\n'
        text += f'[Result "{result}"]\n[Termination "{ending}"]\n\n1. '
        moves = ["Nf3", "Nf6", "Ng1", "Ng8"] * 5
        played = [f"{m} {{{s}/9 0.1s}}" for m, s in zip(moves, scores)]
        return text + " ".join(played) + f" {result}\n\n"

    def read(self, *games):
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "games.pgn"
            path.write_text("".join(games))
            return run_ladder.read_level(path, "New")

    def test_bands_include_the_values_written_in_them(self):
        def band(points, wasted=0, defects=()):
            result = {"points": points, "wasted": ["x"] * wasted, "defects": defects}
            return run_ladder.band(self.LEVEL, result)

        points = (37.5, 38, 42, 42.5, 56, 56.5)
        bands = ["fail", "attention", "attention", "holds", "holds", "up"]
        self.assertEqual([band(p) for p in points], bands)
        self.assertEqual(band(50, wasted=3), "holds")
        self.assertEqual(band(60, wasted=4), "attention")
        self.assertEqual(band(60, defects={"time forfeit": 1}), "fail")

    def test_the_worst_level_decides(self):
        self.assertEqual(run_ladder.verdict(["up", "fail", "attention"]), "fail")
        self.assertEqual(run_ladder.verdict(["up", "attention"]), "attention")
        self.assertEqual(run_ladder.verdict(["up", "holds"]), "approved")

    def test_an_advantage_is_wasted_only_if_both_engines_saw_it(self):
        both, alone = ["+3.10", "-3.00", "0.00"], ["+5.00", "-2.90", "+5.00"]
        self.assertEqual(self.read(self.game(both))["wasted"], ["1, white"])
        self.assertEqual(self.read(self.game(both, "0-1"))["wasted"], ["1, white"])
        self.assertEqual(self.read(self.game(both, "1-0"))["wasted"], [])
        self.assertEqual(self.read(self.game(alone))["wasted"], [])
        self.assertEqual(self.read(self.game(["+M5", "-M4"]))["wasted"], ["1, white"])
        # With Black, the same scores are the advantage of the opponent.
        self.assertEqual(self.read(self.game(both, white="Old"))["wasted"], [])
        behind = self.game(["-3.10", "+3.00"], white="Old")
        self.assertEqual(self.read(behind)["wasted"], ["1, black"])

    def test_a_defect_belongs_to_who_lost_the_game(self):
        result = self.read(
            self.game([], "0-1", ending="time forfeit"),
            self.game([], "0-1", "Old", ending="illegal move"),
        )
        self.assertEqual(result["defects"], {"time forfeit": 1})
        self.assertEqual(result["opponent_problems"], {"illegal move": 1})
        self.assertEqual((result["points"], result["pairs"]), (1, [1]))

    def test_an_equal_version_seldom_fails_after_the_calibration(self):
        generator = random.Random(1)

        def play(weights):
            pairs = generator.choices(stats.PAIR_POINTS, weights, k=50)
            return {"pairs": pairs, "points": sum(pairs), "wasted": [], "defects": {}}

        for score in (0.9, 0.5):
            weights = stats.likeliest([0.15, 0.2, 0.3, 0.2, 0.15], score)
            bands = [
                run_ladder.band(run_ladder.suggest(play(weights)), play(weights))
                for _ in range(3000)
            ]
            failed, warned = (bands.count(x) / 3000 for x in ("fail", "attention"))
            self.assertTrue(0.003 <= failed <= 0.02, (score, failed))
            self.assertTrue(0.05 <= warned <= 0.12, (score, warned))

    def test_nothing_set_aside_is_overwritten(self):
        with tempfile.TemporaryDirectory() as folder:
            level = pathlib.Path(folder) / "level"
            for number in (1, 2):
                level.mkdir()
                moved = run_ladder.set_aside(level, "disturbed")
                self.assertEqual(moved.name, f"level-disturbed-{number}")

    def test_the_folder_has_enough_openings_and_none_of_the_other_tests(self):
        folder = matches.ROOT / "experiments/escada-stockfish"
        config = run_ladder.tomllib.loads((folder / "escada.toml").read_text())

        def finals(path):
            # Different orders of the same moves are the same opening.
            for _, text in run_ladder.pgn.read_games(path):
                board, white = replay.START, True
                for move in text.split("\n\n", 1)[1].split():
                    if move != "*" and not move.endswith("."):
                        board, _ = replay.play(board, white, move)
                        white = not white
                yield board

        ours = list(finals(folder / config["match"]["openings"]))
        self.assertEqual(len(ours), config["match"]["pairs"])
        self.assertEqual(len(set(ours)), len(ours))
        self.assertFalse(set(ours) & set(finals(matches.OPENINGS)))


class FollowingLadders(unittest.TestCase):
    CONFIG = {
        "match": {"pairs": 10},
        "stockfish": {"name": "Other"},
        "level": [
            {"elo": 2400, "reference": 15, "fail_below": 12},
            {"elo": 2600, "reference": 9, "fail_below": 6},
        ],
    }

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name)

    def level(self, name, *results, config=CONFIG):
        """Writes the games of a level: who had White and the result."""
        folder = self.root / name
        folder.mkdir(exist_ok=True)
        command = ["fastchess", "-engine", "name=New 2", "-engine", "name=Other (2400)"]
        setup = {"config": config, "command": command}
        (folder / "setup.json").write_text(json.dumps(setup))
        games = [
            f'[Event "x"]\n[White "{white}"]\n[Result "{result}"]\n\n1. e4 {result}\n\n'
            for white, result in results
        ]
        (folder / "games.pgn").write_text("".join(games))
        return folder

    def test_every_level_is_counted_from_the_folder_of_one(self):
        self.level("ladder-2-2400", ("New 2", "1-0"), ("Other (2400)", "0-1"))
        results = [("New 2", "0-1"), ("Other (2600)", "1/2-1/2"), ("New 2", "*")]
        found = ladder.Reader().read(self.level("ladder-2-2600", *results))
        self.assertEqual((found.name, found.opponent), ("New 2", "Other"))
        self.assertEqual((found.planned, found.games), (20, 4))
        first, second = found.levels
        self.assertEqual((first.wins, first.draws, first.losses), (2, 0, 0))
        self.assertEqual((second.wins, second.draws, second.losses), (0, 1, 1))
        self.assertEqual((first.share, second.share), (100, 25))
        self.assertEqual((first.reference, first.fail_below), (75, 60))

    def test_a_level_to_be_played_has_no_score(self):
        found = ladder.Reader().read(self.level("ladder-2-2400"))
        self.assertEqual([level.started for level in found.levels], [True, False])
        self.assertEqual([level.share for level in found.levels], [None, None])

    def test_new_games_are_counted(self):
        reader = ladder.Reader()
        folder = self.level("ladder-2-2400", ("New 2", "1-0"))
        self.assertEqual(reader.read(folder).games, 1)
        self.level("ladder-2-2400", ("New 2", "1-0"), ("New 2", "0-1"))
        self.assertEqual(reader.read(folder).games, 2)

    def test_a_calibration_has_no_bands(self):
        config = self.CONFIG | {"level": [{"elo": 2400}]}
        found = ladder.Reader().read(self.level("ladder-1-2400", config=config))
        self.assertIsNone(found.levels[0].reference)
        self.assertIsNone(found.levels[0].fail_below)

    def test_other_matches_and_games_set_aside_are_not_a_ladder(self):
        reader = ladder.Reader()
        self.assertIsNone(reader.read(self.level("ladder-2-2400-interrupted-1")))
        self.assertIsNone(reader.read(self.level("ladder-2-2400", config={})))
        self.assertIsNone(reader.read(self.root))


class Validating(unittest.TestCase):
    def setUp(self):
        self.state = validate.new_state("9.9.9", "experiments/first")
        self.state["source"] = ["old"]

    def fill(self, last, ok=True, **evidence):
        """Every layer before `last` passes; `last` has the given result."""
        for layer in validate.LAYERS[: validate.LAYERS.index(last)]:
            validate.record(self.state, layer, True, {})
        validate.record(self.state, last, ok, evidence)

    def test_a_version_needs_every_layer(self):
        self.fill("outside")
        self.assertEqual(self.state["status"], "in progress")
        validate.record(self.state, "release", True, {})
        self.assertEqual(self.state["status"], "approved")

    def test_the_second_failure_against_stockfish_turns_the_technique_off(self):
        self.fill("outside", False)
        self.assertEqual(self.state["status"], "needs correction")
        validate.correct(self.state, "experiments/second", "why", ["new"])
        self.assertEqual((self.state["status"], self.state["attempt"]), ("in progress", 2))
        self.assertEqual((self.state["layers"], self.state["ladder_round"]), ({}, 2))
        self.assertEqual(len(self.state["history"][0]["layers"]), 6)
        self.fill("outside", False)
        self.assertEqual(self.state["status"], "shelved")
        with self.assertRaises(validate.Refused):
            validate.correct(self.state, "experiments/third", "why", ["newer"])

    def test_a_correction_must_change_the_engine_and_be_registered(self):
        self.fill("outside", False)
        for experiment, code in (("experiments/second", ["old"]), ("experiments/first", ["new"])):
            with self.assertRaises(validate.Refused):
                validate.correct(self.state, experiment, "why", code)
        self.assertEqual(self.state["attempt"], 1)

    def test_a_defect_can_be_fixed_without_using_the_second_attempt(self):
        self.fill("robustness", False, defects={"time forfeit": 1})
        self.assertEqual(self.state["status"], "needs correction")
        validate.correct(self.state, "experiments/first", "why", ["new"])
        self.assertEqual((self.state["attempt"], self.state["ladder_round"]), (1, 1))
        # Found after the match against Stockfish, it needs another round of it.
        self.fill("release", False, defects={"illegal move": 1})
        validate.correct(self.state, "experiments/second", "why", ["newer"])
        self.assertEqual((self.state["attempt"], self.state["ladder_round"]), (1, 2))

    def test_no_gain_turns_the_technique_off_but_a_defect_does_not(self):
        self.fill("strength", False, defects={})
        self.assertEqual(self.state["status"], "shelved")
        self.fill("strength", False, defects={"illegal move": 1})
        self.assertEqual(self.state["status"], "needs correction")

    def test_an_exception_stays_on_record(self):
        with self.assertRaises(validate.Refused):
            validate.allow(self.state, "why")
        self.fill("outside", False)
        validate.allow(self.state, "why")
        self.assertEqual(self.state["status"], "in progress")
        self.assertEqual(self.state["layers"]["outside"]["exception"], "why")

    def play(self, results, code=("old",)):
        """Runs the layers with these results instead of the real ones."""
        played = []

        def layer(name):
            def act(state, args):
                played.append(name)
                return results.get(name, True), {}

            return act

        fakes = {name: layer(name) for name in validate.LAYERS}
        fakes.update(source=lambda revision: list(code), print=lambda *a, **k: None)
        fakes["config_of"] = lambda state: {"new": {"revision": "x"}}
        with unittest.mock.patch.multiple(validate, create=True, **fakes):
            validate.run(self.state, None, lambda state: None)
        return played

    def test_layers_run_in_order_and_stop_at_the_first_failure(self):
        played = self.play({"robustness": False})
        self.assertEqual(played, ["registration", "correctness", "robustness"])
        with self.assertRaises(validate.Refused):
            self.play({})  # Playing again without a correction.

    def test_automatic_checks_can_be_repeated(self):
        self.play({"correctness": False})
        self.assertEqual(self.play({})[0], "correctness")
        self.assertEqual(self.state["status"], "approved")

    def test_changing_the_engine_goes_back_to_the_first_layer(self):
        self.fill("cheap_test")
        self.assertEqual(self.play({}), ["strength", "outside", "release"])
        self.setUp()
        self.fill("cheap_test")
        self.assertEqual(self.play({}, ["new"]), list(validate.LAYERS))
        self.assertEqual(self.state["history"][0]["reason"], "the engine changed")
        with self.assertRaises(validate.Refused):
            self.play({}, ["newer"])  # Already approved.

    CONFIG = {
        "test": {"seed": 1},
        "sprt": {"elo0": 0, "elo1": 10, "alpha": 0.05, "beta": 0.05, "max_games": 100},
        "second": {
            "seed": 2, "elo0": -10, "elo1": 0, "alpha": 0.05, "beta": 0.05, "max_games": 100
        },
    }  # fmt: skip

    def result(self, accepted, games=50, config=None, endings=None):
        return {
            "accepted": accepted, "games": games, "elo": 0, "elo_95_low": 0,
            "elo_95_high": 0, "endings": endings or {"normal": games},
            "engines": [{"bench": 1}, {"bench": 2}], "config": config or self.CONFIG,
        }  # fmt: skip

    def test_the_second_test_must_ask_only_if_the_technique_does_harm(self):
        validate.check_second(self.CONFIG)
        for part, change in (
            ("second", {"seed": 1}),
            ("second", {"elo0": 0, "elo1": 10}),
            ("second", {"alpha": 0.1}),
            ("sprt", {"elo0": -10, "elo1": 0}),
        ):
            config = {**self.CONFIG, part: {**self.CONFIG[part], **change}}
            with self.assertRaises(validate.Refused):
                validate.check_second(config)

    def test_the_second_test_needs_a_first_one_that_ended_without_a_gain(self):
        refusal = validate.run_experiment.why_not_second
        self.assertIsNone(refusal(self.CONFIG, self.result("elo0")))
        self.assertIsNone(refusal(self.CONFIG, self.result(None, games=100)))
        without = {key: self.CONFIG[key] for key in ("test", "sprt")}
        for config, first in (
            (self.CONFIG, None),
            (self.CONFIG, self.result("elo1")),
            (self.CONFIG, self.result(None)),  # Interrupted.
            (self.CONFIG, self.result("elo0", endings={"illegal move": 1})),
            (without, self.result("elo0", config=without)),
            (self.CONFIG, self.result("elo0", config=without)),  # Added later.
        ):
            self.assertIsNotNone(refusal(config, first))

    def strength(self, first, second=None, config=None):
        """The strength layer with these results already on disk."""
        with tempfile.TemporaryDirectory() as temporary:
            folder = pathlib.Path(temporary) / self.state["experiment"]
            for result, place in (
                (first, folder),
                (second, folder / validate.run_experiment.SECOND),
            ):
                if result:
                    place.mkdir(parents=True)
                    (place / "result.json").write_text(json.dumps(result))
            fakes = {
                "ROOT": pathlib.Path(temporary),
                "config_of": lambda state: config or self.CONFIG,
                "print": lambda *a, **k: None,
            }
            with unittest.mock.patch.multiple(validate, create=True, **fakes):
                return validate.strength(self.state, None)

    def test_no_gain_goes_on_to_the_second_test_only_if_registered(self):
        ok, evidence = self.strength(self.result("elo1"), self.result("elo0"))
        self.assertTrue(ok)
        self.assertNotIn("first_test", evidence)
        ok, evidence = self.strength(self.result("elo0", 60), self.result("elo1", 70))
        self.assertTrue(ok)
        self.assertEqual((evidence["games"], evidence["first_test"]["games"]), (70, 60))
        self.assertEqual(evidence["kind"], "no regression")
        for second in (self.result("elo0"), self.result(None, games=100)):
            self.assertFalse(self.strength(self.result("elo0"), second)[0])
        without = {key: self.CONFIG[key] for key in ("test", "sprt")}
        first = self.result("elo0", config=without)
        self.assertFalse(self.strength(first, self.result("elo1"), without)[0])

    def test_defects_and_interruptions_do_not_lead_to_the_second_test(self):
        broken = self.result("elo0", endings={"illegal move": 1})
        ok, evidence = self.strength(broken, self.result("elo1"))
        self.assertFalse(ok)
        self.assertTrue(evidence["defects"])
        with self.assertRaises(validate.Refused):
            self.strength(self.result(None), self.result("elo1"))

    def test_every_layer_exists(self):
        for layer in validate.LAYERS:
            self.assertTrue(callable(getattr(validate, layer)))


class Loading(unittest.TestCase):
    def test_few_high_samples_are_allowed(self):
        self.assertFalse(load.disturbed([90] + [5] * 19, 50, 0.05))
        self.assertTrue(load.disturbed([90, 90] + [5] * 18, 50, 0.05))

    @unittest.skipUnless(load.PROC.joinpath("stat").exists(), "Linux only")
    def test_descendants_count_even_after_they_end(self):
        spin = "import time\nend = time.time() + {}\nwhile time.time() < end: pass"
        parent = (
            "import subprocess, sys, time\n"
            f"subprocess.run([sys.executable, '-c', {spin.format(0.4)!r}])\n"
            "print('done', flush=True)\ntime.sleep(30)"
        )
        process = matches.subprocess.Popen(
            [sys.executable, "-c", parent], stdout=matches.subprocess.PIPE
        )
        try:
            process.stdout.readline()
            self.assertGreater(load.used_by(process.pid), 0.3)
            self.assertGreaterEqual(load.used_by(os.getpid()), load.used_by(process.pid))
        finally:
            process.kill()
            process.communicate()


class Options(unittest.TestCase):
    def test_booleans_are_written_as_uci_expects(self):
        self.assertEqual(
            matches.option_settings({"Hash": 16, "History": True, "Killers": False}),
            ["option.Hash=16", "option.History=true", "option.Killers=false"],
        )


class RootOrders(unittest.TestCase):
    FIRST = [30, 10, -40, -200, 0, 25]
    SECOND = [20, 35, -45, -180, -160, 25]

    def order(self, priorities):
        return sorted(range(len(priorities)), key=lambda index: -priorities[index])

    def test_interference_equals_the_complex_formula(self):
        phases = [0, 0.3, 1, 2, math.pi, 5]
        real = root_orders.interference(self.FIRST, self.SECOND, 100, phases)
        first = root_orders.softmax(self.FIRST, 100)
        second = root_orders.softmax(self.SECOND, 100)
        self.assertAlmostEqual(sum(first), 1)
        for value, p, q, phase in zip(real, first, second, phases):
            wave = math.sqrt(p) + math.sqrt(q) * cmath.exp(1j * phase)
            self.assertAlmostEqual(value, abs(wave) ** 2, places=12)

    def test_equal_scores_that_oppose_cancel_out(self):
        weights = root_orders.interference([0, 0], [0, 0], 100, [0, math.pi])
        self.assertAlmostEqual(weights[0], 2)
        self.assertAlmostEqual(weights[1], 0)

    def test_divergence_moves_a_move_in_opposite_directions(self):
        # Moves 0 and 1 have the same last score, but only move 1 changed.
        first, second = [0, -100, -300], [0, 0, -300]
        settings = {"temperature": 1000, "delta": 150, "relative": False}
        self.assertEqual(self.order(root_orders.qis(first, second, **settings))[0], 0)
        reversed_order = self.order(root_orders.qis_reversed(first, second, **settings))
        self.assertEqual(reversed_order[0], 1)
        self.assertEqual(root_orders.divergences([10, 0], [40, 90], False), [30, 90])
        self.assertEqual(root_orders.divergences([10, 0], [40, 90], True), [50, 10])

    def test_one_softmax_or_the_floor_eps_never_change_the_order(self):
        by_score = self.order(self.SECOND)
        self.assertEqual(self.order(root_orders.softmax(self.SECOND, 100)), by_score)
        weights = root_orders.qis(self.FIRST, self.SECOND, 100, 150, False)
        mixed = [0.95 * weight / sum(weights) + 0.05 / 6 for weight in weights]
        self.assertEqual(self.order(mixed), self.order(weights))

    def test_rank_keeps_the_first_move_and_breaks_ties_by_the_current_order(self):
        position = {
            "moves": ["a", "b", "c", "d"],
            "scores": [[0, 0], [5, 5], [5, 5], [90, 90]],
            "best": "c",
        }
        self.assertEqual(root_orders.rank(position, "last score", {"first": 2}), 4)
        self.assertEqual(root_orders.rank(position, "current", {"first": 2}), 3)
        position["best"] = "a"
        self.assertEqual(root_orders.rank(position, "last score", {"first": 2}), 1)


class Replaying(unittest.TestCase):
    def follow(self, moves):
        return replay.steps(f'[Event "x"]\n\n{moves} 1-0\n')

    def test_special_moves(self):
        steps = self.follow(
            "1. e4 {book} a6 {book} 2. e5 {book} d5 {book} 3. exd6 {+0.10/5 0.1s} "
            "Bg4 {+0.20/5 0.1s} 4. dxc7 {0.00/5 0.1s} Nc6 {0.00/5 0.1s} "
            "5. cxd8=N {+M3/5 0.2s} O-O-O {-M4/5 0.1s}"
        )
        self.assertNotIn("p", steps[4].board[24:40])  # Taken en passant.
        self.assertEqual(steps[8].board[59], "N")
        self.assertEqual(steps[9].board[56:], "..kr.bnr")
        self.assertEqual(steps[9].squares, (60, 58))
        # Scores are told by the side that moved and kept from White's side.
        scores = [step.score for step in steps[3:6]]
        self.assertEqual(scores, [None, 0.1, -0.2])
        self.assertEqual(steps[9].score, float("inf"))

    def test_games_may_start_from_any_position(self):
        game = '[Event "x"]\n[FEN "4k3/8/8/8/8/8/6p1/R3K3 b Q - 0 1"]\n\n'
        steps = replay.steps(game + "1... g1=Q+ {-5.00/9 0.1s} 2. Kd2 {-5.00/9 0.1s} 0-1\n")
        self.assertEqual(steps[0].board[:8], "R...K.q.")
        self.assertEqual(steps[0].score, 5.0)
        self.assertEqual(steps[1].squares, (4, 11))

    def test_pinned_pieces_are_not_mistaken(self):
        # The knight on c3 is pinned by the bishop, so only the other can move.
        steps = self.follow(
            "1. d4 {book} e6 {book} 2. Nc3 {book} Bb4 {book} 3. Ne2 {book}"
        )
        self.assertEqual(steps[-1].squares, (6, 12))
        with self.assertRaises(ValueError):
            self.follow("1. Nd5 {book}")


if __name__ == "__main__":
    unittest.main()
