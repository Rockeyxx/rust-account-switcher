#!/usr/bin/env python3
"""Prints the inputs of recipe_launcher_data.jsonl. caches.py makes the files that are read here."""
from recipes import RECIPES, call, dumps

# The files of each recipe, in the folders that it names


def patterns(launcher, field):
    extras = RECIPES[launcher]["Extras"]
    return ["{root}/" + text.replace("%LocalAppData%\\", "").replace("%Platform_Folder%\\", "").replace("\\", "/") for text in [extras[field], *extras.get(field + "Fallbacks", [])]]


EA = "Electronic Arts/EA Desktop"
OLD = EA + "/CEF/BrowserCache/EADesktop/Cache/Cache_Data/data_1"
NEW = EA + "/CEF/cef_1/EADesktop/Default/Cache/Cache_Data/data_2"
GRIZZLY, JELLYFISH = "1000000000001", "1000000000002"


def old(damage=""):
    return f"{OLD}=@ea_desktop/CEF/BrowserCache/EADesktop/Cache/Cache_Data/data_1{damage}"


def new(damage=""):
    return f"{NEW}=@ea_desktop/CEF/cef_1/EADesktop/Default/Cache/Cache_Data/data_2{damage}"


def user(player):
    return f"{EA}/user_{player}.ini=@ea_desktop/user_{player}.ini"


USERS = "{root}/" + RECIPES["EA Desktop"]["Extras"]["BuiltInUserId"].replace("%LocalAppData%\\", "").replace("\\", "/")
for files in [
    [], [old()], [new()], [old(), new()], [new(), old()], [old(), new(), user(GRIZZLY)], [old(), new(), user(JELLYFISH)], [new(), old(), user(JELLYFISH)], [user(GRIZZLY), user(JELLYFISH), new()], [user(JELLYFISH), user(GRIZZLY), new()],
    [f"{EA}/user_3.ini=user.userid=3", new(), old()], [f"{EA}/user_3.ini=user.userid=3", user(GRIZZLY), new()], [f"{EA}/user_3.ini=", new()], [f"{EA}/user_3.ini/", f"{NEW}/", old()], [new("|cut:8192"), old()], [new("|cut:0")],
    *([new(f"|cut:{end}"), user(player)] for end in [8300, 9216, 9500, 9700, 10240, 10500, 10700, 11264, 11500, 11700] for player in [GRIZZLY, JELLYFISH]),
]:
    for function, field in [("PortEAImageSource", "BuiltInProfileImageFile"), ("PortEASuggestedName", "BuiltInUsernameFile")]:
        first, *more = patterns("EA Desktop", field)
        call(function, files, first, USERS, more)
        call(function, files, more[0], USERS, [])
        call(function, files, " ", USERS, ["", first, first])
for files in [
    [user(GRIZZLY), user(JELLYFISH)], [user(JELLYFISH), user(GRIZZLY)], [], [f"{EA}/user_1.ini/"], [f"{EA}/user_1.ini=user.userid=\nUSER.USERID = 5\nuser.userid=6\nuser.userid=7"], [f"{EA}/user_1.ini=x\r\n  user.userid= 6 \r\n", f"{EA}/user_2.ini=user.userid=6\nuser.userid=8\n"],
    [f"{EA}/user_1.ini=xuser.userid=6", f"{EA}/user_2.ini=user.userid=ü"], [f"{EA}/user_1.ini=user.useri", f"{EA}/user_2.ini=üser.userid=1"],
]:
    for pattern in [USERS, "", f" {USERS} ", "{root}/none*"]:
        call("PortEaUserIDsByRecency", files, pattern)

NVIDIA = "NVIDIA Corporation/GeForceNOW/CefCache/Default/Cache/Cache_Data"
for files in [[], [f"{NVIDIA}/data_1=@geforce_now/data_1"], [f"{NVIDIA}/data_0=@geforce_now/data_0"], [f"{NVIDIA}/data_1=x", f"{NVIDIA}/data_0=@geforce_now/data_0"], [f"{NVIDIA}/data_0=@geforce_now/data_0|cut:80", f"{NVIDIA}/data_1=@geforce_now/data_1"]]:
    call("PortGeForceNowSuggestedName", files, *patterns("GeForce Now", "BuiltInUsernameFile"), [])
    call("PortGeForceNowSuggestedName", files, "", patterns("GeForce Now", "BuiltInUsernameFile"))

ROCKSTAR = "Rockstar Games/Social Club/Launcher/Renderer/Default/Cache/Cache_Data"
ONE, THREE = f"{ROCKSTAR}/data_1=@rockstar/data_1", f"{ROCKSTAR}/data_3=@rockstar/data_3"
for files in [[], [ONE], [THREE], [ONE, THREE], [THREE, ONE], [THREE + "|cut:8192", ONE], *([ONE + f"|cut:{end}"] for end in [8192, 8300, 8500, 8600, 8800, 9100, 9200, 9300])]:
    call("PortRockstarImageSource", files, *patterns("Rockstar", "BuiltInProfileImageFile"), [])
    call("PortRockstarSuggestedName", files, *patterns("Rockstar", "BuiltInUsernameFile"), [])

