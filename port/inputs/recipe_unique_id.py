#!/usr/bin/env python3
"""Prints the inputs of recipe_unique_id.jsonl."""
from recipes import FOLDERS, LAUNCHER, RECIPES, call, dumps, path, recipe
from token_of_riot import TOKEN, token


def read(key, files, launcher=LAUNCHER, door="PortReadUniqueID", **changes):
    call(door, key, recipe(key, LoginFiles={}, PathListToClear=[], **changes), files, FOLDERS, launcher)


def file_of(key):
    raw = RECIPES[key]["UniqueIdFile"]
    return path(raw.split("::")[1] if "::" in raw else raw)


# Every recipe with the files that its ID comes from

UBISOFT = "0a1b2c3d-1111-2222-3333-444455556666"
OTHER = "0A1B2C3D-aaaa-bbbb-cccc-DDDDEEEEFFFF"
DATABASES = ["leveldb", "large", "signed_out"]
TEXTS_OF = {
    "Escape from Tarkov": [dumps({"login": " grizzly@example.com ", "a": 1}), dumps({"login": ""}), dumps({"a": 1}), dumps({"login": None}), dumps({"login": 5}), "", "x", "\ufeff" + dumps({"login": "a"})],
    "Roblox": [dumps({"UserId": "123"}), dumps({"UserId": 123}), dumps({"UserId": 12345678901234567890}), dumps({"UserId": ""}), "{", dumps({"UserId": ["a", "b"]})],
    "EA Desktop": ["[x]\r\nid=1234\r\nother=5\r\n", "id=\n", "id\n", "", "= a b \n"],
    "Ubisoft": [f"a User: {UBISOFT} b\nUser:\t{OTHER}\nx", f"User: {UBISOFT}", "User: none", "", f"user: {UBISOFT}", f"User: {UBISOFT}x"],
    "Spotify (Windows Store)": ['a=1\nautologin.username="grizzly"\nb="c"\n', 'autologin.username=""', "a=1", 'autologin.username="a" "b"'],
    "BattleNet": [
        dumps({"Client": {"SavedAccountNames": names}}) for names in ["grizzly@example.com,jellyfish@example.com", " grizzly@example.com ", "", ",a", " , a", None, 5, ["a", "b"], [], [" c "], {"a": "b"}]
    ] + ["{}", "", "x", dumps({"Client": 1})],
}
OWN = [key for key, one in RECIPES.items() if one.get("UniqueIdMethod") == "CREATE_ID_FILE"]
assert len(OWN) == 11
TEXTS_OF |= {key: ["1a2b3c4d5e6f7081"] for key in OWN}
TEXTS_OF[OWN[0]] += ["", " ", " a b \r\n", "\ufeffa", "ü"]
done = set(TEXTS_OF)
for key, texts in TEXTS_OF.items():
    required = [f"{path(file)}=session" for file in RECIPES[key].get("RequiredLoginFiles", [])]
    for text in texts:
        read(key, [f"{file_of(key)}={text}", *required])
    read(key, [])
    read(key, [file_of(key) + "/", *required])
    if required:
        read(key, [f"{file_of(key)}={texts[0]}"])
        read(key, [f"{file_of(key)}={texts[0]}", required[0].split("=")[0] + "="])
        read(key, [f"{file_of(key)}={texts[0]}", required[0].split("=")[0] + "/"])
for key in ["Discord", "Discord Canary", "Discord PTB"]:
    done.add(key)
    folder = path(RECIPES[key]["UniqueIdFile"].split(":")[1])
    for database in DATABASES:
        read(key, [f"{folder}=@discord/{database}"])
    read(key, [])

done.add("Riot Games")
DATA = path("%LocalAppData%/Riot Games/Riot Client/Data")


def riot(id_token):
    return dumps({"psl": {"authorization": {"riot-client": {"id_token": id_token}}}})


SECOND = token({"sub": "second"})
for files in [
    [f"RiotGamesPrivateSettings.yaml={riot(TOKEN)}"], [f"RiotClientPrivateSettings.yaml={riot(TOKEN)}"], [f"RiotGamesPrivateSettings.yaml={riot(TOKEN)}", f"RiotClientPrivateSettings.yaml={riot(SECOND)}"],
    [f"RiotClientPrivateSettings.yaml={riot(SECOND)}", f"RiotGamesPrivateSettings.yaml={riot(TOKEN)}"], ["RiotGamesPrivateSettings.yaml=", f"RiotClientPrivateSettings.yaml={riot(SECOND)}"], ["RiotGamesPrivateSettings.yaml=a: b: c"],
    ["RiotGamesPrivateSettings.yaml={}"], [f"RiotGamesPrivateSettings.yaml={riot('')}"], [f"RiotGamesPrivateSettings.yaml={riot('nothing')}"], [f"RiotGamesPrivateSettings.yaml={riot(None)}"], ["Riot.yaml=x"], [],
]:
    read("Riot Games", [f"{DATA}/{file}" for file in files])

