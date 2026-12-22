#!/usr/bin/env python3
"""Prints the inputs of recipe_pictures.jsonl."""
from recipes import FOLDERS, LAUNCHER, RECIPES, call, dumps
from token_of_riot import TOKEN

ROAMING, LOCAL = (FOLDERS[name].removeprefix("{root}/") for name in ("AppData", "LocalAppData"))
EA = f"{LOCAL}/Electronic Arts/EA Desktop"
EA_CACHES = [f"{EA}/CEF/cef_1/EADesktop/Default/Cache/Cache_Data/data_2=@ea_desktop/CEF/cef_1/EADesktop/Default/Cache/Cache_Data/data_2", f"{EA}/CEF/BrowserCache/EADesktop/Cache/Cache_Data/data_1=@ea_desktop/CEF/BrowserCache/EADesktop/Cache/Cache_Data/data_1"]
EA_USERS = [f"{EA}/user_{i}.ini=@ea_desktop/user_{i}.ini" for i in ("1000000000001", "1000000000002")]
ROCKSTAR = f"{LOCAL}/Rockstar Games/Social Club/Launcher/Renderer/Default/Cache/Cache_Data"
UBISOFT = f"{LOCAL}/Ubisoft Game Launcher/cache/http2/Default"
UBISOFT_LOG = f"{LAUNCHER.removeprefix('{root}/')}/logs/launcher_log.txt"
GOG = "ProgramData/GOG.com/Galaxy/webcache"
BATTLE_NET = f"{LOCAL}/Battle.net"
COYOTE = "00000001-0000-4000-8000-000000000000"
DISCORD = {"Discord": "discord", "Discord Canary": "discordcanary", "Discord PTB": "discordptb"}

# The files of each launcher that have a name or a picture in them
FILES = {
    "Epic Games": [
        [f"{LOCAL}/com.epicgames.eglv2/auth/auth.json=" + dumps({"prod": {"account_info": {"display_name": name}}})] for name in (" Coyote ", "", 5, "a|b")
    ] + [[f"{LOCAL}/com.epicgames.eglv2/auth/auth.json=x"]],
    "GOG Galaxy": [
        # TcNo finds none, because it looks in the folder above. The other cases are in the tests of `pictures.rs`.
        [f"{GOG}/1002/user/a.jpg=1"], [f"{GOG}/1001/user/empty.jpg="], [f"{GOG}/1001/user/folder.jpg/"],
    ],
    **{key: [[f"{ROAMING}/{folder}/Local Storage/leveldb=@discord/{kind}"] for kind in ("leveldb", "large", "signed_out")] for key, folder in DISCORD.items()},
    "Riot Games": [
        [f"{LOCAL}/Riot Games/Riot Client/Data/RiotGamesPrivateSettings.yaml=psl:\n  authorization:\n    riot-client:\n      id_token: {TOKEN}\n"],
        [f"{LOCAL}/Riot Games/Riot Client/Data/RiotClientPrivateSettings.yaml=psl: {{}}\n", f"{LOCAL}/Riot Games/Riot Client/Data/RiotGamesPrivateSettings.yaml=psl:\n  authorization:\n    riot-client:\n      id_token: {TOKEN}\n"],
        [f"{LOCAL}/Riot Games/Riot Client/Config/lockfile=x"],
    ],
    "Origin": [
        [f"{ROAMING}/Origin/local_1.xml=no path", f"{ROAMING}/Origin/local_2.xml=<a>{{root}}/pictures/a.png</a>", "pictures/a.png=1"],
        [f"{ROAMING}/Origin/local_1.xml=<Setting value=\"{{root}}/pictures/none.png\"/>"], [f"{ROAMING}/Origin/local_1.xml=\"{{root}}/pictures\"", "pictures/a.png=1"], [f"{ROAMING}/Origin/other.xml=\"{{root}}/pictures/a.png\"", "pictures/a.png=1"],
        [f"{ROAMING}/Origin/local/"],
    ],
    "EA Desktop": [
        [*EA_USERS, *EA_CACHES], [*EA_USERS[::-1], *EA_CACHES], [*EA_USERS, *EA_CACHES[::-1]], [EA_USERS[0], *EA_CACHES], [EA_USERS[1], *EA_CACHES], EA_CACHES, EA_USERS, [EA_USERS[1], EA_CACHES[0]], [EA_USERS[0], EA_CACHES[1]], [EA_USERS[1], EA_CACHES[1]],
        [f"{EA}/user_1.ini=x", *EA_CACHES],
    ],
    "GeForce Now": [[f"{LOCAL}/NVIDIA Corporation/GeForceNOW/CefCache/Default/Cache/Cache_Data/{name}=@geforce_now/{name}" for name in names] for names in (["data_0"], ["data_1"], ["data_0", "data_1"])],
    "Ubisoft": [
        [f"{UBISOFT}/Cache/Cache_Data/data_2=@ubisoft/data_2"], [f"{UBISOFT}/Service Worker/CacheStorage/a/b/0a1b_0=@ubisoft/0a1b_0"],
        [f"{UBISOFT}/Service Worker/CacheStorage/a/0a1b_0=@ubisoft/0a1b_0"], [f"{LAUNCHER.removeprefix('{root}/')}/cache/http2/Default/Cache/Cache_Data/data_2=@ubisoft/data_2"],
    ],
    "Rockstar": [[f"{ROCKSTAR}/{name}=@rockstar/{name}" for name in names] for names in (["data_1"], ["data_3"], ["data_1", "data_3"], ["data_3", "data_1"])] + [
        [f"{ROCKSTAR}/data_1=<RockstarAccount><AvatarUrl>https://example.com/a.png</AvatarUrl><Nickname>Coyote</Nickname></RockstarAccount>"],
    ],
    "BattleNet": [
        [f"{BATTLE_NET}/Logs/battle.net-{i}.log=@battle.net/battle.net-{log}.txt" for i, log in logs] + [f"{BATTLE_NET}/CachedData.db=@battle.net/CachedData.db"] for logs in ([(1, 1)], [(1, 2)], [(1, 2), (2, 1)], [(1, 1), (2, 2)], [])
    ] + [[f"{BATTLE_NET}/Logs/battle.net-1.log=@battle.net/battle.net-1.txt"], [f"{BATTLE_NET}/Logs/battle.net-1.log=@battle.net/battle.net-1.txt", f"{BATTLE_NET}/CachedData.db=x"]],
}
for key in RECIPES:
    if key == "Steam":
        continue
    for files in [[], *FILES.get(key, [])]:
        call("PortSaveProfileImage", key, files, FOLDERS, LAUNCHER, "1001")
        # Ubisoft's name belongs to an ID, which is in the log.
        logs = [[]] + [[f"{UBISOFT_LOG}=User: {user}\n"] for user in (COYOTE, "00000002-0000-4000-8000-000000000000", "00000009-0000-4000-8000-000000000000")] if key == "Ubisoft" else [[]]
        for log in logs:
            call("PortPlatformSuggestedSaveName", key, files + log, FOLDERS, LAUNCHER)