UBISOFT = "Ubisoft Game Launcher/cache/http2/Default"
CACHE, WORKER = f"{UBISOFT}/Cache/Cache_Data/data_2=@ubisoft/data_2", f"{UBISOFT}/Service Worker/CacheStorage/a/b/0a1b_0=@ubisoft/0a1b_0"
PATH = RECIPES["Ubisoft"]["Extras"]["BuiltInUsernameJSONPath"]
for files in [[], [CACHE], [WORKER], [CACHE, WORKER], [WORKER, CACHE], ["cache/http2/Default/Cache/Cache_Data/data_2=@ubisoft/data_2"], [CACHE + "|cut:9000"], [WORKER + "|cut:60", CACHE]]:
    first, *more = patterns("Ubisoft", "BuiltInUsernameFile")
    for path, match, value in [
        (PATH, "", ""), (PATH, "profileId", "00000001-0000-4000-8000-000000000000"), (PATH, " profileId ", " 00000002-0000-4000-8000-000000000000 "), (PATH, "profileId", "00000003-0000-4000-8000-000000000000"), (PATH, "profileId", "none"),
        (PATH, "profileId", ""), ("", "", ""), (" ", "profileId", "1"), ("profiles.0.nameOnPlatform", "", ""), ("profiles", "", ""), (PATH, "", "ignored"),
    ]:
        call("PortCachedJSONValue", files, first, more, path, match, value)

# Pieces of caches

for data in [
    "", "{", "{}", "{{}", '{"a":"x"}', 'x{"a":"x"', '{"a":" "}{"a":"y"}', '{"a":3}{"a":"y"}', '{"a":{"a":"in"}}{"a":"y"}', '{"b":{"a":"in"}}', '{b{"a":"y"}', '{"a":"x",}{"a":"y"}', "{\"a\":\"\\u00fc\\ud83d\\ude00\\\"\"}", '{"a":"\n"}{"a":"y"}',
    '{"a":"\\x"}{"a":"y"}', '{"a":01}{"a":"y"}', '{"a":"x","a":"y"}', '{"id":"1","a":"one"}{"id":"2","a":"two"}', '{"id":2,"a":"number"}{"id":"2","a":"two"}', '{"id":" 2","a":"space"}', '[{"id":"2","a":"two"}]', '{"id":"2"}{"id":"2","a":"two"}',
    '{"a":null}', '{"id":"2","a":true}', '{"a":-1.5e+3,"b":[1,{"a":[]}],"id":"2"} {"id":"2","a":"ü"}', '{"a":"x"\0}{"a":"y"}', '{"a.b":"dot","a":{"b":"deep"}}', "{" * 300 + '"a"', '{"a":' * 200 + '"x"' + "}" * 200,
]:
    for path in ["a", "a.b", "b.a", "none"]:
        call("PortParseCachedJSONValue", data, path, "", "")
        call("PortParseCachedJSONValue", data, path, "id", "2")

ANSWER = '{"data":{"me":{"id":"1","player":{"displayName":"One","avatar":{"large":{"path":"https://a.example.com/1.png"}}}}}}'
TWO = ANSWER.replace('"1"', '"2"').replace("One", "Two").replace("1.png", "2.png")
PIECES = [
    "", ANSWER, TWO + ANSWER, "x" + ANSWER + "\0\0" + TWO, ANSWER.replace("/", "\\/"), ANSWER.replace('"path"', '"other"') + TWO, ANSWER.replace("https://a.example.com/1.png", "") + TWO, ANSWER.replace("https:", "ftp:"), ANSWER.replace("https:", " HTTPS:"),
    ANSWER.replace("One", ""), ANSWER.replace("One", " "), ANSWER.replace('"displayName":"One"', '"nickname":"N"') + TWO, ANSWER.replace('"displayName":"One"', '"uniqueName":"one_1","nickname":"N"'), ANSWER.replace('"displayName":"One"', '"nickname":"N"'), ANSWER.replace('"displayName"', '"display"'),
    ANSWER.replace('"player":{', '"personas":[{"displayName":"P"}],"player":{'), ANSWER.replace('"player":{', '"other":{'), ANSWER.replace('"large"', '"small"'), ANSWER.replace('{"data":{"me":', '{"data":{"you":'), '"id":"1" "large" "path":"https://b.example.com/x.png"',
    '"large" "large" "path":"" "path":"https://b.example.com/x.png"', '"large""path":"https://b.example.com/x', '{"data":{"me":{"id":"1"}}}' + TWO, TWO + '{"data":{"me":{"id":"1"}}}', '"id":"1"' + TWO, ANSWER + '{"data":{"x":"id":"1","large":{"path":"https://c.example.com/3.png"}}}',
    '{"data":{"me":"large":{},"player":{"displayName":"After"}', '{"data":{"me":{"id":"1","player":{"displayName":"a\\/b","uniqueName":"c"}', '{"data":{"me":{"id":"1","player":{"displayName":"open', ANSWER.replace("One", "Ünï 日本"),
]
for data in PIECES:
    for player in ["", "1", " 2 ", "3"]:
        call("PortParseEAAvatarURLForUserID", data, player)
        call("PortParseEANameForUserID", data, player)
    for players in [[], ["1"], ["2", "1"], ["3", "2"], ["3"], [""], ["", "3"]]:
        call("PortParseEAAvatarURLForUserIDs", data, players)
        call("PortParseEANameForUserIDs", data, players)

