#!/usr/bin/env -S python3 -I
"""Prints steam_root.jsonl."""
import itertools
import json

out = lambda fn, *args: print(json.dumps({"fn": fn, "args": list(args)}, separators=(",", ":")))

USUAL = "{root}/x86"
VARIABLES = {"ProgramFiles(x86)": USUAL, "HOME": "{root}/home"}
PLACES = {"usual": "x86/Steam", "chosen": "games/Steam", "home": "home/.local/share/Steam"}

# Each place has the program, an account list, both or nothing.
FIND = ["PortResolveInstallFolder", "PortInstallRoot", "PortAccountsRoot"]
STATES = [[], ["steam.exe=x"], ["config/loginusers.vdf=x"], ["steam.exe=x", "config/loginusers.vdf=x"], ["config/loginusers.vdf/"]]
for usual, chosen, choice in itertools.product(STATES, STATES, ["", "{root}/games/Steam/steam.exe", "steam.exe"]):
    files = [f"{PLACES['usual']}/{f}" for f in usual] + [f"{PLACES['chosen']}/{f}" for f in chosen]
    for fn in FIND:
        out(fn, files, VARIABLES, choice)
for fn in FIND:
    out(fn, ["home/.local/share/Steam/config/loginusers.vdf=x"], VARIABLES, "")
    out(fn, [], {}, "")

for choice in ["", " ", "steam.exe", "./steam.exe", "{root}/games/Steam/steam.exe", "{root}/x86/Steam/steam.exe",
               " {root}/games//Steam/../Steam/steam.exe ", "/steam.exe"]:
    out("PortSteamRootCandidates", VARIABLES, choice)
out("PortSteamRootCandidates", {}, "")

for files, root in itertools.product(
        [[], ["games/Steam/steam.exe=x"], ["x86/Steam/steam.exe=x"], ["games/Steam/steam.exe=x", "x86/Steam/steam.exe=x"],
         ["games/Steam/steam.exe/", "x86/Steam/steam.exe=x"]],
        ["", "{root}/games/Steam", " {root}/games/Steam ", "{root}/x86/Steam"]):
    out("PortSteamExePath", files, VARIABLES, root)
    out("PortSteamExeFromCatalog", files, VARIABLES)
    out("PortFileExists", files, f"{root}/steam.exe")

for variables in [{}, {"HOME": ""}, {"HOME": "/home/test"}, {"ProgramFiles(x86)": "C:\\Program Files (x86)", "HOME": "/home/test"}]:
    out("PortDefaultFolderPath", variables)
    out("PortSteamExeBaseName", variables)

for path in ["", " ", "c:/program files (x86)/steam", "C:\\Program Files (x86)\\Steam\\steam.exe", "C:/Games/Steam/STEAM.EXE",
             " D:\\Steam\\ ", "D:\\Steam\\\\config\\..", "/games/Steam", "/games/Steam/steam.exe", "steam.exe", ".exe", "D:\\steam.exe",
             "\\\\server\\share\\Steam", "D:", "D:\\", "/"]:
    out("NormalizeFolderPath", path)
    out("LoginUsersPath", path)
