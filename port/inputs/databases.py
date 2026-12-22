#!/usr/bin/env python3
"""Makes the databases in crates/core/tests/files with the real SQLite and LevelDB.

    databases.py <new folder>

The accounts are made up. Python brings SQLite. LevelDB needs plyvel 1.5.1, which has a build of
LevelDB 1.22 in it. A second run gives the same contents, but not the same bytes, because LevelDB
writes the time into LOG.
"""
import json
import pathlib
import shutil
import sqlite3
import sys

import plyvel

target = pathlib.Path(sys.argv[1])

# Battle.net: the account's number and the name that its friends see

battle_net = target / "battle.net"
battle_net.mkdir(parents=True)
ACCOUNTS = [(81000001, "Grizzly#1111"), (81000002, "Pickle#2222"), (81000003, "Zoë#3333"), (81000004, "日本#4444"), (81000005, "")]


def open_db(name, *settings, folder=battle_net):
    db = sqlite3.connect(folder / name, isolation_level=None)
    for setting in ("synchronous=OFF", *settings):
        db.execute("PRAGMA " + setting).fetchall()
    return db


def add_accounts(db):
    db.execute("CREATE TABLE login_cache (account_id_lo INTEGER, account_id_hi INTEGER, battle_tag TEXT)")
    db.executemany("INSERT INTO login_cache VALUES (?, 72057594037927936, ?)", ACCOUNTS)


db = open_db("CachedData.db", "page_size=1024")
db.execute("CREATE TABLE key_value (key TEXT PRIMARY KEY, value BLOB)")
add_accounts(db)
db.close()

# Pages as small as possible, so that one file has pages of pages, long values and freed pages.
db = open_db("large.db", "page_size=512")
add_accounts(db)
db.execute("CREATE TABLE names (id INTEGER PRIMARY KEY, name TEXT, note)")
db.executemany("INSERT INTO names VALUES (?, ?, ?)", ((n * 3, f"Name{n}", "x" * (n % 40)) for n in range(1500)))
db.execute("DELETE FROM names WHERE id BETWEEN 900 AND 1500")
# Among these is the longest row that fits into one page, and into two.
for length in [*range(460, 470), *range(970, 980), 5000]:
    db.execute("INSERT INTO names VALUES (?, ?, ?)", (100000 + length, f"Long{length}", "x" * length))
db.execute("INSERT INTO names VALUES (-5, 'Negative', NULL)")
db.close()

# Every kind of value and column.
db = open_db("kinds.db", "page_size=512")
db.execute("""CREATE TABLE "Kinds" ("the id" INTEGER PRIMARY KEY NOT NULL, `key` VARCHAR(10, 2), [real] DOUBLE,
    number NUMERIC DEFAULT (1 + 2), data BLOB, plain, small INT CHECK (small <> ')'), UNIQUE (key), CONSTRAINT c CHECK (1))""")
for row in [
    (1, "one", 1.5, 10, b"\x01\x02", "a", 1), (2, "2", 2.0, 2.25, b"text", 5, 2), (3, "it's", -1e300, "word", None, 5.5, 127),
    (4, None, 1e-7, 2**40, b"", b"b", -128), (5, "5", 3, "7", "t", None, 32767), (6, "ü 日本", 1e21, -(2**63), b"\xc3\xbc", "ü", 2**31),
    (7, "two\nlines", 0.1, 2**63 - 1, b"z", "", 2**47), (8, "", 100000.0, 0, b"y", "1", 0),
]:
    db.execute("INSERT INTO kinds VALUES (?, ?, ?, ?, ?, ?, ?)", row)
db.execute("ALTER TABLE kinds ADD COLUMN later TEXT DEFAULT 'new'")
db.execute("INSERT INTO kinds VALUES (9, 'nine', 9, 9, NULL, 9, 9, 'set')")
db.execute("CREATE TABLE no_rowid (k TEXT PRIMARY KEY, v) WITHOUT ROWID")
db.execute("CREATE TABLE empty (a, b)")
db.execute("CREATE VIEW seen AS SELECT key FROM kinds")
db.execute("CREATE INDEX by_real ON kinds ([real])")
db.close()

db = open_db("utf16.db", "encoding='UTF-16le'")
add_accounts(db)
db.close()

# While the launcher runs, its last changes are in a second file. The copies are made before SQLite
# closes the database and cleans up.
work = target / "work"
work.mkdir()


