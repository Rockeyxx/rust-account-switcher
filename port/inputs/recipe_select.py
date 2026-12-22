#!/usr/bin/env python3
"""Prints the inputs of recipe_select.jsonl."""
import base64

from recipes import TEXTS, VARIABLES, call, dumps
from token_of_riot import TOKEN, token

ACTIONS = ["JSON_SELECT", "JSON_SELECT_FIRST", "JSON_SELECT_LAST", "JSON_EMPTY_VALUE", "YAML_SELECT"]
REFERENCES = [
    "", "JSON_SELECT", "JSON_SELECT::", "JSON_SELECT::a", "JSON_SELECT::a::", "JSON_SELECT::::b", "JSON_SELECT::a::b", " JSON_SELECT :: a :: b ",
    "JSON_SELECT::a::b::c", "json_select::a::b", "JSON_SELECT_FIRST::a::b", "JSON_SELECT_FIRST,::a::b", "JSON_SELECT_FIRST;,::a::b",
    "JSON_SELECT_LAST|::a::b", "JSON_SELECT_LAST, ::a::b", "JSON_SELECT_FIRSTa::b", "JSON_SELECT_OTHER::a::b", "JSON_SELECT,::a::b",
    "JSON_EMPTY_VALUE::a::b", "YAML_SELECT::a::b", "YAML_SELECT::a::b|replaceAll(x,y)", "YAML_SELECT::a::b |x|jwtClaim(sub)", "YAML_SELECT::a::",
    "YAML_SELECT:: ::b", "YAML_SELECT::a::|jwtClaim(sub)", "YAML_SELECT a::b", " YAML_SELECT::Ü*.yaml::a.b-c.0 ", "REG:HKCU\\a:b", "reg: HKCU\\a:b ", "ReG:", "REG", "ſeg:a",
]
for text in dict.fromkeys([*TEXTS, *REFERENCES]):
    marked = text.lstrip().upper().startswith(("JSON", "YAML", "REG", "ſ"))
    if marked or text in REFERENCES:
        for check in ["StripREG", "IsREG", "IsJSONSelectFirst", "IsJSONSelectLast", "IsJSONSelect", "IsJSONEmptyValue", "IsYAMLSelect",
                      "ParseJSONSelectPlain", "ParseYAMLSelect", "ParseDescriptorJSONQuery"]:
            call("Port" + check, text)
        for action in ACTIONS:
            call("PortParseJSONPathAction", action, text)
            call("PortParseJSONSelectWithDelimiter", action, text)
            call("PortParseJSONSelect", action, text)
    if "%" in text or "\\" in text:
        call("PortExpandPlatformPath", VARIABLES, text, "C:\\Games\\Launcher", "id-1", "name", "big")
for text in ["", "a", "%Platform_Folder%", "%UniqueId%/%FileName%/%LARGEST%", "%Desktop%\\..\\x", "%AppData%\\x"]:
    call("PortExpandPlatformPath", {}, text, "", "", "", "")
    call("PortExpandPlatformPath", {"USERPROFILE": "/home/test"}, text, "/games", "id", "", "")

# Values in JSON

BATTLE_NET = dumps({"Client": {"SavedAccountNames": "grizzly@example.com, jellyfish@example.com ,coyote@example.com", "Version": 5, "GaClientId": "1.2"}, "Games": {"s1": {}}})
VALUES = dumps({
    "text": " Grizzly ", "empty": "", "blank": "  ", "null": None, "yes": True, "no": False, "int": 42, "big": 12345678901234567890, "neg": -7,
    "float": 1.50, "list": ["a", " b ", 3], "none": [], "numbers": [1, 2], "lists": [["x"]], "map": {"a": 1}, "a.b": "dot", "ü": "ä\u2028",
    "deep": {"list": [{"id": "1", "name": "one"}, {"id": "2", "name": "two"}]}, "one": "a", "commas": ",,", "tab\t": "q\"\\/\n",
})
ESCAPED = r'{"a":"\u00fc \ud83d\ude00 \" \\ \/ \n","\u0061b":"key","half":"\ud83d x","e":1e3,"E":1.5E-2,"zero":-0,"long":0.1000,"dup":1,"dup":2}'
BROKEN = ["", " ", "{", '{"text":"a"', '{"text":"a"} x', "nope", '"text"', "5", "[]", "[1,2]", '{"text":"a",}', "{'text':'a'}", '{"text":01}', '{"text":"a\tb"}', "null"]
PATHS = ["text", "empty", "blank", "null", "yes", "no", "int", "big", "neg", "float", "list", "none", "numbers", "lists", "map", "a\\.b", "a.b", "ü", "list.0", "list.1",
         "list.2", "list.3", "list.#", "deep.list.0.name", "deep.list.#.name", 'deep.list.#(id="2").name', "deep.*", "m?p.a", "missing", "text.x", "", "one", "commas", "0", "map.a", "@this", "#"]
