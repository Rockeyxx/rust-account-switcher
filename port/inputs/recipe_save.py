#!/usr/bin/env python3
"""Prints the inputs of recipe_save.jsonl."""
from logins import KEYS, OTHER_FILES, RECIPES, entries, live_files, moved, on_test_keys, uses_registry, values
from recipes import FOLDERS, LAUNCHER, call, dumps, path, recipe

DISCORD = [key for key in KEYS if key.startswith("Discord")]


def save(name, files, one, place="Example"):
    call("PortSaveCurrentAfterKill", place, one, files, FOLDERS, LAUNCHER)


def shown(key):
    # The key is the name of a folder in TcNo. Only the Rockstar Games Launcher needs its own one.
    return "Rockstar" if key == "Rockstar" else "Example"


for key in KEYS:
    # The database of Discord is not text, so its ID comes from another file here.
    changes = {"UniqueIdMethod": "", "UniqueIdFile": "{root}/id"} if key in DISCORD else {}
    more = ["id=1"] if key in DISCORD else []
    files = live_files(key, "a")
    if uses_registry(key):
        one = dumps(on_test_keys({name: part for name, part in __import__("json").loads(recipe(key)).items()}))
        for found, present in [(files, values(key, "a")), ({}, values(key, "a")), (files, []), (files, values(key, "a")[:1]), (files, values(key, "a")[1:])]:
            call("PortSaveRegistry", "Example", one, entries(found), FOLDERS, LAUNCHER, present)
        continue
    one = recipe(key, **changes)
    save(key, entries(files | OTHER_FILES) + more, one, shown(key))
    save(key, more, one, shown(key))
    for name in files:
        # With several files missing, Go names a random one.
        save(key, entries({other: text for other, text in files.items() if other != name}) + more, one, shown(key))

# Recipes that do not exist

ID = {"UniqueIdMethod": "", "UniqueIdFile": "{root}/id"}
FILES = ["id=1", "a=A", "f/b=B", "f/g/c=C", "x1=1", "x2=2", "xf/d=D", "empty/", "[a]/b=E", 'j={"n":{"list":["p","q"],"text":"r;s","empty":"","number":1.5}}']
for logins in [
    {"{root}/a": "a"}, {"{root}/a": "s/t/a"}, {"{root}/a": ""}, {"{root}/f": "f"}, {"{root}/f/": "g/"}, {"{root}/f/": ""}, {"{root}/x*": "x/"}, {"{root}/x*": "x"}, {"{root}/x*": ""}, {"{root}/x*": "s/x"}, {"{root}/x?": "x/"}, {"{root}/*/b": "x/"},
    {"{root}/none": "a"}, {"{root}/none*": "x/"}, {"{root}/empty": "e"}, {"{root}/empty/*": "e/"}, {" {root}/a ": "a"}, {"%Platform_Folder%/a": "a"}, {"%Nothing%/a": "a"}, {},
    {"JSON_SELECT::{root}/j::n": "j"}, {"JSON_SELECT::{root}/j::n.list": "j"}, {"JSON_SELECT_FIRST::{root}/j::n.list": "j"}, {"JSON_SELECT_LAST::{root}/j::n.list": "j"}, {"JSON_SELECT_LAST;::{root}/j::n.text": "s/j.json"}, {"JSON_SELECT::{root}/j::n.none": "j"},
    {"JSON_SELECT::{root}/j::n.number": "j"}, {"JSON_SELECT::{root}/none::n": "j"}, {"JSON_SELECT::{root}/a::n": "j"}, {"JSON_SELECT::{root}/j": "j"}, {"{root}/a": "s/a", "{root}/f/b": "s/b", "{root}/x*": "s/"},
]:
    for all_required in [False, True]:
        save("", FILES, recipe("", LoginFiles=logins, AllFilesRequired=all_required, **ID))
for required, saved in [(["{root}/a"], "a"), (["{root}/a"], "b"), (["{root}/f/b"], "a"), (["{root}/none"], "a"), (["{root}/id"], "a")]:
    save("", FILES, recipe("", LoginFiles={"{root}/a": saved}, RequiredLoginFiles=required, **ID))
save("", ["id= ", "a=A"], recipe("", LoginFiles={"{root}/a": "a"}, **ID))
save("", ["a=A"], recipe("", LoginFiles={"{root}/a": "a"}, **ID))

# The files that every login has

for required in [["{root}/a"], ["{root}/x*"], ["{root}/a", "{root}/none"], ["{root}/no?e"], ["{root}/empty"], ["{root}/f*"], ["{root}/f/*"], [""], [" "], ["{root}/nil"], ["{root}/n*"], [], None]:
    call("PortValidateLiveLoginFiles", [*FILES, "nil="], required)

EA = recipe("EA Desktop")
SAVED = "{root}/LoginCache/EA Desktop/Player"
for files in [["LocalAppData/cookie.ini=1"], ["LocalAppData/cookie.ini="], ["LocalAppData/other=1"], ["ProgramData/cookie.ini=1"], [], ["LocalAppData/cookie.ini/"]]:
    call("PortValidateSavedLoginFiles", "EA Desktop", EA, [f"LoginCache/EA Desktop/Player/{file}" for file in files], FOLDERS, LAUNCHER, SAVED)
for live, saved, required in [
    ("{root}/l/*", "s/", "{root}/l/a"), ("{root}/l/*", "s/", "{root}/l/*"), ("{root}/l/a*", "s/", "{root}/l/a1"), ("{root}/l", "s", "{root}/l/a"), ("{root}/l/", "s/", "{root}/l/deep/a"), ("{root}/l/a", "s/b", "{root}/l/a"),
    ("{root}/l", "s", "{root}/other"), ("{root}/l", "s", ""), ("{root}/l/b", "s/b", "{root}/l/a"),
]:
    call("PortValidateSavedLoginFiles", "Example", recipe("", LoginFiles={live: saved}, RequiredLoginFiles=[required]), ["c/s/a=1", "c/s/a1=1", "c/s/b=1", "c/s/deep/a=1"], FOLDERS, LAUNCHER, "{root}/c")

# Values in JSON

VALUES = dumps({"text": " a , b ", "list": [" p ", "q", 3], "none": [], "one": "a", "empty": "", "commas": ",,", "number": 1.5, "map": {"a": 1}, "null": None, "lists": [["x"]]})
for name in ["text", "list", "none", "one", "empty", "commas", "number", "map", "null", "lists", "missing"]:
    for first, last in [(False, False), (True, False), (False, True)]:
        for delimiter in ["", ",", ";"]:
            call("PortSelectJSONLoginValue", VALUES, name, first, last, delimiter)

for files, file in [
    (["id= 1a2b \n"], "{root}/id"), (["id=1a2b"], "{root}/id"), (["id="], "{root}/id"), (["id= \n"], "{root}/id"), ([], "{root}/id"), ([], "{root}/new/folder/id"), (["f=x"], "{root}/f/id"),
]:
    call("PortEnsureUniqueIDOnSave", files, file)
