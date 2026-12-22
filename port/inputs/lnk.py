#!/usr/bin/env python3
"""Prints lnk.jsonl: made-up shortcuts, built after Microsoft's document MS-SHLLINK."""
import json
import struct

calls = []


def call(function, *args):
    calls.append(json.dumps({"fn": function, "args": [a.hex() if isinstance(a, bytes) else a for a in args]},
                            separators=(",", ":")))


def link_info(base="", suffix="", encoding="cp1252", with_unicode=False, flags=1, share=""):
    ansi = lambda text: text.encode(encoding, "replace") + b"\0"
    wide = lambda text: text.encode("utf-16-le") + b"\0\0"
    header = 0x24 if with_unicode else 0x1C
    volume = struct.pack("<IIII", 17, 3, 0x10204, 16) + b"\0"
    network = struct.pack("<IIIII", 20 + len(ansi(share)), 2, 20, 0, 0x20000) + ansi(share) if share else b""
    parts = [volume, ansi(base), network, ansi(suffix)]
    if with_unicode:
        parts += [wide(base), wide(suffix)]
    offsets, at = [], header
    for part in parts:
        offsets.append(at)
        at += len(part)
    head = struct.pack("<IIIIIII", at, header, flags, offsets[0], offsets[1] if flags & 1 else 0,
                       offsets[2] if share else 0, offsets[3])
    if with_unicode:
        head += struct.pack("<II", offsets[4], offsets[5])
    return head + b"".join(parts)


