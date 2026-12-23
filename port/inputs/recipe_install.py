#!/usr/bin/env python3
"""Prints the inputs of recipe_install.jsonl."""
from recipes import FOLDERS, RECIPES, call, path

MENU = "Microsoft/Windows/Start Menu/Programs"
MINE, ALL, DESKTOP = path(f"%AppData%/{MENU}"), path(f"%ProgramData%/{MENU}"), path("%USERPROFILE%/Desktop")
FILES = [
    f"{MINE}/Discord.lnk=", f"{MINE}/Games/Discord.lnk=", f"{MINE}/Games/More/discord.LNK=", f"{MINE}/Discord.txt=", f"{MINE}/Discord PTB.lnk=", f"{MINE}/Origin.lnk/", f"{ALL}/Discord.lnk=", f"{ALL}/A/Discord.lnk=", f"{ALL}/Z.lnk=",
    f"{DESKTOP}/Discord.lnk=", f"{DESKTOP}/Games/Discord.lnk=", f"{DESKTOP}/Z.lnk=", "Users/test/OneDrive/Desktop/discord.lnk=", "Users/test/OneDrive/Desktop/Only here.lnk=",
]
for title in ["Discord", "discord", " Discord ", "Discord PTB", "Origin", "Z", "Only here", "None", "", " ", "Disc*"]:
    call("PortShortcuts", FILES, FOLDERS, title)
call("PortShortcuts", [], FOLDERS, "Discord")
call("PortShortcuts", FILES, FOLDERS | {"USERPROFILE": "", "AppData": "{root}/none"}, "Discord")


def programs(*keys):
    found = []
    for key in keys:
        place = RECIPES[key]["ExeLocationDefault"]
        found.append(path(place if isinstance(place, str) else place[0]) + "=")
    return found


KEYS = sorted(RECIPES)
SMALL = ["Discord", "GOG Galaxy", "OBS Studio", "Steam", "Ubisoft"]
for installed in [[], ["Steam"], ["GOG Galaxy"], ["GOG Galaxy", "Ubisoft", "Steam"], ["OBS Studio"], ["Discord", "OBS Studio", "PS Remote Play"], ["Discord", "Epic Games", "Epic Games (Legacy)"]]:
    call("PortShownLaunchers", programs(*installed), FOLDERS, KEYS, [], [])
for known, shown in [(SMALL, []), (SMALL, ["Steam"]), (SMALL, SMALL), (["Steam"], ["Steam"]), (["Steam"], []), (KEYS, ["Jagex"]), (KEYS, [])]:
    call("PortShownLaunchers", programs("GOG Galaxy", "Ubisoft", "Discord", "Origin"), FOLDERS, KEYS, known, shown)

# Only on Windows: shortcuts to a program
GAMES = ["Games/Riot Client/RiotClientServices.exe=", "Games/Other/other.exe=", f"{MINE}/VALORANT.lnk=to:{{root}}/Games/Riot Client/RiotClientServices.exe", f"{MINE}/Other.lnk=to:{{root}}/Games/Riot Client/other.exe", f"{ALL}/Lost.lnk=to:{{root}}/None/x.exe", f"{DESKTOP}/Lost.lnk=to:{{root}}/Games/Other/x.exe", f"{MINE}/Broken.lnk=x", f"{MINE}/Folder.lnk=to:{{root}}/Games/Riot Client"]
for titles, program in [
    ("VALORANT|League of Legends", "RiotClientServices.exe"), ("League of Legends| VALORANT ", "RiotClientServices.exe"), ("Other", "RiotClientServices.exe"), ("Other", "other.exe"), ("Lost", "other.exe"), ("Broken|VALORANT", "RiotClientServices.exe"), ("Folder", "RiotClientServices.exe"), ("Folder", "Riot Client"),
    ("", "other.exe"), ("|", "other.exe"), ("VALORANT", ""), ("None", "other.exe"),
]:
    call("PortProgramOfShortcut", GAMES, FOLDERS, titles, program)
