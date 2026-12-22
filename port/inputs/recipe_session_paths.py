#!/usr/bin/env python3
"""Prints the inputs of recipe_session_paths.jsonl."""
import itertools

from recipes import RECIPES, call

LOCAL = {"LocalAppData": "{root}/local", "AppData": "{root}/roaming", "USERPROFILE": "{root}/user", "HOME": "{root}/home"}
WEB = "%LocalAppData%/com.epicgames.eglv2/EBWebView"
REAL = "local/com.epicgames.eglv2/EBWebView"
CACHES = [path.replace("\\", "/") for path in RECIPES["Epic Games"]["Extras"]["CachePaths"]]
CLEARED = [path.replace("\\", "/") for path in RECIPES["Epic Games"]["PathListToClear"] if path != "SAME_AS_LOGIN_FILES"]
assert CLEARED == [WEB]
FILES = [REAL + "/Default/Cookies=old", REAL + "/Default/Cache/data_1=x", REAL + "/empty/", "local/com.epicgames.eglv2/other.ini=stays", "roaming/", "user/", "home/"]
ALL = ["prepare", "move", "restore", "revert", "discard"]


def steps(*todo, files=FILES, clear=CLEARED, caches=CACHES, launcher="{root}/launcher", protected=()):
    call("PortSessionPaths", files, LOCAL, clear, caches, launcher, list(protected), list(todo))


# Every order of the steps that a switch and a rollback can take

for length in range(1, 5):
    for order in itertools.product(ALL[1:], repeat=length - 1):
        steps("prepare", *order)
steps(*ALL, *ALL)
steps("move", "restore", "revert", "discard")
HOLDER = "local/com.epicgames.eglv2/{0}"
for change in [
    f"write:{{root}}/{REAL}/Default/Cookies", f"write:{{root}}/{HOLDER}/data", f"write:{{root}}/{HOLDER}/data/Cookies", f"write:{{root}}/{HOLDER}/other", f"write:{{root}}/{HOLDER}/data/deep/er/x", f"remove:{{root}}/{REAL}",
    f"remove:{{root}}/{HOLDER}", f"remove:{{root}}/{HOLDER}/data", "remove:{root}/local",
]:
    for before in [["prepare"], ["prepare", "move"], ["prepare", "move", "restore"]]:
        if change.endswith("{0}/data") and change.startswith("write") and before == ["prepare", "move"]:
            continue  # The moved folder is there.
        for after in ALL:
            steps(*before, change, after, "discard")
# A file in the place of the folder
steps("prepare", f"remove:{{root}}/{REAL}", f"write:{{root}}/{REAL}", "move", "restore", "discard")
steps("prepare", "move", "remove:{root}/local", "write:{root}/local", "move", "restore", "discard")

# Several folders

TWO = [WEB, "%AppData%/cache", "%Platform_Folder%/logs"]
MORE = [*FILES, "roaming/cache/a=1", "launcher/logs/b=2"]
for clear, second in [
    (TWO, "roaming"), (TWO[::-1], "roaming"), ([WEB, "%LocalAppData%/com.epicgames.eglv2/second"], "local/com.epicgames.eglv2"), ([WEB, "%AppData%/none"], "other"),
]:
    many = [*MORE, "local/com.epicgames.eglv2/second/c=3"]
    steps(*ALL, files=many, clear=clear, caches=clear)
    steps("prepare", "move", "write:{root}/roaming/cache/new", "restore", "revert", "restore", "discard", files=many, clear=clear, caches=clear)
    steps("prepare", f"write:{{root}}/{second}/{{1}}/data/x", "move", "restore", "revert", "discard", files=many, clear=clear, caches=clear)
    steps("prepare", "remove:{root}/roaming/cache", "write:{root}/roaming/cache", "move", "restore", "revert", "discard", files=many, clear=clear, caches=clear)

# Paths that a recipe can name

