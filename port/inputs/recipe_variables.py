#!/usr/bin/env python3
"""Prints the inputs of recipe_variables.jsonl."""
from recipes import RECIPES, TEXTS, VARIABLES, call, dumps
from token_of_riot import TOKEN

ROOT = {"AppData": "{root}/roaming", "LocalAppData": "{root}/local", "ProgramData": "{root}/data", "USERPROFILE": "{root}/user", "HOME": "{root}/home"}


def slashes(value):
    """Linux knows only `/`."""
    if isinstance(value, dict):
        return {slashes(name): slashes(text) for name, text in value.items()}
    return value.replace("\\", "/")


def recipe(**fields):
    return {"Variables": {}, "LoginFiles": {}, "UserID": "", "Launcher": "{root}/launcher", "UniqueID": "", "Account": "", **fields}


# Every recipe with a value, with the files that it names

FILES = {
    "Discord": ["{}/discord/Local Storage/leveldb=@discord/leveldb"],
    "Discord Canary": ["{}/discordcanary/Local Storage/leveldb=@discord/large"],
    "Discord PTB": ["{}/discordptb/Local Storage/leveldb=@discord/signed_out"],
    "Epic Games": ['{}/com.epicgames.eglv2/auth/auth.json={"prod":{"account_info":{"display_name":" Coyote "}}}'],
    "Riot Games": [f"{{}}/Riot Games/Riot Client/Data/RiotGamesPrivateSettings.yaml=psl:\n  authorization:\n    riot-client:\n      id_token: {TOKEN}\n"],
    "BattleNet": ["{}/Battle.net/Logs/battle.net-20261222T1.log=@battle.net/battle.net-1.txt", "{}/Battle.net/Logs/battle.net-20261222T2.log=@battle.net/battle.net-2.txt", "{}/Battle.net/CachedData.db=@battle.net/CachedData.db"],
}
SAVED = {
    "Discord": ["saved/Local Storage/leveldb=@discord/leveldb"], "Discord Canary": ["saved/Local Storage/leveldb=@discord/large"], "Discord PTB": ["saved/Local Storage/leveldb=@discord/signed_out"],
    "Epic Games": ['saved/auth/auth.json={"prod":{"account_info":{"display_name":"Saved"}}}'], "Riot Games": [f"saved/Data/RiotGamesPrivateSettings.yaml=psl: {{authorization: {{riot-client: {{id_token: {TOKEN}}}}}}}"],
}
for name, one in RECIPES.items():
    extras = one.get("Extras", {})
    fields = {"Variables": extras.get("variables", {}), "LoginFiles": one.get("LoginFiles", {}), "UserID": extras.get("BuiltInUserId", "")}
    texts = [extras[field] for field in ["BuiltInUserId", "BuiltInUsernameFile", "BuiltInProfileImageFile", "ProfilePicPath", "ProfilePicFromFile"] if extras.get(field)]
    texts += extras.get("BuiltInUsernameFileFallbacks", []) + extras.get("BuiltInProfileImageFileFallbacks", [])
    if not texts and not fields["Variables"]:
        continue
    files = [file.replace("{}", folder, 1) for file in FILES.get(name, []) for folder in ["roaming", "local"]]
    for here in [files, []]:
        for change in [slashes, lambda value: value]:
            asks = recipe(**{field: change(value) if "SQLITE" not in value else value for field, value in fields.items()}, UniqueID="id-1")
            for account, more in [("", []), ("{root}/saved", SAVED.get(name, []))]:
                there = {**asks, "Account": account}
                call("PortResolveDescriptorVariables", here + more, ROOT, there)
                call("PortResolveBuiltInRuntimeVariables", here + more, ROOT, there, name, {"known": "1"})
                for text in texts:
                    call("PortResolveDescriptorValue", here + more, ROOT, there, change(text), {"userid": "81000001", "useravatar": "0a1b", "userusername": "grizzly", "BuiltInUserId": "81000001"})
    if name != "BattleNet":
        for live in one.get("LoginFiles", {}):
            if not live.startswith(("REG:", "JSON", "YAML")):
                for account in ["{root}/saved", ""]:
                    call("PortMapLivePathToSavedPath", ROOT, recipe(LoginFiles=slashes({live: one["LoginFiles"][live]}), Account=account), "{root}/" + slashes(live).replace("%AppData%", "roaming").replace("%LocalAppData%", "local"))

# Made-up variables