done.add("Rockstar")
CACHE = path("%LocalAppData%/Rockstar Games/Social Club/Launcher/Renderer/Default/Cache/Cache_Data")
EMAIL = "x\u0001<Email>{}</Email>y"
for files in [
    ["data_1=" + EMAIL.format("grizzly@example.com")], ["data_1=" + EMAIL.format("a@example.com"), "data_0=" + EMAIL.format("b@example.com")], ["data_1=none", "data_0=" + EMAIL.format("b@example.com")], ["data_1=", "data_0=" + EMAIL.format(" ")],
    ["data_1/", "data_0=" + EMAIL.format("b@example.com")], ["other=" + EMAIL.format("b@example.com")], [],
]:
    read("Rockstar", [f"{CACHE}/{file}" for file in files])
read("Rockstar", [], UniqueIdFile="")
read("Other", [f"{CACHE}/data_1=x"], UniqueIdMethod="BUILTIN", UniqueIdFile="x")
read("rockstar", ["a=" + EMAIL.format("c@example.com")], UniqueIdMethod="builtin", UniqueIdFile="{root}/a")
for data in ["", "<Email>", "<Email></Email>", "<Email> </Email><Email> a </Email>", "</Email><Email>b</Email>", "<Email>a<Email>b</Email>", "<email>a</email>", "<Email>a", "ü<Email>ä</Email>"]:
    call("PortParseRockstarEmail", data)

# The IDs in the registry and the one that Windows encrypts have doors of their own. Steam is no recipe here.
LEFT = {key for key, one in RECIPES.items() if one.get("UniqueIdMethod") in ("REGKEY", "DPAPI_JSON_SELECT", "STEAM")}
assert done | LEFT == set(RECIPES) and len(LEFT) == 6

# Recipes that do not exist

JSON = dumps({"a": {"b": " x , y ", "list": [" 1 ", "2"], "none": [], "n": 1.50}})
for method, file in [
    ("", "JSON_SELECT::{root}/f::a.b"), ("", "JSON_SELECT_FIRST::{root}/f::a.b"), ("", "JSON_SELECT_LAST::{root}/f::a.b"), ("", "JSON_SELECT_FIRST::{root}/f::a.list"), ("", "JSON_SELECT_LAST::{root}/f::a.list"), ("", "JSON_SELECT::{root}/f::a.list"),
    ("", "JSON_SELECT_LAST::{root}/f::a.none"), ("", "JSON_SELECT_FIRST::{root}/f::a.none"), ("", "JSON_SELECT_LAST::{root}/f::a.n"), ("", "JSON_SELECT_LAST;::{root}/f::a.b"), ("", "JSON_SELECT_FIRSTx::{root}/f::a.b"),
    ("JSON_SELECT", "{root}/f::a.b"), ("JSON_SELECT_LAST", "{root}/f::a.b"), ("JSON_SELECT_FIRST;", "{root}/f::a.b"), ("json_select", "{root}/f::a.b"), ("JSON_SELECT", "JSON_SELECT_LAST::{root}/f::a.b"), ("JSON_SELECT", "{root}/f"), ("JSON_SELECT", ""),
    (" JSON_SELECT ", " {root}/f::a.b "), ("other", "{root}/f"), ("", "{root}/f"), ("", "{root}/none"), ("", ""), ("CREATE_ID_FILE", ""), ("create_id_file", "{root}/f"), ("STEAM", "{root}/f"), ("YAML_SELECT", "{root}/f"), ("YAML_SELECT", "YAML_SELECT::{root}/f"),
    ("yaml_select", "YAML_SELECT::{root}/f::a.b"), ("YAML_SELECT", "YAML_SELECT::{root}/f::a.none"), ("YAML_SELECT", "YAML_SELECT::{root}/f::a.b|substring(9)"), ("YAML_SELECT", "YAML_SELECT::%Platform_Folder%/f::a.b"), ("LEVELDB", ""), ("LEVELDB", "{root}/f"), ("leveldb", "leveldb:{root}/f"),
]:
    read("Example", [f"f={JSON}", f"Launchers/Example/f={JSON}"], UniqueIdMethod=method, UniqueIdFile=file)