for id_ in ["", COYOTE, " a ", "a/b", "ü"]:
    call("PortSaveProfileImage", "Ubisoft", [], FOLDERS, LAUNCHER, id_)
    call("PortSaveProfileImage", "GOG Galaxy", FILES["GOG Galaxy"][0], FOLDERS, LAUNCHER, id_)
for key in FILES:
    call("PortSaveProfileImage", key, FILES[key][0], {}, "", "1001")
    call("PortPlatformSuggestedSaveName", key, FILES[key][0], {}, "")

NAMES = ["a.txt=none", "b.txt=\"{root}/pictures/a b.png\" {root}/pictures/a.png", "c.txt= {root}/pictures/a.png ", "pictures/a.png=1", "pictures/a b.png=2", "users/a.txt=name=a.png;"]
for files in ["{root}/*.txt", "{root}/b.txt", "{root}/c.txt", "{root}/a.txt", "{root}/none", "{root}/pictures", "", "%AppData%/a.txt"]:
    for regex in ["WIN_FILEPATH_REGEX", "", " ", "[", "\"([^\"]+)\"", "[^\" ]+\\.png", "(x)?(/[^\" ]+)", "none$"]:
        call("PortProfilePicFromFile", NAMES, {"AppData": "{root}/users"}, files, regex)
SIZES = ["p/a.jpg=1", "p/b.jpg=123", "p/c.jpg=12", "p/d.png=12345", "p/e.jpg/f=1", "p/empty.gif=", "launcher/x.jpg=1", "u/1001/y.jpg=1", "p/xa.jpg=1", "p/same.bmp=12", "p/tame.bmp=34"]
for path in ["", " ", "{root}/p/%LARGEST%.gif", "{root}/none/%LARGEST%.jpg", "{root}/p/a.jpg", "{root}/p/none.jpg",
             "%Platform_Folder%/x.jpg", "{root}/u/%UniqueId%/y.jpg", "%Nothing%/%LARGEST%.jpg"]:
    call("PortProfilePicPathResolved", SIZES, {"AppData": "{root}/p"}, path, "{root}/launcher", "1001")

for text in ["", " ", "http://a", "https://a", " HTTPS://a ", "http:/a", "ftp://a", "xhttp://a", "https:", "C:\\a", "https://%UniqueId%"]:
    call("PortRemoteProfilePicTemplate", text)
for text in ["", "%a%", "x%a%y%b%", "%A%", "%b%", "a", "%%", "%ü%"]:
    for known in [{}, {"a": ""}, {"a": " "}, {"a": "1"}, {"a": "1", "b": ""}, {"": ""}, {"ü": ""}]:
        call("PortReferencesEmptyDescriptorVariable", text, known)