def shortcut(info=None, ids=None, strings=(), wide=True, encoding="cp1252", header=76, clear=0):
    """`strings` are the name, the relative path, the folder, the arguments and the icon."""
    flags = (1 if ids is not None else 0) | (2 if info is not None else 0) | (0x80 if wide else 0)
    tail = b""
    if ids is not None:
        tail += struct.pack("<H", len(ids)) + ids
    tail += info or b""
    for i, text in enumerate(strings):
        if text is None:
            continue
        flags |= 4 << i
        if wide:
            tail += struct.pack("<H", len(text.encode("utf-16-le")) // 2) + text.encode("utf-16-le")
        else:
            tail += struct.pack("<H", len(text.encode(encoding))) + text.encode(encoding)
    head = struct.pack("<I", header) + bytes.fromhex("0114020000000000c000000000000046")
    return (head + struct.pack("<I", flags & ~clear)).ljust(max(header, 76), b"\0") + tail


EXE = r"C:\Launchers\Example Launcher\Launcher.exe"
GAME = "C:\\Launchers\\Spieler Äß\\Запуск ゲーム 😀.exe"
IDS = bytes.fromhex("14001f50e04fd020ea3a6910a2d808002b30309d0000")
# Written by the shell of Wine 11.
BY_WINE = [bytes.fromhex(line) for line in """
4c0000000114020000000000c000000000000046f700000000000000000000000000000000000000000000000000000000000000000000000000000001000000000000000000000000000000150114001f00e04fd020ea3a6910a2d808002b30309d190023433a5c000000000000000000000000000000000000004200310000000000965d206610004c61756e6368657273002a00000000000000965d2066965d2066000000004c00610075006e0063006800650072007300000018005800310000000000965d206610004578616d706c65204c61756e6368657200003800000000000000965d2066965d2066000000004500780061006d0070006c00650020004c00610075006e006300680065007200000020004c003200000000000000000000004c61756e636865722e657865000030000000000000000000000000000000000000004c00610075006e0063006800650072002e0065007800650000001c000000590000001c000000010000001c0000002d00000000000000580000001100000003000000000000431000000000433a5c4c61756e63686572735c4578616d706c65204c61756e636865725c4c61756e636865722e657865000010004d00610064006500200066006f007200200061002000740065007300740000001e0043003a005c004c00610075006e00630068006500720073005c004500780061006d0070006c00650020004c00610075006e00630068006500720000000e002d002d007300740061007200740020002200610020006200220000002b0043003a005c004c00610075006e00630068006500720073005c004500780061006d0070006c00650020004c00610075006e0063006800650072005c004c00610075006e0063006800650072002e00650078006500000000000000
4c0000000114020000000000c000000000000046f700000000000000000000000000000000000000000000000000000000000000000000000200000001000000000000000000000000000000090114001f00e04fd020ea3a6910a2d808002b30309d190023433a5c000000000000000000000000000000000000004200310000000000965d206610004c61756e6368657273002a00000000000000965d2066965d2066000000004c00610075006e0063006800650072007300000018004600310000000000000000001000537069656c657220c4d600002c0000000000000000000000000000000000000053007000690065006c00650072002000c400d60000001a0052003200000000000000000000003f3f3f3f3f3f203f3f3f2e65786500003400000000000000000000000000000000000000370430043f04430441043a042000b230fc30e0302e0065007800650000001e000000550000001c000000010000001c0000002d00000000000000540000001100000003000000000000431000000000433a5c4c61756e63686572735c537069656c657220c4d65c3f3f3f3f3f3f203f3f3f2e657865000010004d00610064006500200066006f0072002000610020007400650073007400000001000000010000000b0043003a005c00b2305c0078002e00690063006f00000000000000
""".split()]

everything = ("Example", r"..\..\Example Launcher\Launcher.exe", r"C:\Launchers\Example Launcher", '--start "a b"', EXE + ",0")
shortcuts = BY_WINE + [
    shortcut(link_info(EXE), IDS, everything),
    shortcut(link_info(EXE), None, everything, wide=False),
    shortcut(link_info(GAME, with_unicode=True), IDS, (None, None, None, "  --a  ", " C:\\Ä\\ゲ.ico ")),
    shortcut(link_info(GAME), IDS),
    shortcut(link_info(r"C:\Launchers\Müller\Launcher.exe"), IDS),
    shortcut(link_info(r"C:\Launchers\Müller\Launcher.exe", encoding="utf-8"), IDS),
    shortcut(link_info(r"C:\Launchers", r"Example Launcher\Launcher.exe"), IDS),
    shortcut(link_info(r"C:\Launchers", r"Example Launcher\Launcher.exe", with_unicode=True), IDS),
    shortcut(link_info("", r"Launcher\Launcher.exe", flags=2, share=r"\\server\share"), IDS),
    shortcut(link_info(EXE, flags=0), IDS, everything),
    shortcut(link_info(" C:\\a\\..\\b//c.exe "), IDS),
    # Without a target: an app from the Store, or a program that Windows Installer has put there.
    shortcut(None, IDS, ("Store app",)),
    shortcut(None, IDS, (None, r"Launcher.exe", r"C:\Launchers\Example Launcher")),
    shortcut(None, IDS, (None, r"..\x\Launcher.exe", " C:\\Launchers\\y ")),
    shortcut(None, None, (None, r" ..\Launcher.exe ", " ")),
    shortcut(None, None, (None, EXE, r"D:\other")),
    shortcut(None, None, (None, "/opt/launcher/../run", "/home/test")),
    shortcut(None, None, (None, "run/me", "/home/test")),
    shortcut(None, None, (None, r"\x\run.exe", r"C:\Launchers")),
    shortcut(None, None, (None, "", "x", "", "")),
    shortcut(None, None, (None, None, None, "a\0\0\0"), wide=False),
    shortcut(None, None, ("n", "r\0", "w\0", "a\0", "Müller\0"), wide=False),
    shortcut(), shortcut(wide=False), shortcut(header=80, strings=everything), shortcut(header=70), shortcut(header=5000)[:200],
]
whole = shortcuts[2]
shortcuts += [whole[:length] for length in (0, 3, 75, 76, 77, 78, 90, 100, 101, 104, 130, len(whole) - 100, len(whole) - 1)]
half = bytearray(shortcut(None, None, (None, None, None, "ab")))
half[-4:] = b"\x3d\xd8a\0"  # half of a character that needs two
shortcuts += [bytes(half), whole[:76] + b"\xff\xff" + whole[78:], whole[:100] + b"\2\0\0\0" + whole[104:], whole[:100] + b"\xff\xff\xff\xff" + whole[104:]]
for data in shortcuts:
    for function in ("PortParseLnk", "PortParseLnkDetails", "PortReadLnkShortcut"):
        call(function, data)

infos = [link_info(EXE), link_info(GAME, with_unicode=True), link_info(GAME, "end.exe", with_unicode=True), link_info("", ""),
         link_info("", "only.exe"), link_info(EXE, flags=0), link_info("a ", " b", encoding="utf-8"), b"", b"\0" * 27, b"\0" * 28, b"\x1c\0\0\0" * 9]
wrong = link_info(EXE, "x", with_unicode=True)
for at in range(0, 36, 4):
    for value in (0, 1, 27, 28, 36, len(wrong) - 1, len(wrong), 0xFFFFFFFF):
        infos.append(wrong[:at] + struct.pack("<I", value) + wrong[at + 4:])
for data in infos:
    call("PortPathFromLinkInfo", data)

texts = [b"", b"\0", b"abc", b"abc\0", b"abc\0\0", b"a\0b", "Müller".encode(), "Müller".encode("cp1252"), "Zażółć".encode("cp1250"), "ゲーム".encode("cp932"), b"\xef\xbb\xbfabc"]
texts += [bytes([0xE4, byte]) for byte in range(0x80, 0x100)]
for data in texts:
    call("PortDecodeANSIString", data)
line = b"ab\0M\xfcller\0" + "Zü😀".encode("utf-16-le") + b"\0\0x"
for start in (0, 1, 2, 3, 10, 11, len(line) - 2, len(line) - 1, len(line), 99):
    for end in (0, 5, 12, 16, len(line)):
        call("PortReadAnsiSZ", line, start, end)
        call("PortReadUTF16Z", line, start, end)
print("\n".join(calls))
