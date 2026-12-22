#!/usr/bin/env -S python3 -I
"""Prints the inputs of recipe_catalog.jsonl. Every recipe of Platforms.json is one of them."""
import json
import pathlib

RECIPES = json.loads((pathlib.Path(__file__).parents[2] / "crates/core/data/Platforms.json").read_text(encoding="utf-8"))["Platforms"]
VARIABLES = {
    "USERPROFILE": r"C:\Users\test", "AppData": r"C:\Users\test\AppData\Roaming",
    "LocalAppData": r"C:\Users\test\AppData\Local", "ProgramData": r"C:\ProgramData",
    "ProgramFiles": r"C:\Program Files", "ProgramFiles(x86)": r"C:\Program Files (x86)",
}


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


def catalog(**recipes):
    return json.dumps({"Platforms": recipes}, ensure_ascii=False)


call("PortParsePlatformNames", "")
for raw in [
    "{}", "[]", "x", '{"Platforms":null}', '{"Platforms":{}}', '{"Platforms":[]}', '{"Platforms":{"a":{}}',
    '{"Version":1,"Platforms":{"b":{},"A":{},"c":{},"B2":{}}}',
    catalog(Zebra={}, apple={}, Über={}, _x={}, Äpfel={}, zebra2={}), "\ufeff" + catalog(A={}),
]:
    call("PortParsePlatformNames", raw)

for name in [*RECIPES, "", "steam", "Discord ", "Unknown"]:
    call("PortParseDescriptor", "", name)
    call("PortParsePlatformEntry", "", name)
    call("PortToPlatformEntry", "", name)

for recipe in [
    {},
    {"PathListToClear": [" SAME_AS_LOGIN_FILES ", "", "  ", " C:\\x "], "LoginFiles": {"b": "1", "a": "2"}},
    {"PathListToClear": ["SAME_AS_LOGIN_FILES", "SAME_AS_LOGIN_FILES"], "LoginFiles": {"a": ""}},
    {"PathListToClear": ["SAME_AS_LOGIN_FILES"]},
    {"PathListToClear": ["same_as_login_files"], "LoginFiles": {"a": ""}},
    {"ExeLocationDefault": [" C:\\a.exe ", "", "C:\\b.exe"], "ExesToEnd": [" a.exe "]},
    {"ExeLocationDefault": "  "},
    {"ExeLocationDefault": 5},
    {"ExeLocationDefault": ["a", 5]},
    {"LoginFiles": ["a"]},
    {"AllFilesRequired": "true"},
    {"Unknown": {"a": [1, 2]}, "UniqueIdFile": "Ünïcode ✓ <&>"},
    {"Extras": {"variables": {"A": "x", "b": ""}, "QuitArgs": "  --quit  --now "}},
    {"Extras": {"ConfigOverrides": [{"File": "a", "Format": "json", "Path": "b.c", "Value": v} for v in [True, 1, 1.5, "x", None]]}},
    {"Extras": {"CredentialSession": {"Target": "t", "SnapshotFile": "s"}}},
]:
    call("PortParseDescriptor", catalog(X=recipe), "X")
    call("PortToPlatformEntry", catalog(X=recipe), "X")
for raw in ["{}", "[]", "nope", '{"Platforms":null}']:
    call("PortParseDescriptor", raw, "X")
    call("PortParsePlatformEntry", raw, "X")

for recipe in RECIPES.values():
    paths = recipe["ExeLocationDefault"]
    call("PortUnmarshalJSON", json.dumps(paths))
    paths = [paths] if isinstance(paths, str) else paths
    call("PortPrimaryExeName", VARIABLES, paths)
    call("PortFirstExpanded", VARIABLES, paths)
for data in ["", " ", "null", " null ", '""', '" a "', "[]", '["",""," b "]', "{}", "5", '"a', '["a"', "true", '"\\u00fc"', "[null]"]:
    call("PortUnmarshalJSON", data)
for variables, paths in [
    ({}, []), ({}, [""]), ({}, ["%AppData%\\a.exe", " C:\\b\\c.exe "]), (VARIABLES, ["", " %AppData%\\a.exe"]),
    ({}, ["%AppData%\\a.exe"]), ({}, ["a.exe"]), ({}, ["C:\\folder\\"]), ({}, ["/usr/bin/steam"]),
    ({}, ["%Unknown%\\x.exe"]), ({}, ["C:/mixed\\a/b.exe"]), ({}, ["https://example.com/a.exe"]),
]:
    call("PortPrimaryExeName", variables, paths)
    call("PortFirstExpanded", variables, paths)
for root in ["/", "C:\\"]:
    call("PortFirstExpanded", {}, [root])

IN_ROOT = {"ProgramFiles": "{root}/one", "LocalAppData": "{root}/two"}
for files, paths in [
    ([], ["%ProgramFiles%\\a.exe"]),
    (["one/a.exe=x"], ["%ProgramFiles%\\a.exe"]),
    (["two/a.exe=x"], ["%ProgramFiles%\\a.exe", "%LocalAppData%\\a.exe"]),
    (["one/a.exe=x", "two/a.exe=x"], [" %LocalAppData%\\a.exe ", "%ProgramFiles%\\a.exe"]),
    (["one/a.exe/", "two/a.exe=x"], ["%ProgramFiles%\\a.exe", "%LocalAppData%\\a.exe"]),
    (["one/ü b.exe="], ["", "%AppData%\\a.exe", "{root}/one/ü b.exe"]),
    (["one/x/a.exe=x"], ["%ProgramFiles%\\y\\..\\x\\a.exe"]),
]:
    call("PortFirstExistingExe", files, IN_ROOT, paths)

METHODS = ["", "Combined", " combined ", "Close", "CLOSE", "TaskKill", "taskkill", "Electron", "electron\n", "Other"]
for method in METHODS:
    call("NormalizeClosingMethod", method)
    call("PortNormalizeClosingMethodForOS", method)
for name in [*RECIPES, "Unknown"]:
    call("DescriptorClosingPolicy", name)
for line in ["", "  ", "-shutdown", "  --quit  --now ", "a\tb\nc", "a\u00a0b", "a\u2003b\u0085c", "\x1fa"]:
    call("LaunchArgTokens", line)
