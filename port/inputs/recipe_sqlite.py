#!/usr/bin/env python3
"""Prints recipe_sqlite.jsonl. databases.py makes the files that are read here."""
import pathlib
import random

from recipes import TEXTS, call

FILES = pathlib.Path(__file__).parents[2] / "crates/core/tests/files/battle.net"
random.seed(1)

SQL = [text.split("|", 1)[1] for text in TEXTS if text.startswith("SQLITE:")]
assert SQL
for query in SQL + [
    "select a from b where c=1", "SELECT a FROM b WHERE c = -1.5;", "SELECT a FROM b WHERE c = 'it''s' ; ", "SELECT\ta\nFROM b WHERE c='x;y'", "SELECT a FROM b WHERE c = ''",
    "SELECT a, b FROM c WHERE d = 1", "SELECT * FROM a WHERE b = 1", "SELECT a FROM b", "SELECT a FROM b WHERE c = d", "SELECT a FROM b WHERE c = 1 OR 1 = 1", "SELECT a FROM b WHERE c = 'x' OR '1' = '1'",
    "SELECT a FROM b WHERE c = 1.", "SELECT a FROM b WHERE c = +1", "SELECT a FROM b WHERE c = 'x", "SELECT a FROM b WHERE c = 'x''", "SELECT ä FROM b WHERE c = 1", "SELECT a FROM b WHERE c = 'ü 日本\n'",
    "SELECTa FROM b WHERE c = 1", "SELECT a FROM b WHERE c = 1;;", " SELECT a_1 FROM _b WHERE c = 007 ", "DELETE FROM a", "", "SELECT a FROM b WHERE c\u00a0= 1", "SELECT a FROM b WHERE c = ١",
]:
    call("PortParseQuery", query)

for sql in [
    "CREATE TABLE a (b)", "CREATE TABLE a (b INTEGER PRIMARY KEY, c TEXT)", "CREATE TABLE a (b INT PRIMARY KEY)", "CREATE TABLE a (b integer primary\n key autoincrement)", "CREATE TABLE a (b INTEGER, PRIMARY KEY (b))",
    "CREATE TABLE a (b DECIMAL(10, 5), c DEFAULT 'x,y', d CHECK (d IN (1, 2)))", 'CREATE TABLE a ("b c" TEXT, `d``` INT, [e f] REAL)', 'CREATE TABLE a ("b TEXT)', "CREATE TABLE a", "CREATE TABLE a ()", ")(", "()",
    "CREATE TABLE a (UNIQUE (b))", "CREATE TABLE a (b, FOREIGN KEY (b) REFERENCES c (d), constraint x check (1))", "CREATE TABLE a (b) WITHOUT ROWID", "CREATE TABLE a (b) without rowid", "CREATE TABLE a (b)  STRICT",
    "CREATE TABLE a (\n  b\tTEXT NOT NULL,\r\n  c -- comment, here\n INT\n)", "CREATE TABLE a (b NOTE, c ASX, d TEXT AS (b), e UNSIGNED BIG INT)", "CREATE TABLE a (ü TEXT, b 日本)", "CREATE TABLE a (b 'x)y')", "CREATE TABLE a (b), c)",
]:
    call("PortParseColumns", sql)
    call("PortSplitDefs", sql)
for definition in ['"a b" INT', '"a', "[a]b", "`a`", "a", "a\tb", "a\r\nb c", "", "''", "[a", '""x', "ü b", "a\x0bb c"]:
    call("PortSplitIdent", definition)
for declared in ["INT", "integer", "POINT", "FLOATING POINT", "CHARINT", "VARCHAR(5)", "CLOB", "TEXT", "BLOB", "", " ", "REAL", "FLOAT", "DOUBLE PRECISION", "NUMERIC", "DECIMAL(10,5)", "BOOLEAN", "STRING", "ınt"]:
    call("PortAffinityOf", declared)

for number in ["", "00", "7f", "80", "8100", "ff7f", "ffffffff7f", "8180808080808000", "818080808080808000", "ffffffffffffffffff", "ffffffffffffffff", "ffffffffffffffff00", "0102"]:
    call("PortVarint", number)
for row in [
    "", "01", "00", "0200", "0201ff", "02017f", "0202ffff", "0203ff0000", "0204800000ff", "0205800000000001", "02067fffffffffffffff", "0207" + "3ff8000000000000", "0207" + "7ff0000000000000", "0207" + "fff0000000000000",
    "0207" + "7ff8000000000000", "0207" + "8000000000000000", "0207" + "412e848000000000", "0207" + "40f86a0000000000", "0207" + "3f1a36e2eb1c432d", "0207" + "3f1a36e2eb1c432c", "0207" + "0000000000000001",
    "0207" + "7fefffffffffffff", "0207" + "c1678c29dcd6e9ba", "0207ff", "0208", "0209", "020a", "020b", "020c", "020d", "020e61", "020f61", "020fff", "0213e697a5", "021161c3", "0401080f61", "0301080f61", "050161", "0301ff61", "0381", "0283ff", "020f6162", "8002", "ff",
    "0bffffffffffffffffff", "0a8080808080808080", "03" + "8f7f" + "61" * 5,
]:
    call("PortDecodeRecord", row)

# Databases

QUERIES = {
    "CachedData.db": SQL[0].replace("%BuiltInUserId%", "81000001"),
    "large.db": "SELECT name FROM names WHERE id = 99",
    "kinds.db": "SELECT key FROM kinds WHERE [real] = 1.5".replace("[real]", "real"),
}
ACCOUNTS = [SQL[0].replace("%BuiltInUserId%", number) for number in ["81000001", "81000002", "81000003", "81000004", "81000005", "81000009", "", "0", "x", "81000001.0", "%BuiltInUserId%"]]
COLUMNS = ["the_id", "key", "real", "number", "data", "plain", "small", "later", "rowid", "KEY"]


