#!/usr/bin/env python3
"""Prints import_riot.jsonl."""
import base64
import json


def call(function, *args):
    print(json.dumps({"fn": function, "args": args}, ensure_ascii=False, separators=(",", ":")))


def token(**claims):
    part = lambda text: base64.urlsafe_b64encode(json.dumps(text).encode()).decode().rstrip("=")
    return f'{part({"alg": "none"})}.{part(claims)}.c2ln'


def private(text):
    return f'psl:\n  authorization:\n    riot-client:\n      id_token: "{text}"\n'


# In the recipe, the folder is %LocalAppData%\Riot Games\Riot Client\Data.
ID = "YAML_SELECT::Riot Client/Data/Riot*PrivateSettings.yaml::psl.authorization.riot-client.id_token|jwtClaim(sub)"
OLD_ID = "0123456789abcdef"
NOVA, KESTREL = private(token(sub="puuid-nova")), private(token(sub="puuid-kestrel"))
OLD, OLD_CONFIG = "RiotClientPrivateSettings.yaml/", "RiotClientSettings.yaml/"
old = [OLD + "RiotGamesPrivateSettings.yaml=" + NOVA, OLD + "Cookies/c=in Data", "Cookies/c=next to it", "Sessions/s/t=session",
       OLD_CONFIG + "RiotClientSettings.yaml=install: {}\n", OLD_CONFIG + "lockfile=Riot Client:1:2:pw:https", "TcNoAccSwitcher-ID.instance=" + OLD_ID]
new = ["Data/RiotGamesPrivateSettings.yaml=" + NOVA, "Data/Cookies/c=new", "Config/RiotClientSettings.yaml=install: {}\n", "notes.txt=stays"]
logins = [
    [], ["x=y"], ["Data/"], [OLD], new, old, old[:1], old[:2], old[:1] + old[3:], old + new, new[1:] + old, new[1:], old[1:],
    [OLD + "RiotClientPrivateSettings.yaml=" + NOVA], [OLD + "RiotClientPrivateSettings.yaml=" + KESTREL] + old, old + [OLD + "RiotClientPrivateSettings.yaml=" + KESTREL],
    [OLD + "RiotGamesPrivateSettings.yaml=riot-login: {}\n"], ["Data/RiotGamesPrivateSettings.yaml=riot-login: {}\n"], [OLD + "RiotGamesPrivateSettings.yaml=\t:"],
    [OLD + "RiotGamesPrivateSettings.yaml=" + private("no token")], [OLD + "RiotGamesPrivateSettings.yaml=" + private(token(name="x"))], [OLD + "RiotGamesPrivateSettings.yaml=" + private("")],
    # The names of folders and files changed places.
    ["RiotClientPrivateSettings.yaml=" + NOVA], ["RiotClientPrivateSettings.yaml=x"] + new, ["Data=x"], [OLD + "RiotGamesPrivateSettings.yaml/"], old + ["Data=x"], old[:1] + ["Cookies=a file", OLD_CONFIG],
    # A name in the pattern that is not one of the login's files.
    [OLD + "RiotOtherPrivateSettings.yaml=" + NOVA],
    [OLD + "RiotOtherPrivateSettings.yaml=" + NOVA, "Sessions/", "Cookies/"],
]
ACCOUNT = "LoginCache/Riot Games/Nova/"
known = json.dumps({"ids": {OLD_ID: "Nova"}})
for login in logins:
    files = [ACCOUNT + entry for entry in login] + ["LoginCache/Riot Games/ids.json=" + known]
    for old_id in [OLD_ID, "PUUID-NOVA"]:
        call("PortMigrateLegacyRiotAccount", files, ID, old_id)
for list_ in [{"ids": {OLD_ID: "Nova", "puuid-nova": "Newer"}}, {"ids": {OLD_ID: "Nova", "Puuid-Nova": "Newer"}}, {OLD_ID: "Nova", "puuid-nova": "Newer"}, [], None]:
    for login in [old, new]:
        files = [ACCOUNT + entry for entry in login] + ([] if list_ is None else ["LoginCache/Riot Games/ids.json=" + json.dumps(list_)])
        call("PortMigrateLegacyRiotAccount", files, ID, OLD_ID)
for reference in ["", "JSON_SELECT::Riot Client/Data/x.json::id", "YAML_SELECT::", "YAML_SELECT::x", " " + ID + " ", ID.replace("|jwtClaim(sub)", ""), ID.replace("Riot*Private", "RiotGamesPrivate"), ID.replace("Riot Client/Data/", "")]:
    call("PortMigrateLegacyRiotAccount", [ACCOUNT + entry for entry in old], reference, OLD_ID)
for path in ["{root}", "{root}/a", "{root}/a/", "{root}/b", "{root}/missing"]:
    call("PortIsDir", ["a/", "b=x"], path)
