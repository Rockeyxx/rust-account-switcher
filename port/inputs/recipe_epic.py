#!/usr/bin/env python3
"""Prints the inputs of recipe_epic.jsonl."""
import base64

from recipes import FOLDERS, LAUNCHER, RECIPES, call, dumps, path, recipe

EPIC = RECIPES["Epic Games"]
TARGET = EPIC["Extras"]["CredentialSession"]["Target"]
PLAIN = TARGET.split("=", 1)[1]
AUTH = path("%LocalAppData%/com.epicgames.eglv2/auth/")
BROWSER = path("%LocalAppData%/com.epicgames.eglv2/EBWebView/")
IDS = {"a": "0123456789abcdef0123456789abcdef", "b": "abcdef0123456789abcdef0123456789"}
ID_FILE = "access-token-prod.dpapi"


def example(session={}, **changes):
    extras = {"CredentialSession": EPIC["Extras"]["CredentialSession"] | session, "CachePaths": EPIC["Extras"]["CachePaths"]}
    return recipe("Epic Games", **{"Extras": extras, **changes})


def login(who, token=True):
    prod = {"account_info": {"display_name": f"Player {who}"}} | ({"encrypted_tokens": {"data": f"token of {who}"}} if token else {})
    return {ID_FILE: dumps({"account_id": IDS[who]}), "auth.json": dumps({"prod": prod}), "refresh-token-prod.dpapi": f"refresh token of {who}"}


def live(files):
    return [f"{AUTH}{name}={text}" for name, text in files.items()]


def credential(who="a", target=TARGET, persist=2, secret=None):
    return f"{target}|user {who}|alias|comment|{persist}|{secret or 'secret of ' + who}"


def saved(who, files=None, with_credential=True, **changes):
    found = {"version": 1 if with_credential else 2, "uniqueId": IDS[who], "authFiles": files or login(who)}
    if with_credential:
        target, user, alias, comment, persist, secret = credential(who).split("|")
        found["credential"] = {"targetName": target, "userName": user, "targetAlias": alias, "comment": comment, "persist": int(persist), "blob": secret}
    for name, value in changes.items():
        part = found["credential"] if name in ("targetName", "persist", "blob") else found
        part[name] = value
    encode = lambda text: base64.b64encode(text.encode()).decode()
    if found.get("credential") and "blob" in found["credential"]:
        found["credential"]["blob"] = encode(found["credential"]["blob"])
    if isinstance(found.get("authFiles"), dict):
        found["authFiles"] = {name: encode(text) for name, text in found["authFiles"].items()}
    return dumps({name: value for name, value in found.items() if value is not None})


# What the recipe says

FILE = "%LocalAppData%\\com.epicgames.eglv2\\auth\\"
for changes in [
    {}, {"session": {"Target": ""}}, {"session": {"Target": " " + TARGET + " "}}, {"session": {"SnapshotFile": ""}}, {"session": {"SnapshotFile": "a/b"}}, {"session": {"JSONFiles": ["..", "a"]}}, {"session": {"JSONFiles": []}},
    {"session": {"FallbackTokenSelector": ""}}, {"session": {"FallbackTokenSelector": " auth.json:: a.b "}}, {"session": {"FallbackTokenSelector": "auth.json"}}, {"session": {"FallbackTokenSelector": "auth.json:: "}}, {"session": {"FallbackTokenSelector": "a/b::c"}}, {"session": {"FallbackTokenSelector": "a::b::c"}},
    {"LoginFiles": {}}, {"LoginFiles": {"%AppData%\\a": "a", "%AppData%\\b": "b"}}, {"LoginFiles": {"%AppData%\\a*": "a"}}, {"LoginFiles": {"REG:HKCU\\a:b": "a"}}, {"LoginFiles": {"JSON_SELECT::%AppData%\\a::b": "a"}}, {"LoginFiles": {"%AppData%\\a": "a"}},
    {"UniqueIdMethod": "JSON_SELECT"}, {"UniqueIdMethod": "dpapi_json_select"}, {"UniqueIdFile": ""}, {"UniqueIdFile": f"{FILE}a::b"}, {"UniqueIdFile": f"JSON_SELECT::{FILE}a"}, {"UniqueIdFile": f"JSON_SELECT::{FILE}a:: "}, {"UniqueIdFile": f"JSON_SELECT_FIRST::{FILE}a::b"},
    {"UniqueIdFile": f"JSON_SELECT::{FILE}b\\a::b"}, {"UniqueIdFile": f"JSON_SELECT::{FILE.upper().replace('%LOCALAPPDATA%', '%LocalAppData%')}A::b"}, {"Extras": {}},
]:
    call("PortCredentialSession", "Epic Games", example(**changes), [], FOLDERS, LAUNCHER)

# Names and sizes

for name in ["", ".", "..", "a", "a.b", "a/b", "a\\b", "C:", "a.", "a ", " a", "a\tb", "a\x7f", "con", "CON.txt", "Con.a.b", "console", "nul", "prn", "aux", "conin$", "CONOUT$.x", "com1", "COM0", "com9.dpapi", "com10", "lpt5", "lpt", "a*", "a?", 'a"', "a|b", "<a>", "x" * 255, "x" * 256, "ü" * 255, "😀" * 127, "😀" * 128, "con .txt", "com¹"]:
    call("PortValidCredentialSessionFileName", name)
