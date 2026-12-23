#!/usr/bin/env python3
"""Prints the inputs of recipe_clear.jsonl."""
import json

from logins import KEYS, OTHER_FILES, RECIPES, entries, live_files, on_test_keys, uses_registry, values
from recipes import FOLDERS, LAUNCHER, call, dumps, path, recipe

# The folder of each placeholder has to exist.
BASES = [folder.removeprefix("{root}/") + "/" for folder in [*FOLDERS.values(), LAUNCHER, "{root}/Users/test/Documents"]]


def clear(one, files, door="PortClearCurrentLogin", *more):
    call(door, "Example", one, [*files, *BASES], FOLDERS, LAUNCHER, *more)


for key in KEYS:
    files = live_files(key, "a")
    if uses_registry(key):
        one = dumps(on_test_keys(json.loads(recipe(key))))
        for now in [values(key, "a"), [], values(key, "a")[1:] + ["Other:x=1:stays", values(key, "a")[0].split(":")[0] + ":Volume=4:5"]]:
            clear(one, entries(files | OTHER_FILES), "PortClearRegistry", now)
        for delete in [False, True]:
            changed = dumps(json.loads(one) | {"RegDeleteOnClear": delete})
            clear(changed, [], "PortClearRegistry", values(key, "a"))
        continue
    one = recipe(key)
    for door in ["PortClearCurrentLogin", "PortClearLoginForAddNew"]:
        clear(one, entries(files | OTHER_FILES), door)
        clear(one, [], door)
COOKIES = [path(file) for file in RECIPES["BattleNet"]["AddNewFilesToClear"]]
for present in [COOKIES, COOKIES[:1], COOKIES[2:]]:
    clear(recipe("BattleNet"), [*entries(live_files("BattleNet", "a")), *(f"{file}=x" for file in present)], "PortClearLoginForAddNew")
clear(recipe("BattleNet"), [*entries(live_files("BattleNet", "a")), COOKIES[0] + "/"], "PortClearLoginForAddNew")

APP = "%AppData%/App"
FILES = [f"{path(APP)}/{file}" for file in ["a=1", "a1=1", "b/c=1", "b/d/e=1", 'j={"n": {"text":"r", "m":1}, "z":[1]}', "bad=x"]]
for paths in [
    [APP], [APP + "/a"], [APP + "/a*"], [APP + "/a?"], [APP + "/b"], [APP + "/b/"], [APP + "/*/c"], [APP + "/none"], [APP + "/none*"], ["", " "], [" " + APP + "/a "], ["%Platform_Folder%/x"],
    [f"JSON_EMPTY_VALUE::{APP}/j::n.text"], [f"JSON_EMPTY_VALUE::{APP}/j::n.m"], [f"JSON_EMPTY_VALUE::{APP}/j::n.other"], [f"JSON_EMPTY_VALUE::{APP}/j::new.other"], [f"JSON_EMPTY_VALUE::{APP}/none::n"], [f"JSON_EMPTY_VALUE::{APP}/j"], [f"JSON_EMPTY_VALUE::{APP}/b::n"],
    ["%Nothing%/a"], [APP + "/%x%"],
]:
    clear(recipe("", PathListToClear=paths), FILES)
for files in [[APP + "/a"], [APP + "/../App/a"], [APP + "/a", APP + "/none"], [APP + "/b"], [APP + "/a*"], ["%Nothing%/a"], [APP + "\\..\\a"], [""], []]:
    clear(recipe("", AddNewFilesToClear=files, PathListToClear=[APP + "/a1"]), FILES, "PortClearLoginForAddNew")
    clear(recipe("", SwitchFilesToClear=files), FILES, "PortResolveSwitchFilesToClear", {})

GAME = ["Games/Siege/multiexe/RainbowSix.exe=x", "Games/Siege/game.exe=x", "Games/Other/multiexe/RainbowSix.exe/"]
FIRST, SECOND = [file.split("::")[1] for file in RECIPES["Ubisoft"]["SwitchFilesToClear"]]
for folders in [{FIRST: "{root}/Games/Siege"}, {FIRST: " {root}/Games/Siege/ "}, {SECOND: "{root}/Games/Siege"}, {FIRST: "{root}/Games/Siege", SECOND: "{root}/Games/Other"}, {FIRST: ""}, {FIRST: "Games/Siege"}, {FIRST: "{root}/Games/None"}, {}]:
    clear(recipe("Ubisoft"), GAME, "PortResolveSwitchFilesToClear", folders)
for file in ["HKCU\\K:v::a", "HKCU\\K:v", "HKCU\\K:v::", "::a", "HKCU\\K:v::/a", "HKCU\\K:v::\\a", "HKCU\\K:v::a/../b", "HKCU\\K:v::a:b", "HKCU\\K:v::a*", "HKCU\\K:v::a?", " HKCU\\K:v :: Siege/game.exe "]:
    clear(recipe("", SwitchFilesToClear=["REG_DIR::" + file]), GAME, "PortResolveSwitchFilesToClear", {"HKCU\\K:v": "{root}/Games"})
for raw in ["", "..", "a/..", "a\\..\\b", "a..b", "../a", "...", "a/b", "/..", ".. "]:
    call("PortHasPathTraversal", raw)