for path in [
    "", " ", f" {WEB} ", WEB + "/", WEB + "/.", WEB.replace("/", "//"), WEB.lower(), WEB.upper().replace("%LOCALAPPDATA%", "%LocalAppData%"), WEB + "/..", WEB + "/../EBWebView", WEB + "\\..", "..", WEB + "*", WEB + "?", "REG:HKCU\\a:b", "reg:x", "JSON_SELECT::a::b", "json_x", "LevelDB:x", "%Nothing%/x", "%UniqueId%/x", WEB + "/Default", "%LocalAppData%/com.epicgames.eglv2",
    "%LocalAppData%/com.epicgames.eglv2/other.ini", "%LocalAppData%/com.epicgames.eglv2/other.ini/x", "%LocalAppData%/none/x", "{root}/local/com.epicgames.eglv2/EBWebView",
]:
    steps("prepare", "move", "discard", clear=[path])
    steps("prepare", "move", "discard", clear=[path], caches=[path])
    steps("prepare", "move", "discard", caches=[path])
    steps("prepare", "move", "discard", clear=[WEB, path], caches=[WEB, path])
for protected in ["{root}/" + REAL, "{root}/" + REAL.upper(), "{root}/" + REAL + "/Default", "{root}/local", "{root}/local/other", "{root}/local/com.epicgames.eglv2/EBWebView2", "{root}/launcher", "{root}/" + REAL + "/"]:
    steps("prepare", "move", "discard", protected=[protected])
    steps("prepare", "move", "discard", protected=["{root}/other", protected], clear=[WEB, "%AppData%/cache"], caches=[WEB, "%AppData%/cache"], files=MORE)

# Paths of a saved plan, which can be damaged

P = "{root}/" + REAL
H = "{root}/local/com.epicgames.eglv2/{prefix}5"
for path, backup in [
    (P, H + "/data"), (P, H + "/Data"), (P, H + "/data/"), (P, H), (P, H + "/x/data"), (P + "/", H + "/data"), (P + "/.", H + "/data"), (P, "{root}/local/com.epicgames.eglv2/{prefix}/data"), (P, "{root}/local/{prefix}5/data"),
    (P, "{root}/local/com.epicgames.eglv2/other/data"), (P, P + "/{prefix}5/data"), ("", ""), (P, ""), ("", H + "/data"), (REAL, H + "/data"), (P, "{prefix}5/data"), (H, H + "/data"), (H + "/data", H + "/data"),
    ("{root}/local/com.epicgames.eglv2/{prefix}5x", H + "/data"), ("{root}/local/com.epicgames.eglv2/other.ini", H + "/data"), ("{root}/LOCAL/com.epicgames.eglv2/EBWebView", H + "/data"), (P + "*", H + "/data"),
    (P, "{root}/local/com.epicgames.eglv2/{prefix}*/data"), (P, H + "/../{prefix}5/data"), ("{root}/local/none/a", "{root}/local/none/{prefix}5/data"),
]:
    ways = [[f"write:{H}/data/Cookies"], [], [f"write:{H}/x"], [f"write:{H}/data"], [f"write:{H}/data/a", f"remove:{P}"]]
    for before in ways if (path, backup) == (P, H + "/data") else ways[:1]:
        for step in ["move", "restore", "discard"]:
            steps(*before, f"plan:{path}|{backup}", step)
steps(f"plan:{P}|{H}/data", f"plan:{{root}}/roaming|{{root}}/x/data", f"write:{H}/data/a", f"remove:{P}", "move", "restore", "revert", "discard")
steps(f"plan:{{root}}/roaming|{{root}}/x/data", f"plan:{P}|{H}/data", f"write:{H}/data/a", f"remove:{P}", "restore", "revert", "discard")

PATHS = ["/a", "/A", "/a/", "/a/.", "/a/b", "/a/b/..", "/ab", "/", "/a/..b", "/Ünï", "/ünÏ", "C:\\a", "c:\\A\\", "C:\\a\\b", "C:\\ab", "D:\\a", "C:\\", "C:/a/b", "\\\\s\\h\\a", "\\\\S\\h\\a\\b"]
for a, b in itertools.product(PATHS, repeat=2):
    if "/" in (a, b) and not (a.startswith("/") and b.startswith("/")):
        continue  # Only full paths are compared, and one of these is none.
    call("PortSameSessionPath", a, b)
    call("PortSessionPathsOverlap", a, b)
