"""Made-up files for the login of each recipe, for the units that save, clear and restore one."""
from recipes import LAUNCHER, RECIPES, dumps, path

# Steam has its own code, and the new Epic Games Launcher keeps its login in a credential too.
KEYS = [key for key in RECIPES if key not in ("Steam", "Epic Games")]
REGISTRY = "HKCU\\Software\\"
MOVED = REGISTRY + "Port Flow\\"
UBISOFT_ID = {"a": "0a1b2c3d-1111-2222-3333-444455556666", "b": "0a1b2c3d-1111-2222-3333-777788889999"}


def moved(raw):
    """A place in the registry, below the key of the doors."""
    at = raw.upper().find(REGISTRY.upper())
    return raw if at < 0 else raw[:at] + MOVED + raw[at + len(REGISTRY):]


def on_test_keys(value):
    """The recipe with all its registry places below the key of the doors."""
    if isinstance(value, str):
        return moved(value)
    if isinstance(value, list):
        return [on_test_keys(part) for part in value]
    if isinstance(value, dict):
        return {moved(name): on_test_keys(part) for name, part in value.items()}
    return value


def is_registry(raw):
    return raw.upper().startswith("REG:")


def uses_registry(key):
    return any(is_registry(live) for live in RECIPES[key]["LoginFiles"])


def example(name):
    """A name that fits a pattern."""
    return name.replace("?" * 16, "0123456789ABCDEF").replace("*", "1").replace("?", "x")


def content(key, live, who):
    if key == "BattleNet":
        return dumps({"Client": {"Language": "en", "SavedAccountNames": f"{who}@example.com,c@example.com"}, "Games": {}})
    if key == "Escape from Tarkov":
        return dumps({"login": f"{who}@example.com"})
    if key == "Roblox" and live.endswith(".json"):
        return dumps({"UserId": f"id-{who}"})
    if key == "Ubisoft" and live.endswith("log.txt"):
        return f"User: {UBISOFT_ID[who]}\n"
    if key.startswith("Spotify"):
        return f'autologin.username="{who}"\n'
    if live.endswith("-ID.instance"):
        return f"id of {who}"
    return f"{example(live).rsplit(chr(92), 1)[-1]} of {who}"


def live_files(key, who):
    """The files of a complete login."""
    files = {}
    for live in RECIPES[key]["LoginFiles"]:
        if is_registry(live):
            continue
        raw = live.split("::")[1] if "::" in live else live
        place = path(example(raw))
        if raw.endswith("\\") or raw.endswith(("blob_storage", "CacheStorage", "leveldb")):
            files[place.rstrip("/") + "/a"] = content(key, live + "a", who)
            files[place.rstrip("/") + "/sub/b"] = content(key, live + "b", who)
        else:
            files[place] = content(key, live, who)
        if raw.endswith("*") and "\\*" in raw:
            files[place + "folder/c"] = content(key, live + "c", who)
    if key == "EA Desktop":
        folder = path("%LocalAppData%/Electronic Arts/EA Desktop")
        files |= {f"{folder}/telemetry.ini": f"id={who}", f"{folder}/cookie.ini": f"cookie of {who}"}
    if key == "Rockstar":
        folder = path("%LocalAppData%/Rockstar Games/Social Club/Launcher/Renderer/Default/Cache/Cache_Data")
        files[f"{folder}/data_1"] = f"<Email>{who}@example.com</Email>"
    if key == "Riot Games":
        from token_of_riot import token
        for name in [name for name in files if name.endswith("PrivateSettings.yaml")]:
            files[name] = dumps({"psl": {"authorization": {"riot-client": {"id_token": token({"sub": who})}}}})
    return files


def values(key, who):
    """The registry values of a complete login, as the doors take them."""
    found = []
    for number, live in enumerate(RECIPES[key]["LoginFiles"]):
        if is_registry(live):
            place = moved(live)[len("REG:" + MOVED):]
            data = [f"1:value {number} of {who}", f"3:{(who + str(number)).encode().hex()}", f"4:{ord(who) + number}"][number % 3]
            found.append(f"{example(place)}={data}")
    return found


def entries(files):
    return [f"{name}={text}" for name, text in files.items()]


# What is next to every login and does not belong to it
OTHER_FILES = {f"{LAUNCHER.removeprefix('{root}/')}/launcher.exe": "program", "Users/test/Documents/letter.txt": "letter"}