VALUES = {
    "": "x", " ": "x", " Name ": " {root}/a ", "UPPER": "x", "empty": " ", "path": "%LocalAppData%/a/../b", "web": "https://example.com/%UniqueId%.png", "transform": "a-b|replaceAll(-,+)", "json": "JSON_SELECT::{root}/a.json::a", "yaml": "YAML_SELECT::{root}/a.yaml::a",
    "yaml_missing": "YAML_SELECT::{root}/none.yaml::a", "yaml_bad": "YAML_SELECT::x", "riot": "RIOT_CLIENT_API::{root}/lockfile::/chat/v1/me::icon", "db": "leveldb:{root}/db:VERSION", "db_missing": "leveldb:{root}/none:VERSION", "db_bad": "leveldb:x", "db_transform": "leveldb:{root}/db:VERSION|replaceAll(1,2)",
    "sqlite": "SQLITE:{root}/a.db|SELECT a FROM b", "newest": "LATEST_MODIFIED_FILE:{root}/a*", "launcher": "%Platform_Folder%/x", "none": "%Nothing%",
}
SOME = ["a.json=" + dumps({"a": " one|x ", "b": {"c": "two"}, "t": TOKEN, "n": 3, "e": ""}), "a.yaml=a: ' yaml '\nb: |\n  c\n", "db=@discord/leveldb", "a.db=@battle.net/CachedData.db", "launcher/x=1"]
for name, value in VALUES.items():
    call("PortResolveDescriptorVariables", SOME, ROOT, recipe(Variables={name: value}, UniqueID="id-1"))
    call("PortResolveDescriptorVariables", SOME, {}, recipe(Variables={name: value}, Launcher=""))
call("PortResolveDescriptorVariables", SOME, ROOT, recipe(Variables=VALUES))
LOGIN = {"{root}/live/": "all", "{root}/two/*.json": "patterns/", "{root}/three/one.yaml": "one/two.yaml", "{root}/db": "db", "REG:HKCU\\a:b": "x", "%Nothing%": "y"}
SAVED_FILES = ["live/a.json={\"a\":\"live\"}", "saved/all/a.json={\"a\":\"saved\"}", "saved/patterns/a.json={\"a\":\"pattern\"}", "saved/one/two.yaml=a: saved", "three/one.yaml=a: live", "saved/db=@discord/leveldb", "db=@discord/signed_out", "other.json={\"a\":\"other\"}"]
for value in ["JSON_SELECT::{root}/live/a.json::a", "JSON_SELECT::{root}/two/a.json::a", "JSON_SELECT::{root}/other.json::a", "YAML_SELECT::{root}/three/one.yaml::a", "YAML_SELECT::{root}/other::a", "leveldb:{root}/db:VERSION", "leveldb:{root}/db:SelectedChannelStore",
              "RIOT_CLIENT_API::x::y::z", "LATEST_MODIFIED_FILE:{root}/live/*", "{root}/live/a.json", "leveldb:x"]:
    for account in ["{root}/saved", "{root}/none", ""]:
        call("PortResolveDescriptorValue", SAVED_FILES, ROOT, recipe(LoginFiles=LOGIN, Account=account), value, {})
        call("PortResolveDescriptorVariables", SAVED_FILES, ROOT, recipe(LoginFiles=LOGIN, Account=account, Variables={"a": value}))
for live in ["", " ", "{root}/live"]:
    for path in ["", " ", "{root}/live/a.json", " {root}/live/a.json ", "{root}/live", "{root}/liver/a.json"]:
        call("PortMapLivePathToSavedPath", ROOT, recipe(LoginFiles={live: "all"}, Account="{root}/saved"), path)
for value in [
    "", " ", "%a%", "%A%", "%a%%b%", "x%a%y", "JSON_SELECT::{root}/a.json::%path%", "JSON_SELECT::{root}/a.json::a", "JSON_SELECT::{root}/a.json::b.c", "JSON_SELECT::{root}/a.json::none", "JSON_SELECT::{root}/a.json::n", "JSON_SELECT::{root}/a.json::e", "JSON_SELECT::{root}/none.json::a", "JSON_SELECT::x",
    "JSON_SELECT::{root}/a.json::b.c|replaceAll(t,T)", "JSON_SELECT_FIRST,::{root}/a.json::a", "JSON_SELECT_LAST,::{root}/a.json::a", "YAML_SELECT::{root}/a.yaml::a|replaceAll(y,Y)", "YAML_SELECT::{root}/*.yaml::b", "leveldb:{root}/db:VERSION|replaceAll(1,2)", "LEVELDB:{root}/db:VERSION",
    "LATEST_MODIFIED_FILE:{root}/a*", "latest_modified_file: {root}/a* ", "LATEST_MODIFIED_FILE:", "LATEST_MODIFIED_FILE:{root}/none*", "LATEST_MODIFIED_FILE:{root}/a.json|replaceAll(json,x)", "SQLITE:{root}/a.db|SELECT battle_tag FROM login_cache WHERE account_id_lo = '%b%'", "sqlite:{root}/a.db|SELECT battle_tag FROM login_cache",
    "SQLITE:{root}/a.db", "SQLITE:|x", "SQLITE:x|", "SQLITE:{root}/none.db|SELECT a FROM b", "https://example.com/%a%.png|replaceAll(1,2)", "{root}/a/../b", "%LocalAppData%/x|substring(0)", "text|unknown(1)", "RIOT_CLIENT_API::{root}/lockfile::/chat/v1/me::icon", " JSON_SELECT::{root}/a.json::a ",
]:
    call("PortResolveDescriptorValue", SOME, ROOT, recipe(UniqueID="id-1"), value, {"a": "1", "b": "81000003", "path": "b.c", "": "never"})
    call("PortResolveBuiltInRuntimeVariables", SOME, ROOT, recipe(UserID=value), "Example", {"a": "1", "builtinuserid": "old"})
