#!/usr/bin/env python3
"""Prints the inputs of recipe_overrides.jsonl."""
from recipes import FOLDERS, LAUNCHER, RECIPES, call, path, recipe

PLACE = "user.closebehavior"
CLOSE = "CloseBehavior_Close"
YAML = "# settings\nuser:\n  closebehavior: CloseBehavior_Ask # what it does\n  offline: false\nother:\n  - 1\n  - text: a\nlast: 42\n"
JSON = '{"user":{"closebehavior":"CloseBehavior_Ask","offline":false},"last":42}'

for format_, data, place, value in [
    ("yaml", YAML, PLACE, CLOSE), ("YML ", YAML, PLACE, CLOSE), ("yaml", YAML.replace("Ask", "Close"), PLACE, CLOSE), ("yaml", YAML.replace("\n", "\r\n"), PLACE, CLOSE), ("yaml", YAML, "user.new", CLOSE), ("yaml", YAML, "new.value", CLOSE), ("yaml", YAML, "last", CLOSE),
    ("yaml", YAML, PLACE, "true"), ("yaml", YAML, PLACE, "a: b # c"), ("yaml", YAML, PLACE, ""), ("yaml", "user: ask", PLACE, CLOSE), ("yaml", "user: [broken", PLACE, CLOSE), ("yaml", "user:\n  a: b\n---\nother: 1", PLACE, CLOSE), ("yaml", "- 1", PLACE, CLOSE),
    ("yaml", YAML, "user", CLOSE), ("yaml", YAML, "user..a", CLOSE), ("yaml", YAML, "user.*", CLOSE), ("yaml", YAML, "", CLOSE), ("yaml", YAML, "user.a[0]", CLOSE),
    ("json", JSON, PLACE, CLOSE), ("json", JSON.replace("Ask", "Close"), PLACE, CLOSE), ("json", JSON, "user.new", CLOSE), ("json", JSON, "new.value", CLOSE), ("json", JSON, "last", CLOSE), ("json", JSON, "user", CLOSE), ("json", JSON, PLACE, 'a"b'),
    ("json", "broken", PLACE, CLOSE), ("json", '{"user":"ask"}', PLACE, CLOSE), ("json", "[]", PLACE, CLOSE), ("json", "{}", PLACE, CLOSE), ("ini", "user=ask", "user", CLOSE), ("", JSON, PLACE, CLOSE),
]:
    call("PortPatchConfigValue", data, format_, place, value)

UBISOFT = RECIPES["Ubisoft"]["Extras"]["ConfigOverrides"]
SETTINGS = path(UBISOFT[0]["File"])
FOLDER = SETTINGS.rpartition("/")[0]


def apply(files, overrides=UBISOFT, **changes):
    call("PortApplyConfigOverrides", "Ubisoft", recipe("Ubisoft", Extras={"ConfigOverrides": overrides}, **changes), files, FOLDERS, LAUNCHER)


apply([f"{SETTINGS}={YAML}", "other=1"])
apply(["other=1"])
apply([f"{SETTINGS}={YAML}"], [])
RAW = UBISOFT[0]["File"].rpartition("\\")[0]
for live in [RAW, RAW + "\\", RAW + "\\*", RAW + "\\*.yaml", RAW + "\\*.txt", RAW + "\\other.yaml", RAW.rpartition("\\")[0], UBISOFT[0]["File"].upper().replace("%LOCALAPPDATA%", "%LocalAppData%"), RAW + "\\settings"]:
    apply([f"{SETTINGS}={YAML}", f"{FOLDER}/other.yaml=a: b"], LoginFiles={live: "a"})
apply([f"{SETTINGS}={YAML}"], [UBISOFT[0], UBISOFT[0] | {"Path": "added.new"}])
apply([SETTINGS + "/"])
