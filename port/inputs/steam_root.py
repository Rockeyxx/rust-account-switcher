#!/usr/bin/env -S python3 -I
"""Prints steam_root.jsonl."""
import itertools
import json

out = lambda fn, *args: print(json.dumps({"fn": fn, "args": list(args)}, separators=(",", ":")))

USUAL = "{root}/x86"
VARIABLES = {"ProgramFiles(x86)": USUAL}
CHOSEN = "{root}/games/Steam"

# Each place has the program, an account list, both or nothing.
PROGRAM, ACCOUNTS = "steam.exe=x", "config/loginusers.vdf=x"
STATES = [[], [PROGRAM], [ACCOUNTS], [PROGRAM, ACCOUNTS], ["config/loginusers.vdf/"]]
for usual, chosen, choice in itertools.product(STATES, STATES, ["", f"{CHOSEN}/steam.exe", "steam.exe"]):
    files = [f"x86/Steam/{f}" for f in usual] + [f"games/Steam/{f}" for f in chosen]
    out("PortResolveInstallFolder", files, VARIABLES, choice)
    out("PortInstallRoot", files, VARIABLES, choice)
    # RASwitcher finds only folders with the program, and TcNo others too.
    places = [chosen, usual] if CHOSEN in choice else [usual]
    first = next((p for p in places if ACCOUNTS in p), places[0])
    if PROGRAM in first:
        out("PortAccountsRoot", files, VARIABLES, choice)

for choice in ["", " ", "steam.exe", "./steam.exe", f"{CHOSEN}/steam.exe", USUAL + "/Steam/steam.exe",
               " {root}/games//Steam/../Steam/steam.exe ", "/steam.exe"]:
    out("PortSteamRootCandidates", VARIABLES, choice)
out("PortSteamRootCandidates", {}, "")

for files in [[], ["games/Steam/steam.exe=x"], ["x86/Steam/steam.exe=x"], ["games/Steam/steam.exe=x", "x86/Steam/steam.exe=x"],
              ["games/Steam/steam.exe/", "x86/Steam/steam.exe=x"]]:
    out("PortSteamExeFromCatalog", files, VARIABLES)
    for folder in ["", CHOSEN, USUAL + "/Steam"]:
        out("PortFileExists", files, f"{folder}/steam.exe")
        if files and folder:
            # If the folder has no program, this is the one in the usual place.
            if PROGRAM in str(files) and any(f.startswith("x86") or folder == CHOSEN for f in files):
                out("PortSteamExePath", files, VARIABLES, folder)

out("PortDefaultFolderPath", {"ProgramFiles(x86)": "C:\\Program Files (x86)", "HOME": "/home/test"})
for variables in [{}, {"HOME": "/home/test"}, {"ProgramFiles(x86)": "C:\\Program Files (x86)"}]:
    out("PortSteamExeBaseName", variables)

for path in ["", " ", "c:/program files (x86)/steam", "C:\\Program Files (x86)\\Steam\\steam.exe", "C:/Games/Steam/STEAM.EXE",
             " D:\\Steam\\ ", "D:\\Steam\\\\config\\..", "/games/Steam", "/games/Steam/steam.exe", "steam.exe", ".exe", "D:\\steam.exe",
             "\\\\server\\share\\Steam", "D:", "D:\\", "/"]:
    out("NormalizeFolderPath", path)
    out("LoginUsersPath", path)