NAME = '"preferred_username":"'
for data in [
    "", "{", "{" + NAME + 'Coyote"}', " \n{" + NAME + 'Coyote"}\r\n', "x{" + NAME + 'Coyote"}', "{" + NAME + 'Coyote"}x', "{" + NAME + "Coyote", "{" + NAME + 'C\\"o\\\\y\\u00fc"}', "{" + NAME + 'C\\"o\\\\y\\u00fc"}x', "{" + NAME + '"}', "{" + NAME + '"}' + "{" + NAME + 'B"}',
    '{"a":{' + NAME + 'Inside"}}', '{"preferred_username":3}', '{"preferred_username":null}' + NAME + 'B"', '{"preferred_username" : "Spaces"}', '{"preferred_username" : "Spaces"}x', NAME + "end\\", NAME + ' Ünï 日本 "', "{" + NAME + 'A","preferred_username":"B"}', "{}" + NAME + 'B"', "{" + NAME + ' "}',
]:
    call("PortParseGeForceNowPreferredUsername", data)
    call("PortGeforcePreferredUsernameFallback", data)

HOST = "https://prod-avatars.akamaized.net"


def account(field, value):
    return f"<RockstarAccount><RockstarId>1</RockstarId><{field}>{value}</{field}></RockstarAccount>"


ADDRESSES = [
    HOST + "/a.png", HOST + "/a.png.", HOST + "/a.png..", " " + HOST + "/a.png ", "x" + HOST + "/a.png", HOST.upper() + "/A.png", "HTTPS://prod-avatars.akamaized.net/a.png", HOST + "/", "prod-avatars.akamaized.net/a.png", "ftp://prod-avatars.akamaized.net/a.png",
    "https://example.com/a.png", "", " ", HOST + "/ü.png", HOST + "/a b.png", HOST + "/a?b=c&amp;d#e", "http://x https://prod-avatars.akamaized.net/a.png",
]
for address in ADDRESSES:
    call("PortRockstarAvatarURL", address)
    for data in [address, f'"{address}"', account("AvatarUrl", address), account("AvatarUrl", "x") + address, f"<avatarurl>{address}</AVATARURL>" + account("AvatarUrl", HOST + "/own.png"), "prod-avatars.akamaized.net\0" + address + "\0", f"<b>{address}</b><i>{HOST}/second.png'"]:
        call("PortParseRockstarAvatarURL", data)
NAMES = [
    "Grizzly", "Grizzly_1", "a-b.c d", " Grizzly ", "\tGrizzly\n", "Gri\tzzly", "", " ", "_", "-.", "{bad}", "a/b", "Ünï", "日本", "٣", "²", "Ⅷ", "ª", "a\u0301", "a" * 64, "a" * 65, "ü" * 32, "ü" * 33, "\x01Gri\x02zzly\x1f", "\x7fa", "a\u00a0b", "😀", "a\u200bb", "x&amp;y", "\u0085a", "ᾳ", "ǅ", "ʰ",
]
for name in NAMES:
    call("PortCleanCandidateName", name)
    call("PortIsLikelyNickname", name)
    for data in [account("Nickname", name), f"<Nickname>{name}</Nickname>", f"<nickname>Stray</nickname>{account('Nickname', name)}", account("Nickname", name) + "<Nickname>Second</Nickname>"]:
        call("PortParseRockstarNickname", data)
SPREAD = "\0".join(account("Nickname", "Grizzly"))
for data in ["", SPREAD, account("Nickname", "a" * 512), account("Nickname", "a" * 513), account("Nickname", "ü" * 512), "<RockstarAccount>\n<Nickname>\nA\n</Nickname>\n</RockstarAccount>", "<RockstarAccount><Nickname>A</Nickname>", account("Nickname", "A") + account("Nickname", "B") + "<Nickname>C</Nickname>", "<Nickname>A<b></Nickname>", "<Nic\u212aname>Kelvin</Nickname>", "<Nickname></Nickname>"]:
    call("PortParseRockstarNickname", data)
    call("PortRockstarField", data, "Nickname")
    call("PortRockstarField", data, "AvatarUrl")