for path in PATHS:
    call("PortGJSON", VALUES, path)
    for action in ["JSON_SELECT::a::", "JSON_SELECT_FIRST::a::", "JSON_SELECT_LAST,::a::"]:
        call("PortSelectValue", action + path, VALUES)
for path in ["a", "ab", "half", "e", "E", "zero", "long", "dup"]:
    call("PortGJSON", ESCAPED, path)
    call("PortSelectValue", f"JSON_SELECT::a::{path}", ESCAPED)
for data in [*BROKEN, "\ufeff" + VALUES, VALUES.replace(", ", ",\r\n  "), "\ufeff\ufeff" + VALUES, "// comment\n" + VALUES]:
    call("PortSelectValue", "JSON_SELECT::a::text", data)
    call("PortGJSON", data, "text")
    call("PortGJSON", data, "1")
for action in ["JSON_SELECT", "JSON_SELECT_FIRST,", "JSON_SELECT_FIRST", "JSON_SELECT_LAST,", "JSON_SELECT_FIRST@", "JSON_SELECT_LAST;"]:
    call("PortSelectValue", action + "::a::Client.SavedAccountNames", BATTLE_NET)
for reference in REFERENCES:
    call("PortSelectValue", reference, '{"b":"x,y"}')

# Writing a value

for data, path in [
    (BATTLE_NET, "Client.SavedAccountNames"), (BATTLE_NET, "Client.Version"), (BATTLE_NET, "Client.New"), (BATTLE_NET, "Games.s1.x"), (BATTLE_NET, "Other"),
    (BATTLE_NET, "Other.a.b"), (BATTLE_NET, "Client"), (BATTLE_NET.replace(", \"", ",\r\n    \""), "Client.SavedAccountNames"), ("{}", "Client.SavedAccountNames"),
    ('{\n  "a": 1\n}\n', "a"), ('{"a":[1,2,3]}', "a.1"), ('{"a":[{"b":1},{"b":2}]}', "a.1.b"), ('{"a":"b"}\r\n', "a"),
    ('{"ü":{"日本":"x"}}', "ü.日本"), ('{"a":{"a":{"a":1}}}', "a.a.a"), ('{"b":"a","a":"b"}', "a"),
]:
    for raw in ['"grizzly@example.com"', '""', "5"]:
        call("PortSJSON", data, path, raw)

# Login tokens

for claim in ["sub", " sub ", "", "acct.game_name", "{acct.game_name}#{acct.tag_line}", "x{sub}y", "{sub", "sub}", "{}", "{missing}#{sub}", "{sub}{sub}", "acct", "list", "list.0", "null", "yes", "n", "empty", "ünï"]:
    call("PortJwtClaim", TOKEN, claim)
    call("PortJwtClaimString", dumps({"sub": " s ", "acct": {"game_name": "G"}, "list": [1], "null": None, "n": 1.0, "ünï": "ü"}), claim)
body = TOKEN.split(".")[1]
for text in [TOKEN, f" {TOKEN}\n", f"a.{body}", f".{body}.", f"{body}", "a..b", "a.", f"a.{body}==.b", f"a.{body}=x.b", f"a.{body[:20]}\n{body[20:]}.b", f"a.{body[:-1]}.b", "a.e30.b", "a.e31.b",
             "a.e3=0.b", "a.bm9wZQ.b", "a.NQ.b", "a." + base64.b64encode('{"a":"ÿÿÿ??>>"}'.encode()).decode() + ".b", token({"a": "ÿ??>>~~"}), token([1]), "a.é.b"]:
    call("PortJwtPayload", text)
    call("PortJwtClaim", text, "sub")

