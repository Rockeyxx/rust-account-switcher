"""What the inputs of several units take from Platforms.json."""
import json
import pathlib

RECIPES = json.loads((pathlib.Path(__file__).parents[2] / "crates/core/data/Platforms.json").read_text(encoding="utf-8"))["Platforms"]
VARIABLES = {
    "USERPROFILE": r"C:\Users\test", "AppData": r"C:\Users\test\AppData\Roaming",
    "LocalAppData": r"C:\Users\test\AppData\Local", "ProgramData": r"C:\ProgramData",
    "ProgramFiles": r"C:\Program Files", "ProgramFiles(x86)": r"C:\Program Files (x86)",
}


def texts(value):
    """All texts in a recipe, also the keys."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, list):
        for part in value:
            yield from texts(part)
    elif isinstance(value, dict):
        for key, part in value.items():
            yield key
            yield from texts(part)


# Each text once, in the order of the file. The names of the fields are among them and do no harm.
TEXTS = list(dict.fromkeys(text for recipe in RECIPES.values() for text in texts(recipe)))


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


def dumps(value):
    return json.dumps(value, ensure_ascii=False)


# The folders of a made-up PC. {root} is the test folder.
FOLDERS = {
    "USERPROFILE": "{root}/Users/test", "AppData": "{root}/Users/test/AppData/Roaming", "LocalAppData": "{root}/Users/test/AppData/Local",
    "ProgramData": "{root}/ProgramData", "ProgramFiles": "{root}/Program Files", "ProgramFiles(x86)": "{root}/Program Files (x86)",
}
LAUNCHER = "{root}/Launchers/Example"


def path(raw):
    """Where a path of a recipe is in the test folder."""
    raw = raw.replace("%Platform_Folder%", LAUNCHER).replace("%Documents%", FOLDERS["USERPROFILE"] + "/Documents")
    for name, folder in FOLDERS.items():
        raw = raw.replace(f"%{name}%", folder)
    return raw.replace("\\", "/").removeprefix("{root}/")


def recipe(key, **changes):
    """The parts of a recipe that say what its login is, with these fields instead of its own.

    On Linux, TcNo takes a saved name with a backslash for one name, so these have a slash.
    """
    fields = [
        "LoginFiles", "PathListToClear", "AllFilesRequired", "RequiredLoginFiles", "RegDeleteOnClear", "UniqueIdFile", "UniqueIdMethod", "UniqueIdRegex",
        "AddNewFilesToClear", "SwitchFilesToClear",
    ]
    found = {name: value for name, value in {**RECIPES.get(key, {}), **changes}.items() if (name in fields or name in changes) and value is not None}
    found["LoginFiles"] = {live: saved.replace("\\", "/") for live, saved in found.get("LoginFiles", {}).items()}
    return dumps(found)
