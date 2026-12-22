#!/usr/bin/env python3
"""Writes the made-up cache and log files into crates/core/tests/files/.

The built-in browsers of the launchers keep answers of their servers in files called `data_1` to
`data_3`: a header of 8 KiB, then blocks of 256, 1024 or 4096 bytes. The files here have the same
form. All accounts, IDs and addresses are made up.
"""
import json
import pathlib
import random
import struct

FILES = pathlib.Path(__file__).parents[2] / "crates/core/tests/files"
random.seed(1)


def write(name, data):
    path = FILES / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def cache(name, *answers):
    """One file of a cache with these answers. The rest is what binary data looks like."""
    number = int(name[-1])
    size = {1: 256, 2: 1024, 3: 4096}[number]
    header = struct.pack("<IIHHIII", 0xC104CAC3, 0x20000, number, 0, size, len(answers), 1024)
    data = header.ljust(8192, b"\0")
    for answer in answers:
        entry = b"HTTP/1.1 200\0content-type:application/json\0{\0" + random.randbytes(40).replace(b"<", b"\1") + b"{\0" + answer + b"\0"
        data += entry.ljust(-(-len(entry) // size) * size, b"\0")
    write(name, data)


def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


# EA app: the player, a friend, and an answer without a picture

def ea(player, name, picture, **more):
    avatar = {"avatar": {"medium": {"path": picture.replace("416", "208")}, "large": {"height": 416, "width": 416, "path": picture}}} if picture else {}
    return text({"data": {"me": {"id": player, "player": {"pd": player, "displayName": name, "uniqueName": name.lower() + "_01", "nickname": name, **avatar}, **more}}})


GRIZZLY, JELLYFISH = "1000000000001", "1000000000002"
EA = "ea_desktop/CEF"
cache(EA + "/BrowserCache/EADesktop/Cache/Cache_Data/data_1", ea(JELLYFISH, "Jellyfish", "https://avatars.example.com/2/416x416.JPEG"))
cache(
    EA + "/cef_1/EADesktop/Default/Cache/Cache_Data/data_2",
    text({"data": {"friends": [{"id": "1000000000009", "player": {"displayName": "Friend", "avatar": {"large": {"path": "https://avatars.example.com/9/416x416.JPEG"}}}}]}}),
    ea(GRIZZLY, "Grizzly", None),
    ea(GRIZZLY, "Grizzly", "https://avatars.example.com/1/416x416.JPEG").replace(b"https://", b"https:\\/\\/"),
    ea(JELLYFISH, "Jellyfish Ünï", "https://avatars.example.com/2/new/416x416.JPEG", personas=[{"displayName": "Other name"}]),
)
write(f"ea_desktop/user_{GRIZZLY}.ini", f"\ufeffuser.lastlogin=1\r\nuser.userid={GRIZZLY}\r\nuser.other=\r\n".encode())
write(f"ea_desktop/user_{JELLYFISH}.ini", f"User.UserID= {JELLYFISH} \n".encode())

# GeForce NOW: whole JSON at the end of a file, and JSON with other data behind it

USER = {"sub": "1000000001", "email": "coyote@example.com", "preferred_username": "Coyote \"C\" Ünï", "idp_id": "made-up"}
cache("geforce_now/data_1", text({"games": [{"title": "{"}]}), text(USER))
write("geforce_now/data_0", text(USER) + b"\r\n")

# Rockstar: the account as XML, once with two bytes for each letter


def rockstar(name, picture):
    return f'<?xml version="1.0"?><Response><Status>1</Status><RockstarAccount><RockstarId>1000001</RockstarId><Age>30</Age><AvatarUrl>{picture}</AvatarUrl><Email>x@example.com</Email><Nickname>{name}</Nickname></RockstarAccount></Response>'


PICTURES = "https://prod-avatars.akamaized.net/stock-avatars/n/"
cache("rockstar/data_1", b"prod-avatars.akamaized.net", f"{PICTURES}GTAV/friend.png".encode(), b"<Nickname>Friend_1</Nickname>", rockstar("Grizzly_1", PICTURES + "RDR2/grizzly.png").encode())
cache("rockstar/data_3", rockstar("Jellyfish-2", PICTURES + "GTAV/jellyfish.png").encode("utf-16-le"))

# Ubisoft Connect: names of the player and of friends

PROFILES = [{"profileId": f"0000000{i}-0000-4000-8000-000000000000", "platformType": "uplay", "nameOnPlatform": name} for i, name in enumerate(["Coyote", "Friend.1", " "], 1)]
cache("ubisoft/data_2", text({"profiles": PROFILES}), text(PROFILES[2]), text(PROFILES[1]), text(PROFILES[0]))
write("ubisoft/0a1b_0", b"\0" * 24 + text(PROFILES[0]) + b"\xd8\x41\x0d\x97" + bytes(16))

# Battle.net: the log names the account's database


def log(*accounts):
    lines = ["I 2026-12-22 10:00:00.000000 [Main] {1a2b} Battle.net app started"]
    for account in accounts:
        lines += [
            f"I 2026-12-22 10:00:01.000000 [AccountDb] {{1a2b}} Opened database at: C:\\Users\\test\\AppData\\Local\\Battle.net\\Account\\{account}\\account.db",
            "D 2026-12-22 10:00:02.000000 [Main] {1a2b} Opened database at: C:\\Users\\test\\AppData\\Local\\Battle.net\\CachedData.db",
        ]
    return "".join(line + "\r\n" for line in lines).encode()


write("battle.net/battle.net-1.txt", log(81000002, 81000001))
write("battle.net/battle.net-2.txt", log())
