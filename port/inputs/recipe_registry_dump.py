#!/usr/bin/env python3
"""Prints the inputs of recipe_registry_dump.jsonl."""
from recipes import TEXTS, call, dumps

PLACES = [text for text in TEXTS if text.startswith("REG:")]
assert len(PLACES) == 12
OTHER_PLACES = [
    "", "REG:", ":", "a", "HKCU", "HKCU:a", "HKCU\\a", "HKCU\\a:", "HKCU\\a: ", ":a\\b", "HKCU\\a:b", " HKCU\\a:b ", "reg:HKCU\\a:b", "HKCU\\a:b:c", "HKCU\\a:*", "HKCU\\a:b*", "HKCU\\a:b?",
    "HKCU\\a:**", "C:\\a", "HKCU\\Ünï:日本*", "HKCU\\a:b\\c", "HKCU\\a:b\\*",
]
for place in PLACES + OTHER_PLACES:
    call("PortSplitRegistryPathValue", place)
    call("PortSplitRegistryPathValue", place.removeprefix("REG:"))
    call("PortSplitRegistryKeyPathAndValueGlob", place)
    call("PortSplitRegistryKeyPathAndValueGlob", place.removeprefix("REG:"))

# Dumps, as TcNo writes them, and older ones that have only texts

MTGA = "REG:HKCU\\SOFTWARE\\Wizards Of The Coast\\MTGA:"
DUMP = {
    "REG:HKCU\\Software\\GOG.com\\Galaxy:refreshToken": {"v": "made-up token", "t": 1},
    "HKCU\\Software\\GOG.com\\Galaxy\\settings:userId": {"v": "42", "t": 4},
    "REG:HKCU\\Software\\Epic Games\\Unreal Engine\\Identifiers:AccountId": "made-up id",
    MTGA + "LastLoginString_*": {"values": {"LastLoginString_h1": {"v": "(hex) 00ff", "t": 3}, "LastLoginString_h0": {"v": "x", "t": 1}, "Other": {"v": "never read"}}},
    MTGA + "unity.*": {"values": {"unity.player": {"v": "7", "t": 11}}},
    "HKCU\\All:*": {"values": {"One": {"v": "1", "t": 1}, "Ünï": {"v": "2"}, "*": {"v": "3"}}},
    "REG:HKCU\\Exact:Name": {"values": {"Name": {"v": "not a pattern"}}, "v": "", "t": 7},
    "REG:HKCU\\Empty:a*": {},
}
JSONS = [
    dumps(DUMP), "{}", "", "[]", "3", "{", '{"a":"b"', '{"a":"b"}x', '{"a":3}', '{"a":[]}', '{"a":true}', '{"a":{"v":3}}', '{"a":{"t":"4"}}', '{"a":{"t":-1}}', '{"a":{"t":4294967295}}', '{"a":{"t":4294967296}}', '{"a":{"t":1.5}}',
    '{"a":{"values":{"b":"text"}}}', '{"a":{"values":{"b":{"v":"x","t":2}},"v":"y","t":1}}', '{"a":{"values":{}}}', '{"a":{"other":1,"v":"x"}}', '{"a":""}', '{"a":" x "}', '{"":"x"}', '{"a":"\\u00fc\\n\\u0000"}', '{"a":"1","a":"2"}',
    '{"b":"1","a":{"v":"2","t":1}}', '\n{ "a" : { "v" : "x" } }\r\n', '{"a":{"values":{"b":{"values":{"c":{"v":"x"}}}}}}',
]
for text in JSONS:
    call("PortRegDumpFromJSON", text)
WANTED = [
    *DUMP, *PLACES, *(MTGA + name for name in ["LastLoginString_h1", "LastLoginString_h0", "LastLoginString_none", "Other", "unity.player", "UNITY.player", "unity.*", "*"]), "REG:HKCU\\All:One", "HKCU\\ALL:One", "hkcu\\all:One", "HKCU\\All:one",
    "HKCU\\All:Ünï", "HKCU\\All:*", "HKCU\\All:", "HKCU\\All\\Below:One", "HKCU\\Exact:Name", "HKCU\\Exact:Other", "HKCU\\Empty:ab", "", "REG:", "x", " HKCU\\All:One ", "reg:HKCU\\All:One", "reg:HKCU\\Exact:Name",
    "HKCU\\Software\\GOG.com\\Galaxy:refreshToken", "REG:HKCU\\Software\\GOG.com\\Galaxy\\settings:userId", "HKCU\\SOFTWARE\\GOG.com\\Galaxy:refreshToken",
]
for wanted in dict.fromkeys(WANTED):
    call("PortRegDumpLookup", dumps(DUMP), wanted)
    call("PortRegDumpLookup", "{}", wanted)

