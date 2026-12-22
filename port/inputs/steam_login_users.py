#!/usr/bin/env -S python3 -I
"""Prints steam_login_users.jsonl. The names and Steam IDs belong to nobody."""
import json
import random

out = lambda fn, *args: print(json.dumps({"fn": fn, "args": list(args)}, ensure_ascii=False, separators=(",", ":")))

A, B, C, LOST = ("7656119796026572" + end for end in ("9", "8", "7", "6"))


def row(id, login, name, **marks):
    """Marks with the value None are left out."""
    fields = {"AccountName": login, "PersonaName": name, "RememberPassword": "1", "WantsOfflineMode": "0",
              "SkipOfflineModeWarning": "0", "AllowAutoLogin": "1", "MostRecent": "0", "Timestamp": "1790000000"} | marks
    texts = "".join(f'\t\t"{key}"\t\t"{text}"\n' for key, text in fields.items() if text is not None)
    return f'\t"{id}"\n\t{{\n{texts}\t}}\n'


def users(*rows, name="users"):
    return f'"{name}"\n{{\n{"".join(rows)}}}\n'


GRIZZLY = row(A, "grizzly", "Grizzly", MostRecent="1")
COYOTE = row(B, "coyote", r'Coyote \"the\" back\\slash')
JELLYFISH = row(C, "jellyfish", "Qualle 水母 🪼", RememberPassword="0")
SMALL = users(GRIZZLY, COYOTE)
LARGE = users(GRIZZLY, COYOTE, JELLYFISH)
MODERN = users(row(A, "grizzly", "Grizzly", MostRecent="1", AutoLogin="0"),
               row(B, "coyote", "Coyote", AutoLogin="1", WantsOfflineMode="1", SkipOfflineModeWarning="1"),
               row(C, "jellyfish", "Jellyfish", AutoLogin="0", MostRecent=None))
LOWER_CASE = users(f'\t"{A}"\n\t{{\n\t\t"accountname"\t\t"grizzly"\n\t\t"personaname"\t\t"Grizzly"\n\t\t"mostrecent"\t\t"1"\n'
                   '\t\t"rememberpassword"\t\t"1"\n\t\t"autologin"\t\t"1"\n\t\t"timestamp"\t\t"1"\n\t}\n', COYOTE)
BARE = users(f'\t"{A}"\n\t{{\n\t\t"AccountName"\t\t"grizzly"\n\t}}\n', f'\t"{B}" {{ "PersonaName" "Coyote" }}\n')
NAMELESS = users(row(A, "", ""), row(B, None, None), COYOTE.replace(B, C))
SPACES = users(GRIZZLY.replace(A, f" {A} "), row(B, "coyote", " ", MostRecent=" 1 "))
EMPTY_FIRST = users(f'\t"{A}"\n\t{{\n\t\t"accountname"\t\t""\n\t\t"AccountName"\t\t"grizzly"\n\t\t"MOSTRECENT"\t\t""\n'
                    '\t\t"MostRecent"\t\t"1"\n\t}\n', COYOTE)
TWICE = users(GRIZZLY, COYOTE, GRIZZLY.replace("Grizzly", "Later"),
              row(C, "jellyfish", "Jellyfish").replace('"MostRecent"\t\t"0"', '"MostRecent"\t\t"0"\n\t\t"MostRecent"\t\t"1"'))
