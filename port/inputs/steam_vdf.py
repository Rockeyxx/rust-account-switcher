#!/usr/bin/env -S python3 -I
"""Prints steam_vdf.jsonl. The names and Steam IDs belong to nobody."""
import json
import random

out = lambda fn, *args: print(json.dumps({"fn": fn, "args": list(args)}, ensure_ascii=False, separators=(",", ":")))

ROW = ('\t"%s"\n\t{\n\t\t"AccountName"\t\t"%s"\n\t\t"PersonaName"\t\t"%s"\n\t\t"RememberPassword"\t\t"1"\n'
       '\t\t"WantsOfflineMode"\t\t"0"\n\t\t"SkipOfflineModeWarning"\t\t"0"\n\t\t"AllowAutoLogin"\t\t"1"\n'
       '\t\t"MostRecent"\t\t"0"\n\t\t"Timestamp"\t\t"1790000000"\n\t}\n')
LOGIN_USERS = '"users"\n{\n' + "".join(ROW % row for row in [
    ("76561197960265729", "grizzly", "Grizzly"),
    ("76561197960265730", "coyote", r'Coyote \"the\" back\\slash'),
    ("76561197960265731", "jellyfish", "Qualle 水母 🪼"),
]) + "}\n"
CONFIG = ('"InstallConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n'
          '\t\t\t\t"AutoUpdateWindowEnabled"\t\t"0"\n\t\t\t\t"AlwaysShowUserChooser"\t\t"1"\n'
          '\t\t\t\t"Accounts"\n\t\t\t\t{\n\t\t\t\t\t"grizzly"\n\t\t\t\t\t{\n\t\t\t\t\t\t"SteamID"\t\t"76561197960265729"\n'
          '\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n')
LOCAL = ('"MachineUserConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t\t"ConnectCache"\n'
         '\t\t\t\t{\n\t\t\t\t\t"1a2b3c4d1"\t\t"00ff00ff"\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n')
WHOLE = [LOGIN_USERS, CONFIG, LOCAL]

for text in WHOLE:
    out("PortReadBytes", text)
    out("PortReadBytes", text.replace("\n", "\r\n"))
    out("PortReadBytes", text + "\0")
    # Half a file, as after a crash.
    for part in range(1, 8):
        out("PortReadBytes", text[:len(text) * part // 8])

# From the tests of steam-go and of vdfsafe.
for text in [
    '"root" { "k" "v" }', '"root" { "a" { "b" { "c" "d" } } }', '"root" { "empty" { } }',
    r'"root" { "path" "C:\Games" "next" "value" }', r'"root" { "n" "line1\nline2" "q" "a\"b" "b" "a\\" "next" "v" }',
    '"root" { "k" "{\n}" }', '"root" { "k" "1" "other" "x" "k" "2" }', '"root" { "k" "1" } "root" { "k" "2" }',
    '"root"\n{\n\t// double slash\n\t/ single slash\n\t/* block on one line */ "ignored" "x"\n\t#base "file"\n\t"k" "v" // trailing\n}\n',
    '"root" { "k" "v" }\0', '"root"\r\n{\r\n\t"k"\t"v"\r\n}\r\n', "", " \n\t\r\n", "// nothing here\n", "// nothing here",
    '"a"', '"root" { "a" }', "{", "}", '"root" { "k" "v"', '"root" { "k" "v" }\n}', '"root"\n{\n\t"k" "v', '"a\\', '"',
    'root { "k" "v" }', '"root"\n{\n\t"multi\n\nline" "v"\n\t"k"\n}', '"a" { } "b" { }', '"a" "b"', '"a" "b" "a" "c"',
    '"a" "b" "a" { "c" "d" }', '"a" { "k" "" "" "v" "" { } }', '"root" { { "k" "v" } }', '"root" "v" }',
    '"root" { "k" "1" "K" "2" }', '"root" { "k" { "x" "1" } "k" { "y" "2" } }', '"root" { "k" { "x" "1" } "k" "2" }',
    '"ro\\"ot" { "tab\\there" "cr\\rlf\\n" }', '"root" { "k" "v" [$WIN32] }',
]:
    out("PortReadBytes", text)
for depth in (999, 1000, 1001):
    out("PortReadBytes", '"a"{' * depth + "}" * depth)

texts = ["", "plain", r"one\backslash", r"two\\backslashes", r"three\\\backslashes", 'a "quoted" name', "tab\tand\nnewline\r",
         "C:\\Program Files (x86)\\Steam\\steam.exe", "ends with a backslash\\", r"steamapps\sourcemods", r"\q\x\\\"\n\r\t",
         "\\", "\\\\", "\\\"", "水母 🪼", "\\水", "a\\", "a\\\\\\"]
for text in texts:
    for fn in ("Escape", "Unescape", "PortEscapeVDF"):
        out(fn, text)

# Pieces in a random order find what nobody thinks of. Most real mistakes are one piece too many or
# too few, so whole files get those too.
random.seed(20261222)
PIECES = ['"a"', '"b"', '"A"', '""', '"x y"', "{", "}", " ", "\n", "\t", "\r\n", "// c\n", "#x\n", "/", r'"\""', r'"\\"',
          r'"\n"', '"', "\\", "z", "[$X]", '"a" "b"', '"c" {', "}\n", '"ü"']
for _ in range(400):
    out("PortReadBytes", "".join(random.choice(PIECES) for _ in range(random.randint(1, 14))))
SOUND = ['"a" "1"', '"b" "2"', '"a" { "x" "1" }', '"c" { }', '"d" { "a" { "a" "3" } }', "// c\n", "#c\n", '"b" ""', "\r\n"]
for _ in range(200):
    out("PortReadBytes", '"r" { ' + " ".join(random.choice(SOUND) for _ in range(random.randint(0, 9))) + " }")
SMALL = '"users"\n{\n' + ROW % ("76561197960265729", "grizzly", r"Gri\"zz\\ly") + "}\n"
for _ in range(200):
    at = random.randrange(len(SMALL))
    cut = random.randint(0, 2)
    out("PortReadBytes", SMALL[:at] + random.choice(["", '"', "{", "}", "\\", "\n", "/"]) + SMALL[at + cut:])

GRIZZLY = ["76561197960265729", "grizzly", "Grizzly", "1790000000", "0", "1", "1", "1", "0"]
COYOTE = ["76561197960265730", "coyote", 'Coyote "the" back\\slash', "1780000000", "0", "0", "0", "0", ""]
for rows in [
    [GRIZZLY], [COYOTE], [GRIZZLY, COYOTE], [["76561197960265731", "jellyfish", "", "", "", "0", "0", "", " "]],
    [["76561197960265731", "jellyfish", "Qualle 水母 🪼\n\t\r", "1", "1", "1", "1", "1", "1"]],
    [["  ", "nobody", "", "", "", "", "", "", ""], GRIZZLY],
    [[" 76561197960265731 ", "a", "b", " ", "c", "d", "e", "f", "g"]],
]:
    out("PortLoginUsersToText", rows)
