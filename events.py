#!/usr/bin/env python3
"""The pointer story of a session: ./events.py [log] [--moves]

Clicks and drags with where and when, how long the app took to draw a frame after each, scrolls, the pointer
leaving or the window losing focus; --moves adds every move.
"""
import math
import os
import sys

DRAG = 4.0  # logical pixels between press and release that make it a drag


def read(path):
    for line in open(path):
        words = line.split()
        if words and words[0].replace(".", "", 1).isdigit():
            yield float(words[0]) / 1000, words[1:]


def main():
    args = [a for a in sys.argv[1:] if a != "--moves"]
    moves = "--moves" in sys.argv
    path = args[0] if args else os.path.expanduser("~/Library/Logs/diskcleaner/input.log")
    events = list(read(path))
    pos, press, travelled, drawn = (0.0, 0.0), None, 0.0, 0
    for i, (t, e) in enumerate(events):
        kind = e[0]
        if kind == "move":
            new = (float(e[1]), float(e[2]))
            if press:
                travelled += math.dist(pos, new)
            pos = new
            if moves:
                print(f"{t:9.3f}s  move   ({pos[0]:.0f}, {pos[1]:.0f}){'  held' if press else ''}")
        elif e[:2] == ["obs", "drawn"]:
            drawn = int(e[2])
        elif kind == "down":
            press, travelled = (t, pos, drawn), 0.0
        elif kind == "up" and press:
            start, at, before = press
            press = None
            frame = "no new frame"
            for later, o in events[i:]:
                if later - start > 2 or (o[0] == "down" and later > t):
                    break
                if o[:2] == ["obs", "drawn"] and int(o[2]) > before:
                    frame = f"frame drawn {1000 * (later - start):.0f} ms after press"
                    break
            what = f"drag   ({at[0]:.0f}, {at[1]:.0f}) -> ({pos[0]:.0f}, {pos[1]:.0f})" if travelled > DRAG else f"click  ({at[0]:.0f}, {at[1]:.0f})"
            print(f"{start:9.3f}s  {what}  held {1000 * (t - start):.0f} ms  {frame}")
        elif kind in ("wheel", "wheelat", "leave", "blur", "focus"):
            print(f"{t:9.3f}s  {' '.join(e)}")


if __name__ == "__main__":
    main()
