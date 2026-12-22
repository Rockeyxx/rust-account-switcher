#!/usr/bin/env python3
"""Prints safe_delete.jsonl."""
import json


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


HOME = "{root}/Users/test"
FILES = ["Users/test/AppData/Roaming/discord/Cache/data_0=", "Users/test/AppData/Roaming/discord/Cache/data_1=", "Users/test/AppData/Roaming/discord/Cache/f_1=",
         "Users/test/AppData/Local/Epic/a=", "Users/test/Desktop/", "Users/test/Documents/", "ProgramData/Origin/", "Launchers/Telegram/tdata/D877F783D5D3EF8C=",
         "Launchers/Telegram/tdata/key_datas=", "a file="]
VARIABLES = {"USERPROFILE": HOME, "AppData": HOME + "/AppData/Roaming", "LocalAppData": HOME + "/AppData/Local", "ProgramData": "{root}/ProgramData"}
LAUNCHER = "{root}/Launchers/Telegram"
for raw in [
    r"%AppData%\discord\Cache\data_*", r"%AppData%\discord", r"%AppData%\discord\*", "%AppData%/discord/Cache/", r" %AppData%\discord\Cache ", r"%AppData%\not there\x",
    "", " ", "%AppData%", "%AppData%\\", r"%AppData%\*", r"%AppData%\.", r"%AppData%\discord\..", r"%AppData%\d*", r"%AppData%\..", r"%AppData%\..\..", r"%AppData%\..\Local",
    r"%appdata%\discord", r"%Missing%\cache", r"%AppData%\%UniqueId%", r"%AppData%\%UniqueId%\%FileName%", r"%AppData%\100% sure", r"%AppData%\50%off%",
    "%LocalAppData%", r"%LocalAppData%\Epic\a", "%UserProfile%", "%USERPROFILE%", r"%UserProfile%\*", r"%UserProfile%\x\y", "%Desktop%", r"%Desktop%\*", r"%Desktop%\missing-cache",
    "%Documents%", r"%Documents%\Rockstar Games\Social Club\Profiles\*", "%Music%", r"%Music%\x", "%ProgramData%", r"%ProgramData%\Origin\*.olc", r"%ProgramFiles%\x", "%ProgramFiles%",
    "%StartMenuAppData%", r"%StartMenuAppData%\x", "%Platform_Folder%", r"%Platform_Folder%\*", r"%Platform_Folder%\tdata\????????????????", r"%Platform_Folder%\tdata", r"%Platform_Folder%\..",
    r"%Platform_Folder%\?????", "/", "\\", ".", "..", "*", "C:\\", "C:", r"C:\*", "c:/", "relative", r"relative\*", r"\\server\share", r"\\server\share\x", "{root}", "{root}/x", "{root}/*",
]:
    call("PortResolveSafeDeletePattern", FILES, VARIABLES, raw, LAUNCHER, "player-1")
for unique_id in ["", ".", "..", r"..\..", r"a\..", "*"]:
    call("PortResolveSafeDeletePattern", FILES, VARIABLES, r"%AppData%\%UniqueId%", LAUNCHER, unique_id)
for launcher in ["", "{root}/missing", "{root}/a file", "/", "C:\\", ".", "  {root}/Launchers/Telegram  "]:
    for raw in ["%Platform_Folder%", r"%Platform_Folder%\tdata"]:
        call("PortResolveSafeDeletePattern", FILES, VARIABLES, raw, launcher, "")
for raw in [r"%AppData%\x", r"%UserProfile%\x", r"%Desktop%\x", r"%StartMenuAppData%\x", r"%ProgramData%\x"]:
    call("PortResolveSafeDeletePattern", FILES, {}, raw, "", "")
    call("PortCachePlaceholderBases", FILES, {}, raw, "")
    call("PortCachePlaceholderBases", FILES, VARIABLES, raw, "")
for raw in ["", r"C:\x", r"%AppData%\%Desktop%", r"%Platform_Folder%\%LocalAppData%", "%UserProfile%%USERPROFILE%", r"%Platform_Folder%"]:
    call("PortCachePlaceholderBases", FILES, VARIABLES, raw, LAUNCHER)

ROAMING = HOME + "/AppData/Roaming/"
for path in ["", " ", ROAMING + "discord/Cache/data_*", ROAMING + "discord/Cache/*", ROAMING + "discord/Cache/data_0", ROAMING + "missing", ROAMING + "missing*",
             ROAMING + "discord//Cache/./x", ROAMING + "*/Cache", ROAMING + "discord/Cache/data_[0]", ROAMING + "discord/Cache/[a]*", " " + ROAMING + "discord/Cache/data_? ",
             LAUNCHER + "/tdata/????????????????", ROAMING + "[*"]:
    call("PortExpandDeletePatternMatches", FILES, path)
paths = ["", ".", "..", "/", "\\", "//", "C:", "C:\\", "c:/", "C:\\.", "C:\\..", "C:\\x\\..", "C:.", "C:x", "C:\\x", "  C:\\  ", r"\\server\share", "\\\\server\\share\\", r"\\server\share\x",
         r"\\server", r"\\?\C:", "\\\\?\\C:\\", r"\\?\C:\x", "\\\\.\\C:\\", "/home/test", "/home/..", "/ ", "x", "x/..", r"C:\Users\test", "C:\\Users\\test\\", r"C:\Users\Test.", r"C:\ÄÖ", "C:\\a*\\b", "C:/a/b?", "*", "a%b", "%a%", "%%", "%", "100% %x"]
for path in paths:
    for function in ["ValidateDeleteTargetPath", "PortIsVolumeRoot", "PortHasGlobMeta", "PortHasPlaceholderToken", "PortStaticCachePathPrefix"]:
        # TcNo asks this only about clean paths, and `//` is not clean on Windows.
        if (function, path) != ("PortIsVolumeRoot", "//"):
            call(function, path)
for a, b in [("C:\\Users\\Test", "c:/users/test/"), ("/Home/Test", "/home/test"), ("/home/test", "/home/test2"), (r"C:\ÄÖ", r"c:\äö"), ("/a/ß", "/a/ẞ"), ("/a/ß", "/a/ss"), ("", "."), ("/a/Σ", "/a/ς"),
             ("/a/K", "/a/\u212a"), ("/a/ſ", "/a/S"), ("/a/İ", "/a/i"), ("/a/Ǆ", "/a/ǅ"), ("C:\\a.", "C:\\a")]:
    call("PortSamePath", a, b)
for base, child in [("", "Desktop"), (" ", "Desktop"), ("C:\\Users\\test", "Desktop"), (" /home/test/ ", "Music"), ("C:", r"a\b")]:
    call("PortChildPathIfBase", base, child)