def keep(name, copy, *endings):
    for ending in endings:
        shutil.copyfile(work / (name + ending), battle_net / (copy + ending))


db = open_db("a.db", "page_size=1024", "journal_mode=WAL", folder=work)
add_accounts(db)
db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchall()
keep("a.db", "wal_empty.db", "", "-wal")
db.execute("UPDATE login_cache SET battle_tag = 'Renamed#1111' WHERE account_id_lo = 81000001")
keep("a.db", "wal_waiting.db", "", "-wal")
db.execute("PRAGMA wal_checkpoint(FULL)").fetchall()
db.execute("PRAGMA wal_checkpoint(RESTART)").fetchall()
db.execute("UPDATE login_cache SET battle_tag = 'Again#1111' WHERE account_id_lo = 81000001")
db.execute("PRAGMA wal_checkpoint(FULL)").fetchall()
keep("a.db", "wal_written_back.db", "", "-wal")
db.close()

db = open_db("b.db", "page_size=1024", "journal_mode=PERSIST", "cache_size=1", folder=work)
add_accounts(db)
keep("b.db", "journal_done.db", "", "-journal")
db.execute("BEGIN")
db.execute("UPDATE login_cache SET battle_tag = 'Renamed' || account_id_lo")
db.execute("CREATE TABLE filler (a)")
db.executemany("INSERT INTO filler VALUES (?)", (("x" * 500,) for _ in range(20)))
keep("b.db", "journal_waiting.db", "", "-journal")
db.execute("ROLLBACK")
db.close()
shutil.rmtree(work)

# Discord: Chromium writes "_<page>\0\1<name>", and in front of each value how its text is encoded

SETTINGS = {"write_buffer_size": 16 << 10, "block_size": 1024}


def store(users):
    state = {"_state": {"users": users, "canUseMultiAccountMobile": False}, "_version": 0}
    return b"\x01" + json.dumps(state, separators=(",", ":")).encode("latin-1")


def user(number, name, avatar):
    return {"id": str(number), "avatar": avatar, "username": name, "discriminator": "0", "tokenStatus": 1, "pushSyncToken": None}


GRIZZLY = user(100000000000000001, "grizzly", "0123456789abcdef0123456789abcdef")
PICKLE = user(100000000000000002, "pickle", None)


def write_discord(db, page, count):
    here = b"_" + page + b"\x00\x01"
    db.put(b"VERSION", b"1")
    db.put(b"META:" + page, b"\x08\x80\xd0\xb5\xc3\x9b\x92\x17")
    db.put(here + b"MultiAccountStore", store([PICKLE]))
    db.put(here + b"Signed out", b"\x01{}")
    for number in range(count):
        db.put(here + b"SelectedChannelStore%d" % number, b"\x01" + json.dumps({"n": number, "text": f"{number * 7919:x}" * 9}).encode())
    db.delete(here + b"Signed out")
    db.put(here + b"MultiAccountStore", store([GRIZZLY, PICKLE]))
    # The other way in which Chromium writes a text.
    db.put(here + b"Wide", b"\x00" + '{"name":"日本"}'.encode("utf-16-le"))


discord = target / "discord"
discord.mkdir()
for name, page, count, settings in [
    ("leveldb", b"https://discord.com", 3, {}),
    ("large", b"https://canary.discord.com", 900, SETTINGS),
    ("signed_out", b"https://ptb.discord.com", 0, {}),
]:
    with plyvel.DB(str(discord / name), create_if_missing=True, **settings) as db:
        write_discord(db, page, count)
        if name == "signed_out":
            db.delete(b"_" + page + b"\x00\x01MultiAccountStore")
    if name == "leveldb":
        # At its next start, Discord writes the old log into a table and begins a new log.
        with plyvel.DB(str(discord / name)) as db:
            db.put(b"_" + page + b"\x00\x01MultiAccountStore", store([PICKLE, GRIZZLY]))
            db.put("_https://discord.com\x00\x01Ünï".encode(), b"\x01\xfc")

# IndexedDB of Chromium sorts in another way and says so by a name. With these keys it is the same.
with plyvel.DB(str(discord / "indexeddb"), create_if_missing=True, comparator=lambda a, b: (a > b) - (a < b), comparator_name=b"idb_cmp1") as db:
    db.put(b"_https://discord.com\x00\x01MultiAccountStore", store([GRIZZLY]))
for log in discord.glob("*/LOG*"):
    if log.name == "LOG.old":
        log.unlink()
