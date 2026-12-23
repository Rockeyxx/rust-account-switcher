#!/usr/bin/env python3
"""Prints the inputs of recipe_riot.jsonl."""
from recipes import FOLDERS, call, dumps

ID = "0000000a-0000-5000-8000-00000000000a"

for text in [
    "Riot Client:1234:50001:secret:https", " Riot Client : 1234 : 50001 : secret : HTTPS \n", "a:b:1:c:https:more", "a:b:65535:c:https", "a:b:+80:c:https",
    "", ":", "a:b:c:d", "a:b:c:d:https", "a:b:0:d:https", "a:b:65536:d:https", "a:b:-1:d:https", "a:b:1.5:d:https", "a:b::d:https", "a:b:1::https", "a:b:1: :https", "a:b:1:c:", "a:b:1:c:ftp", 'a:b:1:c:"x"', "a:b:1:c:https\n:d",
]:
    call("PortParseRiotLockfile", text)

LOCKFILE = "%LocalAppData%\\Riot Games\\Riot Client\\Config\\lockfile"
CALL = f"RIOT_CLIENT_API::{LOCKFILE}::/chat/v1/me::icon"
RUNS = ["Users/test/AppData/Local/Riot Games/Riot Client/Config/lockfile=Riot Client:1:{port}:secret:https"]
ME = dumps({"puuid": ID, "icon": 29, "name": " name ", "none": "", "null": None, "more": {"a": "b"}, "list": [1], "yes": True, "half": 1.5})


def ask(text=CALL, id_=ID, files=RUNS, status=200, answer=ME):
    call("PortRiotClientValue", files, FOLDERS, text, id_, status, answer)


ask()
for id_ in ["", " ", f" {ID.upper()} ", ID.replace("a", "b")]:
    ask(id_=id_)
ask(files=[])
ask(files=[RUNS[0].replace(":https", "")])
for status in [201, 401, 404, 500]:
    ask(status=status)
for answer in ["", "{", "[]", "{}", '"x"', dumps({"icon": 1}), dumps({"puuid": ID}), "\ufeff" + ME, ME + "x"]:
    ask(answer=answer)
    ask(answer=answer, id_="")
for path in ["name", "none", "null", "more", "more.a", "list", "list.0", "yes", "half", "puuid", "missing"]:
    ask(CALL.replace("icon", path))
for address in ["chat/v1/me", "//chat/v1/me", "/chat/v1/me?a=b", " /chat ", "/"]:
    ask(CALL.replace("/chat/v1/me", address))
for text in [
    f"  {CALL}  ", CALL + "|replace(2,x)", CALL.replace("icon", "name") + "|toUpper()|replace(A,b)", CALL + "|unknown", CALL + "|replaceAll(9,)", "RIOT_CLIENT_API::", "RIOT_CLIENT_API::a", "RIOT_CLIENT_API::a::b", "RIOT_CLIENT_API::::/a::b", "RIOT_CLIENT_API::a:: ::b", "RIOT_CLIENT_API::a::b:: ", f"RIOT_CLIENT_API::{LOCKFILE}::/a::b::c", "RIOT_CLIENT_API::%None%\\lockfile::/a::b",
]:
    ask(text)

for text in ["RIOT_CLIENT_API::", " RIOT_CLIENT_API::a::b::c ", CALL, CALL.lower(), "RIOT_CLIENT_API:", "a" + CALL, "\tRIOT_CLIENT_API::a"]:
    call("PortIsRiotClientAPI", text)