NAMES = ["LastLoginString_h9", "LastLoginString_h10", "LastLoginDate_h1", "unity.b", "unity.a", "WAS-x", "Ünï", "a[b", "Z", "a"]
for pattern in ["LastLoginString_*", "LastLoginDate_*", "unity.*", "WAS-*", "*", "?", "??", "none*", "", "Z", "Ü*", "was-*"]:
    call("PortFirstValueNameMatchingGlob", NAMES, pattern)
    call("PortFirstValueNameMatchingGlob", [], pattern)

for kind, data in [
    (1, ""), (1, "made-up"), (1, " x "), (1, "(hex) 00"), (1, "a\0b\0"), (3, ""), (3, "00"), (3, "00ff10"), (4, "0"), (4, "4294967295"), (11, "0"), (11, "18446744073709551615"),
]:
    call("PortRegistryValueStringForDump", kind, data)
for text in ["", "(hex)", "(hex) 00ff", "(HEX)00 ff", "00FF", "0", "(hex) 0", "xy", " 01 ", "(hex) (hex) 01"]:
    call("PortParseHexReg", text)

# Writing

KEY = "HKCU\\Software\\Port Dump"
TEXT = {"v": "new", "t": 1}
# An entry with neither a text nor a type is not among them. TcNo leaves the value alone, and Rust deletes it.
ENTRIES = [
    {"v": "", "t": 1}, {"v": "", "t": 2}, {"v": "", "t": 3}, {"v": "", "t": 7}, {"v": "", "t": 4}, {"v": "", "t": 11}, {"v": " ", "t": 3}, TEXT, {"v": "new"}, {"v": "%AppData%\\x", "t": 2},
    {"v": "(hex) 00ff", "t": 3}, {"v": "(hex) 0"}, {"v": "(hex) 0", "t": 3}, {"v": "(hex) xy"}, {"v": "(HEX) 01", "t": 0}, {"v": "(hex) 01020304", "t": 4}, {"v": "(hex) 01", "t": 4}, {"v": "42", "t": 4}, {"v": " 42 ", "t": 4},
    {"v": "x", "t": 4}, {"v": "4294967296", "t": 4}, {"v": "18446744073709551615", "t": 11}, {"v": "(hex) 01", "t": 11}, {"v": "text", "t": 3}, {"v": "ünï 日本", "t": 1}, {"v": "x", "t": 99}, {"v": "HKCU\\a:b", "t": 1},
]
for entry in ENTRIES:
    for name in ["Old", "New"]:
        call("PortWriteRegistryFromRegDump", f"REG:{KEY}:{name}", dumps(entry))
    call("PortWriteRegistryFromRegDump", f"REG:{KEY}:LastLogin_*", dumps({"values": {"LastLogin_1": entry, "LastLogin_old": entry}}))
for place in [
    f"{KEY}:New", f" REG:{KEY}:New ", f"reg:{KEY}:New", f"{KEY.lower()}:New", f"HKEY_CURRENT_USER\\Software\\Port Dump:New", f"{KEY}:New:REG_DWORD", f"{KEY}:New:sz", f"{KEY}:DWORD", f"{KEY}", f"{KEY}:", "", "HKXX\\a:b", "HKCU:New", "a",
]:
    call("PortWriteRegistryFromRegDump", place, dumps(TEXT))
    call("PortWriteRegistryFromRegDump", place, dumps({"v": "42", "t": 1}))
for place in [f"REG:{KEY}:*", f"{KEY}:*", f"reg:{KEY}:La*", f"{KEY}:Old", f"REG:{KEY}:Old", KEY, "", "HKXX\\a:*", "a:*"]:
    call("PortWriteRegistryFromRegDump", place, dumps({"values": {"Old": TEXT}}))
    call("PortWriteRegistryFromRegDump", place, dumps({"values": {"New one": TEXT, "Ünï": {"v": "3", "t": 4}, "Old": {"t": 1}}, "v": "not used", "t": 4}))