for id_ in ["", " ", "a", " a ", "a b", "a\tb", "a\u00a0b", "x" * 128, "x" * 129, "ü" * 64, "ü" * 65, "a\x00b"]:
    call("PortValidateCredentialSessionAccountID", id_)
MIB = 1 << 20
for files in [{}, {"a": "b"}, {"a": "b", "A": "c"}, {"a/b": ""}, {"": "x"}, {str(n): "" for n in range(128)}, {str(n): "" for n in range(129)}, {"a": f"size:{4 * MIB}"}, {"a": f"size:{4 * MIB + 1}"}, {str(n): f"size:{4 * MIB}" for n in range(4)}, {str(n): f"size:{4 * MIB}" for n in range(4)} | {"b": "x"}]:
    call("PortCheckSessionFiles", files)

# Only on Windows: whole logins

ONE = example()
A, B = login("a"), login("b")
BROWSERS = [BROWSER + "Default/Cookies=cookies of a", BROWSER + "Local State=state of a"]


def save(files, credentials, id_=IDS["a"], one=ONE):
    call("PortSaveSession", "Epic Games", one, live(files), FOLDERS, LAUNCHER, credentials, id_)


save(A, [credential()])
save(A, [credential(target=PLAIN)])
save(A, [credential(target=PLAIN, secret="plain"), credential(secret="older")])
save(A, [])
save(login("a", token=False), [credential()])
save(login("a", token=False), [])
save(A, [], one=example({"FallbackTokenSelector": ""}))
save(A, [credential()], id_=IDS["b"])
save(A, [credential()], id_=" " + IDS["a"].upper() + " ")
save(A, [credential(persist=1)])
save(A, [credential(persist=3)])
save(A, [credential(secret="x" * 2560)])
save({}, [credential()])
save({}, [])
save({name: text for name, text in A.items() if name != ID_FILE}, [credential()])
save({name: text for name, text in A.items() if name != "auth.json"}, [credential()])
save(A | {"auth.json": "{"}, [credential()])
save(A | {"auth.json": "\ufeff" + A["auth.json"]}, [])
save(A | {ID_FILE: "x"}, [credential()])
save(A | {ID_FILE: "{}"}, [credential()])
save(A | {ID_FILE: dumps({"account_id": "a b"})}, [credential()])
save(A | {"other.txt": "other", "empty": ""}, [credential()])
call("PortSaveSession", "Epic Games", ONE, live(A) + [AUTH + "folder/"], FOLDERS, LAUNCHER, [credential()], IDS["a"])


def restore(text, id_=IDS["b"], files=live(A) + BROWSERS, credentials=(credential(),)):
    call("PortRestoreSession", "Epic Games", ONE, files, FOLDERS, LAUNCHER, credentials, text, id_)


restore(saved("b"))
restore(saved("b"), files=[])
restore(saved("b"), files=live(A))
restore(saved("b"), credentials=[])
restore(saved("b"), credentials=[credential(target=PLAIN), credential()])
restore(saved("b"), files=live(A | {"only-of-a.txt": "x"}) + BROWSERS)
restore(saved("b", with_credential=False))
restore(saved("b", files=login("b", token=False), with_credential=False))
restore(saved("b", files=login("b", token=False)))
restore(saved("b", targetName=PLAIN))
restore(saved("b", targetName="other"))
restore(saved("b", persist=0))
restore(saved("b", persist=4))
restore(saved("b", blob=""))
restore(saved("b", blob="x" * 2561))
restore(saved("b", version=2))
restore(saved("b", version=3))
restore(saved("b", version=None))
restore(saved("b", credential=None))
restore(saved("b", uniqueId=IDS["a"]))
restore(saved("b", uniqueId=IDS["b"].upper()))
restore(saved("b"), id_=IDS["a"])
restore(saved("b"), id_="")
restore(saved("b"), id_=" " + IDS["b"].upper() + " ")
restore(saved("b", files=A))
restore(saved("b", authFiles=None))
restore(saved("b", files=B | {"a/b": "x"}))
restore(saved("b", files=B | {"..": "x"}))
restore(saved("b", files=B | {"AUTH.json": "x"}))
restore(saved("b", files=B | {"auth.json": "{"}))
restore(saved("b", files={name: text for name, text in B.items() if name != ID_FILE}))
restore(saved("b", files=B | {"more": "x"}))
restore("")
restore("x")
restore("[]")
restore(dumps({"version": 1, "uniqueId": IDS["b"], "authFiles": {"a": "?"}}))
restore(saved("b"), files=live(A) + [AUTH + "folder/"])
restore(saved("b"), files=live(A) + [BROWSER.rstrip("/") + "=a file"])

for files, credentials in [(live(A) + BROWSERS, [credential()]), (live(A), [credential(target=PLAIN)]), ([], []), (BROWSERS, []), (live(A) + [AUTH + "folder/"], [credential()])]:
    call("PortClearSession", "Epic Games", ONE, files, FOLDERS, LAUNCHER, credentials)
