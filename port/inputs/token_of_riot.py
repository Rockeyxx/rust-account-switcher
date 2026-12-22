"""A made-up login token, like the one of the Riot Client."""
import base64
import json


def token(payload):
    parts = [{"alg": "RS256"}, payload]
    return ".".join(base64.urlsafe_b64encode(json.dumps(p, ensure_ascii=False).encode()).decode().rstrip("=") for p in parts) + ".c2ln"


TOKEN = token({"sub": "11111111-2222-3333-4444-555555555555", "acct": {"game_name": "Grizzly Ü", "tag_line": "EUW"}, "n": 1e3})