def read(database, query, *endings, damage=""):
    files = [f"a.db{ending}=@battle.net/{database}{ending}{damage}" for ending in ("", *endings)]
    call("PortQueryScalar", files, "{root}/a.db", query)


for query in ACCOUNTS:
    for database in ["CachedData.db", "large.db", "utf16.db"]:
        read(database, query)
    read("wal_waiting.db", query, "-wal")
    read("wal_waiting.db", query)
    read("wal_written_back.db", query, "-wal")
    read("wal_empty.db", query, "-wal")
    read("journal_waiting.db", query, "-journal")
    read("journal_waiting.db", query)
    read("journal_done.db", query, "-journal")
read("CachedData.db", QUERIES["CachedData.db"], "")
for sidecar in ["-wal", "-journal"]:
    for content in ["", "x", "x" * 100]:
        for database in ["wal_empty.db", "journal_done.db"]:
            call("PortQueryScalar", [f"a.db=@battle.net/{database}", f"a.db{sidecar}={content}"], "{root}/a.db", ACCOUNTS[0])
for at in [0, 3, 8, 9, 10, 16, 23, 24, 40, 47, 48]:
    call("PortQueryScalar", ["a.db=@battle.net/wal_empty.db", f"a.db-wal=@battle.net/wal_waiting.db-wal|set:{at}:aa"], "{root}/a.db", ACCOUNTS[0])
for length in [0, 31, 55, 56, 57]:
    call("PortQueryScalar", ["a.db=@battle.net/wal_empty.db", f"a.db-wal=@battle.net/wal_waiting.db-wal|cut:{length}"], "{root}/a.db", ACCOUNTS[0])
for length in [0, 7, 8, 27, 28]:
    call("PortQueryScalar", ["a.db=@battle.net/journal_done.db", f"a.db-journal=@battle.net/journal_waiting.db-journal|cut:{length}"], "{root}/a.db", ACCOUNTS[0])

for number in [-6, -5, 0, 3, 99, 100, 897, 900, 1500, 1503, 4497, *range(100460, 100470), *range(100970, 100980), 105000]:
    read("large.db", f"SELECT name FROM names WHERE id = {number}")
    read("large.db", f"SELECT note FROM names WHERE id = '{number}'")
for name in ["Name0", "Name1499", "Name400", "Long5000", "Negative", "none"]:
    read("large.db", f"SELECT id FROM names WHERE name = '{name}'")
read("large.db", "SELECT id FROM names WHERE note = 'xxx'")
for column in COLUMNS:
    for value in ["1", "2", "'2'", "5", "'5'", "5.5", "'5.5'", "'it''s'", "1.5", "'1.5'", "2.25", "9", "'nine'", "'word'", "'text'", "'ü 日本'", "''", "-128", "9223372036854775807", "1e3", "'1e21'", "'1e300'", "'new'", "'set'", "0.0000001", "'x1'"]:
        read("kinds.db", f"SELECT key FROM kinds WHERE {column} = {value}")
for column in COLUMNS:
    for value in ["one", "2", "it''s", "5", "ü 日本", "two\nlines", "", "nine"]:
        read("kinds.db", f"SELECT {column} FROM kinds WHERE key = '{value}'")
for table in ["Kinds", "no_rowid", "empty", "seen", "by_real", "none", "sqlite_master", "sqlite_schema"]:
    for column in ["a", "k", "key"]:
        read("kinds.db", f"SELECT {column} FROM {table} WHERE {column} = 1")
call("PortQueryScalar", [], "{root}/a.db", ACCOUNTS[0])
call("PortQueryScalar", [], "{root}/none/a.db", ACCOUNTS[0])
call("PortQueryScalar", ["a.db="], "{root}/a.db", ACCOUNTS[0])
call("PortQueryScalar", ["a.db=" + "x" * 200], "{root}/a.db", ACCOUNTS[0])
call("PortQueryScalar", ["a.db=@battle.net/CachedData.db"], "{root}/a.db", "SELECT")

# Damaged files

for database, query in QUERIES.items():
    data = (FILES / database).read_bytes()
    lengths = [0, 1, 99, 100, 101, 511, 512, 513, 1023, 1024, len(data) // 2, len(data) - 1024, len(data) - 1]
    for length in lengths:
        read(database, query, damage=f"|cut:{length}")
        read(database, query, damage=f"|cut:{length // 512 * 512}")
    for at in [16, 17, 18, 19, 20, 21]:
        for value in ["00", "01", "02", "03", "04", "20", "21", "ff"]:
            read(database, query, damage=f"|set:{at}:{value}")
    # Places with something in them, so that most of the changes matter.
    used = [at for at in range(100, len(data)) if data[at]]
    for _ in range(250):
        at = random.choice(used)
        value = random.choice([0, 1, 5, 13, 127, 128, 129, 255, data[at] ^ 1, random.randrange(256)])
        read(database, query, damage=f"|set:{at}:{value:02x}")

# Pages that point to themselves would never end.
large = (FILES / "large.db").read_bytes()
for number in range(2, len(large) // 512 + 1):
    start = (number - 1) * 512
    itself = f"{number:08x}"
    if large[start] == 5:
        read("large.db", "SELECT name FROM names WHERE id = 1", damage=f"|set:{start + 8}:{itself}")
    elif large[start + 4 : start + 504] == b"x" * 500 and any(large[start : start + 4]):
        read("large.db", "SELECT note FROM names WHERE id = 105000", damage=f"|set:{start}:{itself}")
