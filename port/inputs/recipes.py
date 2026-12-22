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
