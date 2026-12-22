#!/usr/bin/env python3
"""Pick the chess puzzles that Revive brings, from the free (CC0) list of Lichess.

The list has 300 MB; its first 25 MB are enough, since it is not in any order of difficulty:

    curl -s -r 0-26214399 https://database.lichess.org/lichess_db_puzzle.csv.zst \
      | zstd -dc 2>/dev/null | tools/pick-puzzles.py > crates/revive-chess/puzzles.txt

A line of the result: Lichess rating, position (FEN without the two counters), moves. The first
move is the other side's. Each level has EACH puzzles, from easy to hard.
"""
import csv, sys

EACH = 750
LEVELS = [(600, 1100), (1100, 1500), (1500, 1900), (1900, 2400)]
STEP = 20  # rating points; each step gives the same number of puzzles, if it has them

rows = csv.reader(sys.stdin)
next(rows)
steps, seen = {}, set()
for row in rows:
    if len(row) < 8:
        continue  # cut off at the end of the part
    _, fen, moves, rating, deviation, popularity, plays, _ = row[:8]
    rating, liked, plays = int(rating), int(popularity), int(plays)
    # Only ratings that are sure, puzzles people like, and solutions that fit under the board.
    if int(deviation) <= 80 and liked >= 90 and plays >= 1000 and len(moves.split()) <= 10:
        steps.setdefault(rating // STEP, []).append((-liked, -plays, rating, fen.rsplit(" ", 2)[0], moves))

for low, high in LEVELS:
    ranges = [sorted(steps.get(s, []), reverse=True) for s in range(low // STEP, high // STEP)]
    picked = []
    while len(picked) < EACH:
        if not any(ranges):
            sys.exit(f"not enough puzzles from {low} to {high}")
        for r in ranges:
            if r and len(picked) < EACH:
                _, _, rating, fen, moves = r.pop()
                if fen not in seen:
                    seen.add(fen)
                    picked.append((rating, fen, moves))
    for rating, fen, moves in sorted(picked):
        print(rating, fen, moves)
