#!/usr/bin/env python3
"""Prints import_index.jsonl."""
import json


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


TIME = "2026-01-01T00:00:00Z"
new = json.dumps({"ids": {"player-1": "Nova", "player-2": "Größe ゲーム 😀"}, "lastused": {"player-1": TIME},
                  "tags": {"t": {"name": "Main", "color": "#fff"}}, "accountTags": {"player-1": ["t"]}}, indent=2, ensure_ascii=False)
old = json.dumps({"first@example.com": "First#1234", "second@example.com": "Second \"x\" \\ /"})
lists = [
    new, old, "\ufeff" + old, "\ufeff" + new, old.replace("{", "{\r\n  "), "", " ", "{}", "\ufeff{}", "null", "[]", "1", '"x"', "{", old[:-1], old + "x", old + "\n", old + old,
    '{"ids":{"a":"Player"}}', '{"ids":{}}', '{"ids":null}', '{"ids":null,"lastused":null}', '{"ids":42}', '{"ids":[]}', '{"ids":{"a":1}}', '{"ids":{"a":null}}', '{"ids":"Player"}',
    '{"ids":"Player","b":"Other"}', '{"ids":"Player","b":null}', '{"ids":{"a":"Player"},"b":"Other"}', '{"ids":{"a":"Player"},"futureField":true}', '{"ids":{"a":"Player"},"futureField":[1.5,{"x":null}]}',
    '{"lastused":{"a":"x"}}', '{"lastused":"x"}', '{"ids":{"a":"Player"},"lastused":5}', '{"ids":{"a":"Player"},"lastused":{"a":5}}', '{"ids":{"a":"Player"},"lastused":{"a":null}}',
    '{"ids":{"a":"Player"},"lastused":"x"}', '{"a":"Player","b":null}', '{"a":"Player","unknown":{}}', '{"a":""}', '{"":"Player"}', '{"a":"\\u00e4\\ud83d\\ude00\\u0000"}', '{"a":"x","a":"y"}', "{'a':'x'}", '{"a":"x",}',
]
for text in lists:
    call("PortReadFile", text)
    for folder in ["BattleNet", "Riot Games"]:
        files = {"LoginCache/BattleNet/ids.json": text}
        call("PortReadIdsFile", files, folder)
        call("PortReadIDs", files, folder)
call("PortReadIdsFile", {"LoginCache/BattleNet/ids.json/": ""}, "BattleNet")
call("PortReadIDs", {"LoginCache/BattleNet/ids.json/": ""}, "BattleNet")
for text in ['["player-2","player-1"]', "[]", "null", "{}", "", "x", '["a",1]', '["a",null]', '["a"', "\ufeff[\"a\"]", '["a"] ', '["a"]x', '[["a"]]', '"a"', '["😀","\\u00e4"]']:
    call("PortReadOrder", {"LoginCache/BattleNet/order.json": text}, "BattleNet")
call("PortReadOrder", {}, "BattleNet")
call("PortReadOrder", {"LoginCache/BattleNet/order.json/": ""}, "BattleNet")

for function in ["PortLoginCacheDir", "PortLoginCacheRoot", "PortIdsPath", "PortOrderPath"]:
    for root in ["C:\\Users\\test\\AppData\\Roaming\\TcNo Account Switcher", "/home/test/TcNo Account Switcher/"]:
        for key in ["BattleNet", "Riot Games", "Arena Breakout: Infinite", "", " ", "..", "a/b", "CON", "Epic Games (Legacy)", "x."]:
            call(function, root, key)
names = ["", ".", "..", "../outside", "..\\outside", "C:\\outside", "account.", "account ", "NUL", "CON.txt", "a\0b", "a:b", "a\tb", "Player#1234", "player@example.com", "Player 🎮",
         "Nova", " Nova", "Größe", "x" * 250, "a|b", "a?b", "_"]
for name in names:
    call("PortSafeLegacyAccountName", name)
    call("PortAccountCacheDir", {}, "BattleNet", name)
BATTLE = "LoginCache/BattleNet/"
for files in [{BATTLE + "Player#1234/email.json": "x"}, {BATTLE + "Player_1234/email.json": "x"}, {BATTLE + "Player#1234/": "", BATTLE + "Player_1234/": ""},
              {BATTLE + "Player#1234": "a file"}, {BATTLE + "Player#1234/": "", BATTLE + "Player_1234": "a file"}, {"LoginCache/Other/Player#1234/": ""}]:
    call("PortAccountCacheDir", files, "BattleNet", "Player#1234")
