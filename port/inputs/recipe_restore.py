#!/usr/bin/env python3
"""Prints the inputs of recipe_restore.jsonl."""
import json

from logins import KEYS, OTHER_FILES, RECIPES, entries, is_registry, live_files, moved, on_test_keys, uses_registry, values
from recipes import FOLDERS, LAUNCHER, call, dumps, path, recipe

CACHE = "LoginCache/Example/Player/"


def saved_files(key, who):
    """The files of a saved login, from what TcNo's own rules say about the live ones."""
    live = live_files(key, who)
    found = {}
    for raw, saved in RECIPES[key]["LoginFiles"].items():
        saved = saved.replace("\\", "/")
        if is_registry(raw):
            continue
        if "::" in raw:
            found[saved] = dumps(f"{who}@example.com")
            continue
        place = path(raw).rstrip("/")
        if "*" in place or "?" in place:
            folder = place.rpartition("/")[0] + "/"
            start = place.rpartition("/")[2].split("*")[0].split("?")[0]
            for name, text in live.items():
                if name.startswith(folder + start):
                    found[f"{saved.rstrip('/')}/{name.removeprefix(folder)}"] = text
            continue
        for name, text in live.items():
            if name == place:
                found[saved] = text
            elif name.startswith(place + "/"):
                found[f"{saved.rstrip('/')}/{name.removeprefix(place + '/')}"] = text
    return found


def dump(key, who):
    found = {}
    for live, value in zip([live for live in RECIPES[key]["LoginFiles"] if is_registry(live)], values(key, who)):
        name, data = value.split("=", 1)
        kind, text = data.split(":", 1)
        entry = {"v": "(hex) " + " ".join(text[at:at + 2] for at in range(0, len(text), 2)) if kind == "3" else text, "t": int(kind)}
        found[moved(live)] = {"values": {name.rsplit(":", 1)[1]: entry}} if "*" in live else entry
    return {"reg.json": dumps(found)}


def in_cache(files):
    return [CACHE + entry for entry in entries(files)]


for key in KEYS:
    saved, other = saved_files(key, "b"), live_files(key, "a")
    if uses_registry(key):
        one = dumps(on_test_keys(json.loads(recipe(key))))
        for files, now in [(saved | dump(key, "b"), values(key, "a")), (saved | dump(key, "b"), []), (saved, [])]:
            call("PortLoginRegistry", "Example", one, in_cache(files) + entries(other), FOLDERS, LAUNCHER, now)
        continue
    one = recipe(key)
    login = lambda files: call("PortLogin", "Example", one, files, FOLDERS, LAUNCHER)
    login(in_cache(saved) + entries(OTHER_FILES))
    login(in_cache(saved) + entries(other | OTHER_FILES))
    login([CACHE] + entries(other))
    if len(saved) > 1 and not RECIPES[key].get("AllFilesRequired"):
        login(in_cache(dict(list(saved.items())[1:])) + entries(other))

FILES = {"a": "A", "s/b": "B", "s/t/c": "C", "e/": None, "j": '"new"', "o": '{"x":1}'}
CACHED = [CACHE + (name if text is None else f"{name}={text}") for name, text in FILES.items()]
LIVE = ["l/a=old", "l/x=old", 'l/j={"n": {"list":["p"], "text":"r"},\n "z":1}', "l/none/", "file=1"]
for logins in [
    {"{root}/l/a": "a"}, {"{root}/l/new/a": "a"}, {"{root}/l/a": "s"}, {"{root}/l": "s"}, {"{root}/l/": "s/"}, {"{root}/l/*": "s/"}, {"{root}/l/*": "s"}, {"{root}/l/b*": "s/"}, {"{root}/l/x?": "a"}, {"{root}/new/*": "s/"}, {"{root}/new/*": "none/"},
    {"{root}/l/a": "none"}, {"{root}/l/e": "e"}, {"{root}/l/e*": "e/"}, {"%Platform_Folder%/a": "a"}, {"{root}/l/none": "a"}, {"{root}/file/a": "a"}, {},
    {"JSON_SELECT::{root}/l/j::n.text": "j"}, {"JSON_SELECT_FIRST,::{root}/l/j::n.text": "j"}, {"JSON_SELECT_LAST::{root}/l/j::n.list": "j"}, {"JSON_SELECT::{root}/l/j::n.other": "j"}, {"JSON_SELECT::{root}/l/j::m.other": "j"}, {"JSON_SELECT::{root}/l/j::n": "o"},
    {"JSON_SELECT::{root}/l/new/j::n.text": "j"}, {"JSON_SELECT::{root}/l/j::n.text": "none"}, {"JSON_SELECT::{root}/l/none::n": "j"},
]:
    for all_required in [False, True]:
        if all_required and logins == {"{root}/new/*": "none/"}:
            continue  # Only TcNo makes the folder before it finds out that the login is incomplete.
        call("PortLogin", "Example", recipe("", LoginFiles=logins, AllFilesRequired=all_required), CACHED + LIVE, FOLDERS, LAUNCHER)
for required in ["{root}/l/a", "{root}/l/x"]:
    call("PortLogin", "Example", recipe("", LoginFiles={"{root}/l/a": "a"}, RequiredLoginFiles=[required]), CACHED + LIVE, FOLDERS, LAUNCHER)

for text in ['{}', '{"REG:HKCU\\\\a:b":{"v":"x","t":1}}', '{"a":"old"}', "", "x", "[]", '{"a":5}']:
    call("PortReadRegistryDump", [f"reg.json={text}"])
call("PortReadRegistryDump", [])
