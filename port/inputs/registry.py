#!/usr/bin/env python3
"""Prints registry.jsonl."""
import json


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


STEAM = r"HKCU\Software\Valve\Steam"
places = [
    STEAM + ":AutoLoginUser", "REG:" + STEAM + ":AutoLoginUser", "reg:" + STEAM + ":AutoLoginUser", "Reg:" + STEAM + ":x",
    STEAM + ":RememberPassword:REG_DWORD", STEAM + ":RememberPassword:dword", STEAM + ":RememberPassword: QWORD ",
    STEAM + ":DWORD", STEAM + ":DWORD:DWORD", STEAM + ":Value:Binary", STEAM + ":Value:REG_MULTI_SZ", STEAM + ":Value:EXPAND_SZ",
    STEAM + ":Value:REG_SZ", STEAM + ":Value:REG_NONE", STEAM + ":a:b", STEAM + ":", STEAM, ":x", "", " ", "HKCU:x", "HKCU\\:x",
    "  " + STEAM + ":x  ", STEAM + ": x", STEAM + ":*", STEAM + ":*:REG_SZ", "REG:" + STEAM + ":*", STEAM + ":LastLogin*", STEAM + ":**",
    r"HKEY_CURRENT_USER\Software\Epic Games\Unreal Engine\Identifiers:AccountId", r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\635:InstallDir",
    r"HKEY_LOCAL_MACHINE\a:b", r"hkcr\steam\Shell:x", r"HKEY_CLASSES_ROOT\a:b", r"HKU\S-1-5-18\a:b", r"HKEY_USERS\a:b", r"HKCC\a:b",
    r"hkey_current_config\a:b", r"HKXX\a:b", r"hkxx\Ä:b", "HKCU/Software:x", r"HKCU\Software\Spiele Ä\ゲーム:Größe",
    r"HKCU\SOFTWARE\Wizards Of The Coast\MTGA:LastLoginString_h123", r"HKCU\SOFTWARE\Wizards Of The Coast\MTGA:WAS-*",
]
for place in places:
    call("PortParseRegistryPath", place)
    call("RegistryKeyPathForAllValuesSpecifier", place)
    call("PortTrimTrailingExplicitType", place)
for path in [STEAM, r"HKLM\a", r"hkcr\a\b", r"HKU\x", r"HKEY_CURRENT_CONFIG\x", "HKCU", "HKCU\\", "", "  HKCU\\a ", r"HKXX\a", r"\a", "HKCU/a"]:
    call("PortParseHiveSubKeyPath", path)
for name in ["REG_SZ", "sz", " Reg_Dword ", "QWORD", "REG_BINARY", "binary", "multi_sz", "REG_MULTI_SZ", "EXPAND_SZ", "reg_expand_sz", "REG_NONE", "", "DWORD2"]:
    call("PortRegistryTypeFromName", name)

texts = [
    "", " ", "1", " 42 ", "+1", "-1", "007", "4294967295", "4294967296", "18446744073709551615", "18446744073709551616", "1_000", "0x10",
    "(hex) 01000000", "(HEX) 01 00 00 80", "(hex)0100", "(hex) ", "(hex)", "(hex) 0", "(hex) xy", "(hex) 0102030405", "(hex) DEADbeef", "aabb", "aa bb",
    "aa\tbb", "player one", " player one ", "Größe ゲーム 😀", "%AppData%\\x", "a\0b", "a\0b\0", "a\0\0b\0", "\0", "(hex", "(ｈｅｘ) 01",
]
for text in texts:
    for function in ["PortParseHexString", "PortCoerceToUint32", "PortCoerceToUint64", "PortCoerceToBinary"]:
        call(function, text)
    for kind in [0, 1, 2, 3, 4, 7, 8, 11]:
        # RASwitcher keeps these as they are, see the intended differences in port/README.md.
        if (kind == 7 and text.endswith("\0")) or (kind == 8 and text.lower().startswith("(hex)")):
            continue
        call("PortRegistryRoundTrip", kind, text)
for kind, data in [(1, ""), (1, "player one"), (1, "Ä\0b"), (4, "0"), (4, "4294967295"), (11, "18446744073709551615"), (3, ""), (3, "00"), (3, "deadbeef01")]:
    call("PortFormatRegistryValue", kind, data)
for data in ["", "00", "deadbeef01"]:
    call("PortHexEncodeBinary", data)