# YAML files

RIOT = f"""psl:
    authorization:
        riot-client:
            id_token: "{TOKEN}"
            scope: 'openid ''x'''
rso-authenticator:
    tdid:
        name: "tdid"
        persist: true
        value: "abc=="
empty-map: {{}}
"""
UBISOFT = """version: 1.0
user:
  closebehavior: CloseBehavior_Minimize # comment
  language: en-US
  "quoted key": yes
misc:
  - a
  - b: 1
    c: ~
"""
for text in [
    RIOT, RIOT.replace("\n", "\r\n"), "\ufeff" + RIOT, RIOT[:120], RIOT[:-20], UBISOFT, UBISOFT.replace("\n", "\r\n"), "", " ", "---\n", "# only a comment\n", "a: 1\n---\nb: 2\n",
    "a: 1\n---\n{", "a: b: c", "a:\n\tb: 1", "a: 1\na: 2", "- 1\n- x\n", "text", "5", "null", "~", "a: [1, 2.5, x, true, null, 'y']", "1: a\ntrue: b\n1.5: c\n~: d", "a: {b: {c: d}}",
    "a: |\n  one\n  two\nb: >\n  one\n  two\n", "a: &x {b: 1}\nc: *x\nd:\n  <<: *x\n  e: 2\n", "a: *missing", "a: 0x1F\nb: 0o17\nc: -5\nd: +5\ne: .5\nf: 1e3\n",
    "a: yes\nb: no\nc: on\nd: True\ne: FALSE\nf: Null\n", "a: '2026-12-22'", "a: \"\\u00fc \\x41 \\n\"", "ü: 日本 <&>", "a: \"unclosed", "? a\n: b", "a: !!str 5\nb: !custom x\n", "%YAML 1.1\n---\na: 1", "a: 'x'  \n\n\n", "a:\n  - b\n -c",
]:
    call("PortReadYAMLAsJSON", text)

for files, name in [([], "{root}/a.json"), (["a.json={}"], "{root}/a.json"), (["a.json="], "{root}/a.json"), (["ü b.json=\ufeff{}\r\n"], "{root}/ü b.json")]:
    call("PortDescriptorJSONFile", files, name)

riot = [text for text in TEXTS if text.startswith("YAML_SELECT::")]
assert riot
OLD = RIOT.replace("abc==", "old")
for reference in riot:
    # The folder of the recipe does not matter here.
    file, path = reference.split("::", 2)[1:]
    here = "YAML_SELECT::{root}/Data/" + file.replace("\\", "/").rsplit("/", 1)[1] + "::" + path
    for files in [
        [f"Data/RiotGamesPrivateSettings.yaml={RIOT}"],
        [f"Data/RiotClientPrivateSettings.yaml={RIOT}", f"Data/RiotGamesPrivateSettings.yaml={OLD}"],
        [f"Data/RiotGamesPrivateSettings.yaml={OLD}", f"Data/RiotClientPrivateSettings.yaml={RIOT}"],
        ["Data/RiotClientPrivateSettings.yaml/", f"Data/RiotGamesPrivateSettings.yaml={RIOT}"],
        ["Data/RiotGamesPrivateSettings.yaml=a: 1"],
        ["Data/"],
        [],
    ]:
        call("PortSelectYAMLValue", files, here)
for pattern in ["*.yaml", "?.yaml", "[ab].yaml", "[a.yaml", "*/x.yaml", "b.yaml", "none*", "*.none"]:
    call("PortSelectYAMLValue", ["b.yaml=v: b", "a.yaml=v: a", "ä.yaml=v: ä", "c/x.yaml=v: x"], "YAML_SELECT::{root}/" + pattern + "::v")
for path in ["text", "blank", "none", "int", "float", "yes", "map", "list", "list.1", "missing", "text|replaceAll(z,y)", "text | substring(1)", "blank|replaceAll(z,y)", "text|unknown(1)", "text|substring(9)", "list.#", "text.x"]:
    call("PortSelectYAMLValue", ["a.yaml=" + "text: ' Grizzly '\nblank: '  '\nnone: ~\nint: 42\nfloat: 1.50\nyes: true\nmap: {b: 1, a: 2}\nlist: [x, y]\n"], "YAML_SELECT::{root}/a.yaml::" + path)