SOUND = [
    SMALL, LARGE, MODERN, LOWER_CASE, BARE, NAMELESS, SPACES, EMPTY_FIRST, TWICE,
    SMALL.replace("\n", "\r\n"), "\ufeff" + SMALL, SMALL + "\0", "// a comment\n" + SMALL.replace('"MostRecent"', '// one\n\t\t"MostRecent"'),
    users(GRIZZLY, COYOTE, name="Users"), users(GRIZZLY).replace("\n", " ").replace("\t", " "),
]
WITHOUT_ACCOUNTS = ["", users(), users('\t"x"\n\t{\n\t}\n'), users(row("", "none", "None")), users(row(A, "", "")), users(f'\t"{A}"\t\t"text"\n')]
DAMAGED = [LARGE[:len(LARGE) // 2], SMALL[:-3], "\0" * 200, "no text file", r'"users"\n{\n}\n', '"users"\n{\n\t"' + A + '"\n']
LISTS = SOUND + WITHOUT_ACCOUNTS + DAMAGED
MAIN, BACKUP = "loginusers.vdf", "loginusers.vdf_last"

for text in LISTS:
    out("PortParseLoginUsers", {MAIN: text})
    out("PortParseLoginUsers", {MAIN: SMALL, BACKUP: text})
for text in SOUND:
    out("PortParseLoginUsers", {BACKUP: text})
for main in SOUND + DAMAGED + [""]:
    out("PortParseLoginUsers", {MAIN: main, BACKUP: users(JELLYFISH)})
for main in DAMAGED:
    for backup in WITHOUT_ACCOUNTS + DAMAGED:
        out("PortParseLoginUsers", {MAIN: main, BACKUP: backup})
for main in WITHOUT_ACCOUNTS:
    for backup in WITHOUT_ACCOUNTS:
        out("PortParseLoginUsers", {MAIN: main, BACKUP: backup})
for files in {"other.vdf": SMALL, MAIN: LARGE}, {MAIN: SMALL, BACKUP + "/": ""}:
    out("PortParseLoginUsers", files)
for files in {}, {MAIN: ""}, {MAIN: SMALL}, {BACKUP: SMALL}, {MAIN + "/": ""}:
    out("PortLoginUsersFileExists", files)

for id in [A, "", " ", f" {A} ", "abc", "12345", "123456789012345", "12345678901234", "18446744073709551615", "18446744073709551616",
           "012345678901234567890", "-76561197960265729", "+76561197960265729", "7656119796026572９", "76561197960265_29", "0x11000010000001"]:
    out("looksLikeSteamID64", id)
for text in LISTS:
    out("PortActiveSessionSteamID64", text)
    for id in [A, B, LOST, "", f" {A} "]:
        out("PortHasLoginUser", text, id)
# From loginusers_test.go, and every mix of the two marks.
VALUES = [None, "", "0", "1", " 1 ", "2"]
for auto in VALUES:
    for recent in VALUES:
        for other_auto, other_recent in (("0", "0"), (None, "0"), (None, "1"), ("1", "0"), ("0", "1"), (None, None)):
            out("PortActiveSessionSteamID64", users(row(A, "grizzly", "G", AutoLogin=auto, MostRecent=recent),
                                                    row(B, "coyote", "C", AutoLogin=other_auto, MostRecent=other_recent)))
for text in ['"r" { "Key" "1" "key" "2" }', '"r" { "Key" "" "KEY" "2" }', '"r" { "Other" "1" }', '"r" { }', '"r" { "Key" { } "key" "3" }',
             '"r" { "Ključ" "4" "KEY " "5" }']:
    for key in ["key", "Key", "other", "", "KLJUČ"]:
        out("PortChildStringCI", text, key)

SAVED = [[LOST, "salmon", "Salmon"], [A, "stored", "Stored"], [C, "", "Only a name"], [B, "", ""]]
for id in [LOST, A, B, C, "", "1"]:
    out("PortKnownAccountAsLoginUser", SAVED, id)
    for text in LISTS:
        if (text, id) != (BARE, B):
            out("PortPreflightSwitchTarget", {MAIN: text}, SAVED, id)
    out("PortPreflightSwitchTarget", {}, SAVED, id)
    out("PortPreflightSwitchTarget", {BACKUP: SMALL}, SAVED, id)

# TcNo turns "remember me" off for the other accounts, and it adds marks that are missing. RASwitcher does not, so
# every row has all marks here, and "remember me" is already off.
SAVED[2:] = [[B, "coyote", ""]]
ALL = {"RememberPassword": "0", "AutoLogin": "0"}
GRIZZLY = row(A, "grizzly", "Grizzly", **ALL | {"AutoLogin": "1", "MostRecent": "1"})
COYOTE = row(B, "coyote", r'Coyote \"the\" back\\slash', **ALL | {"WantsOfflineMode": "1", "SkipOfflineModeWarning": "1"})
JELLYFISH = row(C, "jellyfish", "Qualle 水母 🪼", **ALL)
SMALL = users(GRIZZLY, COYOTE)
LARGE = users(GRIZZLY, COYOTE, JELLYFISH)
ALL_MARKS = [
    SMALL, LARGE, SMALL.lower(), SMALL.upper(), SMALL.replace("\n", "\r\n"), "\ufeff" + SMALL, SMALL + "\0", users(GRIZZLY, COYOTE, GRIZZLY.replace("Grizzly", "Later")),
    SMALL.replace('"MostRecent"\t\t"1"', '"MostRecent"\t\t"1"\n\t\t"mostrecent"\t\t"0"\n\t\t"MostRecent"\t\t"1"'),
    users(GRIZZLY, row(B, "", "", **ALL), JELLYFISH), users(GRIZZLY.replace(A, f" {A} "), COYOTE), users(GRIZZLY).replace("\n", " ").replace("\t", " "),
]
for text in ALL_MARKS:
    for id in [A, B, LOST, "", f" {B} "]:
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: text}, SAVED, id)
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: text, BACKUP: LARGE}, SAVED, id)
        out("PortWriteLoginUsersAndAutoLogin", {BACKUP: text}, SAVED, id)
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: "", BACKUP: text}, SAVED, id)
for id in [A, "", LOST, "1"]:
    for text in DAMAGED:
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: text}, SAVED, id)
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: LARGE, BACKUP: text}, SAVED, id)
    for text in "", users():
        out("PortWriteLoginUsersAndAutoLogin", {MAIN: LARGE, BACKUP: text}, SAVED, id)
    out("PortWriteLoginUsersAndAutoLogin", {MAIN: ""}, SAVED, id)
    out("PortWriteLoginUsersAndAutoLogin", {}, SAVED, id)
    out("PortWriteLoginUsersAndAutoLogin", {MAIN: SMALL}, [], id)
    out("PortRemoveSteamAccountFromVDF", {}, id)