for regex, text in [("", " a "), ("EMAIL_REGEX", 'x "grizzly@example.com" y'), ("EMAIL_REGEX", "none"), (r"a(\d+)|b", "xb"), (r"a(\d+)|b", "a12"), (r"(a)(b)", "ab"), (r"\w+", " ab "), ("[", "a"), ("x*", "a"), (r"(?s)(.*)c", "ü\nb c")]:
    read("Example", [f"f={text}"], UniqueIdFile="{root}/f", UniqueIdRegex=regex)
for required in [["{root}/s"], ["{root}/s*"], ["{root}/s", "{root}/none"], ["{root}/s", "{root}/empty"], ["{root}/e*"], [""], [" "], ["{root}/folder"], ["{root}/folder*"], ["{root}/f?lder/*"], ["%Platform_Folder%/l"], ["{root}/s", ""]]:
    read("Example", ["f=id", "s=1", "empty=", "e2=", "folder/", "folder2/x=1", "Launchers/Example/l=1"], UniqueIdFile="{root}/f", RequiredLoginFiles=required)
read("Example", ["f=id"], launcher="", UniqueIdFile="%Platform_Folder%/f")

for id_ in ["", "a", "a" * 128, "a" * 129, "ü" * 64, "ü" * 65, "a b", "a\tb", "a\u00a0b", "a\u0085b", "a\u200bb", "a\u007fb", "0123456789abcdef0123456789abcdef"]:
    call("PortValidateDescriptorJSONUniqueID", id_)

for data in [JSON, "\ufeff" + JSON, "", "x", "[1]", '{"a":"b"}', '{"a":" "}', '{"a":null}', '{"a":5}']:
    for name in ["a", "a.b", "a.list", "none"]:
        call("PortSelectDescriptorJSON", data, name)

# Only on Windows: the registry, and files that Windows has encrypted for this user

for values, place in [
    (["K:a=1: x "], "K:a"), (["K:a=1:"], "K:a"), (["K:a=2:%x%"], "K:a"), (["K:a=4:7"], "K:a"), (["K:a=3:00ff"], "K:a"), (["K:a=3:"], "K:a"), (["K:a=1:x"], "K:A"), (["K:a=1:x"], "K:b"), ([], "K:a"), (["K:a=1:x"], "K"), (["K:a=1:x", "K:b=1:y"], "K:*"),
    (["K:Last_1=1:x", "K:b=1:y"], "K:Last_*"), (["K:Last_1=3:78", "K:b=1:y"], "K:Last_?"), (["K:b=1:y"], "K:Last_*"), ([], "K:Last_*"), (["K:Last_1=4:9"], "K:Last_*"),
]:
    for prefix in ["", "REG:", " reg:"]:
        call("PortUniqueFromRegKey", values, prefix + "HKCU\\Software\\Port Flow\\" + place)
for place in ["", "REG:", "HKXX\\a:b", "a"]:
    call("PortUniqueFromRegKey", [], place)

EPIC = file_of("Epic Games")
for content in [dumps({"account_id": "0123456789abcdef0123456789abcdef"}), dumps({"account_id": " a "}), dumps({"account_id": "a b"}), dumps({"account_id": 5}), dumps({"account_id": ""}), "{}", "x", "\ufeff" + dumps({"account_id": "a"})]:
    read("Epic Games", [f"{EPIC}={content}"], door="PortReadProtectedUniqueID")
read("Epic Games", [], door="PortReadProtectedUniqueID")
read("Epic Games", [f"{EPIC}={dumps({'account_id': 'a'})}"], door="PortReadProtectedUniqueID", UniqueIdFile="JSON_SELECT_FIRST::{root}/x::a")
read("Epic Games", ["a.dpapi=" + dumps({"b": "c"})], door="PortReadProtectedUniqueID", UniqueIdFile="{root}/a.dpapi::b")
read("Epic Games", ["a.dpapi=" + dumps({"b": "c"})], door="PortReadProtectedUniqueID", UniqueIdFile="{root}/a.dpapi")
read("Epic Games", ["plain=" + dumps({"b": "c"})], door="PortReadProtectedUniqueID", UniqueIdFile="{root}/plain::b")
