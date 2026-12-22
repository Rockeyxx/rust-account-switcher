#!/usr/bin/env python3
"""Prints recipe_leveldb.jsonl. databases.py makes the files that are read here."""
import pathlib
import random

from recipes import TEXTS, call

FILES = pathlib.Path(__file__).parents[2] / "crates/core/tests/files/discord"
random.seed(1)

REFERENCES = [text for text in TEXTS if text.startswith("leveldb:")]
assert len(REFERENCES) == 9
for reference in REFERENCES + [
    "", "leveldb:", "leveldb: ", "LEVELDB:C:\\a:b", " LevelDB: C:\\a b : key : a.b ", "leveldb:/a/b:key", "leveldb:/a:key:name", "leveldb:/a:key:na-me", "leveldb:/a:https://x.y:z", "leveldb:/a:https://x.y",
    "leveldb:C:\\a", "leveldb:C:", "leveldb:a:", "leveldb::a", "leveldb:a:b", "leveldb:ab:c", "leveldb:ab:c:", "leveldb:ab::c", "leveldb:ab::", "leveldb:ab:c:d:e.f", "leveldb:ab:c:list[0]", "leveldb:ab:c:1a", "leveldb:ab:c:_a1",
    "leveldb:ab:c:ü", "leveldb:ü:日本:a", "leveldb:ü:ab:a", "xleveldb:a:b", "leveldb", "leveldb:ab:c\\d.e", "leveldb:ab:c:d\\e.f", "leveldb:ab : :c",
]:
    call("PortParseLevelDBReference", reference)
    call("PortIsLevelDBReference", reference)
for path in ["", ".", "[", "a", "_", "1", "a1", "a-b", "a/b.c", "a\\b.c", "a b", "ä", "a.b", "0.a", "a\n"]:
    call("PortLooksLikeGJSONPath", path)

STORE = "_https://discord.com\0\1MultiAccountStore"
for keys in [
    [], ["a"], [STORE], [STORE, "_https://discordapp.com\0\1MultiAccountStore"], ["_https://x.y\0\1OldMultiAccountStoreX", "_https://x.y\0\1multiaccountstore"],
    ["ab", "xaby", "a\0b"], ["x\\y", "x/y/z", "x/\1y"], ["ü", "Ünï", "\0ünï"], ["AB\0", "abc"], ["\0", "\1\2"], ["a\x7fb", "a\x1fb", "a b"], ["zz\0a", "yy\0a"],
]:
    for wanted in ["_https://discord.comMultiAccountStore", STORE, "a", "ab", "AB", "x/y", "x\\y", "ünï", "b", "\0", "none", "a b", "zza", "multiaccountstore"]:
        call("PortFindCompatibleLevelDBKey", keys, wanted)
for key in ["", STORE, "\0\1\x1f\x20\x7f", "a\\b/c", "ü\u0080", "\t\n"]:
    call("PortNormalizeLevelDBKey", key)

# Databases


def read(database, key, *files):
    call("PortResolveLevelDBReference", [f"db=@discord/{database}", *files], "leveldb:{root}/db:" + key)


for database, page in [("leveldb", "discord.com"), ("large", "canary.discord.com"), ("signed_out", "ptb.discord.com"), ("indexeddb", "discord.com")]:
    for reference in REFERENCES:
        read(database, reference.split(":", 2)[2])
    for key in [
        f"_https://{page}MultiAccountStore", f"_https://{page}\0\1MultiAccountStore", "MultiAccountStore:_state.users.1.username", "MultiAccountStore:_state.users.#", "MultiAccountStore:_state", "MultiAccountStore:_version",
        "MultiAccountStore:none", "VERSION", "VERSION:name", "Wide", "Wide:name", "Signed out", "META", "Ünï", "none", "SelectedChannelStore0:n", "SelectedChannelStore899:text", f"_https://{page}SelectedChannelStore1",
    ]:
        read(database, key)
KEY = "_https://discord.comMultiAccountStore:_state.users.0.id"
call("PortResolveLevelDBReference", [], "leveldb:{root}/db:" + KEY)
call("PortResolveLevelDBReference", ["db/"], "leveldb:{root}/db:" + KEY)
call("PortResolveLevelDBReference", ["db=x"], "leveldb:{root}/db:" + KEY)
call("PortResolveLevelDBReference", ["db/CURRENT=x"], "leveldb:{root}/db:" + KEY)
read("leveldb", KEY, "db/lost/000009.ldb=x")

# Damaged files. A launcher that is ended suddenly leaves a log without its end.

for name in ["000005.ldb", "000006.log", "CURRENT", "MANIFEST-000004"]:
    length = (FILES / "leveldb" / name).stat().st_size
    for end in sorted({0, 1, 6, 7, length // 3, length // 2, length - 48, length - 20, length - 1}):
        if end >= 0:
            read("leveldb", KEY, f"db/{name}=@discord/leveldb/{name}|cut:{end}")
