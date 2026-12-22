#!/usr/bin/env python3
"""Prints import_mod.jsonl."""
import json


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


DATA = "TcNo Account Switcher"
SETTINGS = "TcNo-Acc-Switcher.settings.json"
HOME = "{root}/Users/test"
variables = [
    {"AppData": HOME + "/AppData/Roaming", "HOME": HOME, "XDG_CONFIG_HOME": HOME + "/AppData/Roaming"},
    {"AppData": HOME + "/AppData/Roaming/", "HOME": HOME},
    {"XDG_CONFIG_HOME": "relative", "HOME": HOME}, {"XDG_CONFIG_HOME": HOME}, {},
]
ROAMING, PROGRAM = "Users/test/AppData/Roaming/" + DATA + "/", "Programs/TcNo/"
folders = [
    [], [ROAMING + SETTINGS], [PROGRAM + SETTINGS], [PROGRAM + DATA + "/" + SETTINGS], [PROGRAM + DATA + "/"],
    [ROAMING + SETTINGS, PROGRAM + DATA + "/" + SETTINGS, PROGRAM + SETTINGS], [ROAMING + SETTINGS, PROGRAM + SETTINGS],
    # A folder with the name of the file, and a file with the name of the folder.
    [ROAMING + SETTINGS + "/", PROGRAM + SETTINGS], [PROGRAM + DATA], ["Users/test/.config/" + DATA + "/" + SETTINGS],
]
for files in folders:
    as_map = {name: "" if name.endswith("/") else "{}" for name in files}
    for known in variables:
        call("PortDiscover", as_map, known, "{root}/Programs/TcNo")
        call("PortResolveUserDataDir", [name if name.endswith("/") else name + "={}" for name in files], known, "{root}/Programs/TcNo/", "")
    for folder in ["{root}/Programs/TcNo", "{root}/Programs/TcNo/", "{root}/Programs/x/../TcNo", "{root}/" + ROAMING, "{root}/missing"]:
        call("PortFileInDir", as_map, folder)
for known in variables:
    call("PortDefaultUserDataDir", {}, known)
    for program in ["{root}/Programs/TcNo", "C:\\Programs\\TcNo\\", "", "."]:
        call("PortDefaultSearchDirs", {}, known, program)
    for folder in ["{root}/" + ROAMING, "{root}/" + ROAMING.upper(), " {root}/" + ROAMING + " ", "{root}/" + PROGRAM + DATA, "{root}/" + PROGRAM.lower() + DATA.lower(),
                   "", "{root}/" + PROGRAM, HOME, HOME + "/.config/" + DATA, "D:\\" + DATA]:
        call("PortIsDefaultUserDataDir", {}, known, folder, "{root}/Programs/TcNo")
    for chosen in ["D:\\Data\\" + DATA, " D:/Data/x/.. ", "  ", "{root}/Data"]:
        call("PortResolveUserDataDir", [PROGRAM + DATA + "/"], known, "{root}/Programs/TcNo", chosen)
for program in ["C:\\Program Files\\TcNo Account Switcher", "C:/x/", "C:", "\\\\server\\share\\x\\", "", ".", "/opt/tcno/../x"]:
    call("PortableUserDataDir", program)