for text in SOUND + ALL_MARKS:
    for id in [A, B, LOST, f" {A} "]:
        out("PortRemoveSteamAccountFromVDF", {MAIN: text}, id)
        out("PortRemoveSteamAccountFromVDF", {MAIN: text, BACKUP: LARGE}, id)
        out("PortRemoveSteamAccountFromVDF", {MAIN: "", BACKUP: text}, id)
for text in DAMAGED + WITHOUT_ACCOUNTS:
    out("PortRemoveSteamAccountFromVDF", {MAIN: text}, A)
    out("PortRemoveSteamAccountFromVDF", {MAIN: SMALL, BACKUP: text}, A)

CONFIG = ('"InstallConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t\t"AutoUpdateWindowEnabled"\t\t"0"\n'
          '\t\t\t\t"AlwaysShowUserChooser"\t\t"1"\n\t\t\t\t"Accounts"\n\t\t\t\t{\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n')
LINE = '\t\t\t\t"AlwaysShowUserChooser"\t\t"1"\n'
for files in [{"config.vdf": CONFIG}, {"config.vdf": CONFIG.replace('chooser"\t\t"1', 'chooser"\t\t"0')}, {"config.vdf": CONFIG.replace(LINE, "")},
              {"config.vdf": CONFIG.replace(LINE, LINE + LINE)}, {"config.vdf": ""}, {"config.vdf": CONFIG.replace('Chooser"\t\t"1"', 'Chooser"\t\t""')}]:
    out("PortSetShowSteamSwitcher", files, False)

random.seed(20261222)
MARKS = ["MostRecent", "AutoLogin", "WantsOfflineMode", "SkipOfflineModeWarning"]


def any_row(id):
    text = lambda: random.choice(["0", "1", "x", " 1", "水母"])
    if random.random() < 0.2:
        names = [("AccountName", ""), ("PersonaName", "")]
    else:
        names = [(random.choice(["AccountName", "accountname"]), random.choice(["grizzly", "coyote"])), ("PersonaName", text())]
    fields = names + [(mark, text()) for mark in MARKS] + [("RememberPassword", "0")]
    fields += [(random.choice([mark, mark.lower()]), random.choice(["", text()])) for mark in random.choices(MARKS, k=random.randint(0, 3))]
    random.shuffle(fields)
    return f'\t"{id}"\n\t{{\n' + "".join(f'\t\t"{key}"\t\t"{text}"\n' for key, text in fields) + "\t}\n"


for _ in range(200):
    text = users(*(any_row(random.choice([A, A, B, C])) for _ in range(random.randint(0, 4))), JELLYFISH)
    out("PortParseLoginUsers", {MAIN: text})
    out("PortActiveSessionSteamID64", text)
    out("PortWriteLoginUsersAndAutoLogin", {MAIN: text}, SAVED, random.choice([A, B, LOST, ""]))
    out("PortRemoveSteamAccountFromVDF", {MAIN: text}, random.choice([A, B]))