for value in ["LATEST_MODIFIED_FILE:{root}/log*", "{root}/log1", "{root}/log2", "{root}/none", "{root}", "plain"]:
    for launcher in ["BattleNet", " battlenet ", "Battle.net"]:
        call("PortResolveBuiltInRuntimeVariables", ["log1=@battle.net/battle.net-1.txt", "log2=@battle.net/battle.net-2.txt"], ROOT, recipe(UserID=value), launcher, {})
        call("PortResolveBuiltInRuntimeVariables", ["log2=@battle.net/battle.net-2.txt", "log1=@battle.net/battle.net-1.txt"], ROOT, recipe(UserID=value), launcher, {})

for value in ["", "x", "LATEST_MODIFIED_FILE:", "LATEST_MODIFIED_FILE: ", " latest_modified_file: {root}/a* ", "LATEST_MODIFIED_FILE:{root}/*", "LATEST_MODIFIED_FILE:{root}/a.json", "LATEST_MODIFIED_FILE:{root}/none", "LATEST_MODIFIED_FILE:%LocalAppData%/*", "LATEST_MODIFIED_FILE:%Nothing%/*", "LATEST_MODIFIED_FILE:{root}/launcher/*", "LATEST_MODIFIED"]:
    call("PortResolveLatestModifiedFileValue", SOME, ROOT, value)
    call("PortResolveLatestModifiedFileValue", ["b/", "local/b=1", "local/a=2"], ROOT, value)
for value in ["", "x", "SQLITE:", "SQLITE:|", "SQLITE:a|", "SQLITE: |b", "SQLITE:{root}/a.db", "SQLITE:{root}/a.db|x", "sqlite: {root}/a.db | SELECT battle_tag FROM login_cache WHERE account_id_lo = '81000003' ", "SQLITE:{root}/a.db|SELECT battle_tag FROM login_cache WHERE account_id_lo = '1|2'", "SQLITE:{root}/none|SELECT a FROM b", "SQLITE:%LocalAppData%/x|SELECT a FROM b"]:
    call("PortResolveSQLiteValue", SOME, ROOT, value)

for path in [*(text for text in TEXTS if "*" in text and "\\" in text and "[" not in text), "", " ", "*", "a", "a*", "/", "/*", "/a/b*", "/a/b/*", "/a/*/b*", "a/b?", "a\\b\\*", "a\\b*", "C:\\a*", "C:\\*", "C:*", " /a/b* ", "//a/b*", "/a//b*", "/a/../b*", "a/", "\\\\server\\share\\a*"]:
    call("PortNonGlobPrefix", path)
    call("PortNonGlobPrefix", path.replace("\\", "/"))
LOGS = [f"I Opened database at: C:\\Battle.net\\Account\\{i}\\account.db" for i in (1, 22)]
for data in ["", *LOGS, "\r\n".join(LOGS), "\n".join(LOGS[::-1]), " ".join(LOGS), LOGS[0].lower(), LOGS[0].replace("\\", "/"), LOGS[0].replace(": C", ":C"), LOGS[0].replace(": C", ":\n\t C"), LOGS[0].replace("Battle.net", "Battlexnet"), LOGS[0].replace("\\1\\", "\\\\"), LOGS[0].replace("\\1\\", "\\1a\\"), LOGS[0].replace("\\Battle", "\n\\Battle"), LOGS[0].replace("C:", "日本:")]:
    call("PortParseBattleNetAccountIDFromLogData", data)
for text in ["", "%a%", "%a%%a%", "%b%", "%A%", "a%", "% %", "%%", "%ü%"]:
    for known in [{}, {"a": "1"}, {"a": "", "ü": "日本"}, {"": "x", " ": "y"}, {"A": "2", "a": "1"}]:
        call("PortExpandDescriptorVariables", text, known)
        call("PortExpandWithDescriptorVariables", VARIABLES, text + "/%AppData%/%Platform_Folder%", known, "/launcher")
for text in TEXTS:
    if "::" in text or ":" in text[3:]:
        call("PortIsDescriptorSelector", text)
for text in ["", " YAML_SELECT::a", "YAML_SELECT", "RIOT_CLIENT_API::", " RIOT_CLIENT_API::x", "riot_client_api::x", "RIOT_CLIENT_API:x"]:
    call("PortIsDescriptorSelector", text)
