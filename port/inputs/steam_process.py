#!/usr/bin/env -S python3 -I
"""Prints steam_process.jsonl."""
import itertools
import json


def out(found, fails=False, watch=15_000, poll=500):
    print(json.dumps({"fn": "PortRelaunchIfSteamVanishes", "args": [found, fails, watch, poll]}, separators=(",", ":")))


# TcNo's tests
T, F = True, False
for found in ([T, T, T], [F, F], [T, T, F, F], [T, F, T, T], [T] * 10 + [F, F]):
    out(found, watch=10_000, poll=1000)
out([F] * 4, True, 10_000, 1000)
# Everything that the first seven looks can find, and a start that fails
for found in itertools.product((T, F), repeat=7):
    out(list(found))
    out(list(found), True)
# The end of the watch: 30 looks count, and what comes later does not
for runs in range(24, 33):
    out([T] * runs + [F, F])
    out([T] * runs + [F, T, F, F])
