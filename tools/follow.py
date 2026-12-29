#!/usr/bin/env python3
"""Looks at what Telegram released since TeleLink last caught up, and writes it down as a list to work through.

    python3 tools/follow.py OUT.md      needs GH_TOKEN and the gh program

What TeleLink has caught up with stands in docs/followed.json and in the scripts that build TDLib. Everything read
here was written by others: it is only quoted, never run.
"""
import json, re, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def api(path):
    return json.loads(subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True, encoding="utf-8").stdout)


def tame(line):
    """One harmless line: nobody is notified, and nothing in it is a link or HTML."""
    line = re.sub(r"[`<>\[\]|\\]", "", line.replace("\r", "").strip())
    return re.sub(r"([@#])(?=\w)", "\\1\u200b", line)[:200]


def library():
    pins = {re.search(r"^td=([0-9a-f]{40})", (ROOT / f"tools/{s}-tdlib.sh").read_text(encoding="utf-8"), re.M)[1] for s in ("linux", "macos", "windows")}
    if len(pins) != 1:
        sys.exit(f"The systems build different TDLibs: {pins}")
    pin = pins.pop()
    new = api(f"repos/tdlib/td/compare/{pin}...master?per_page=100")
    if not new["ahead_by"]:
        return []
    last = api("repos/tdlib/td/commits/master")["sha"]
    out = [f"## TDLib: {new['ahead_by']} changes", "", "The library that talks to Telegram, with its fixes for safety and speed. The newest is", "", f"    td={last}", ""]
    return out + [f"- [ ] {tame(c['commit']['message'].splitlines()[0])}" for c in new["commits"][-60:]] + [""]


def program(seen):
    out = []
    for r in api("repos/telegramdesktop/tdesktop/releases?per_page=30"):
        if r["tag_name"] == seen:
            break
        if r["prerelease"] or r["draft"]:
            continue
        lines = [tame(l.lstrip("-* ")) for l in (r["body"] or "").splitlines() if l.strip()]
        out += [f"## Telegram Desktop {tame(r['tag_name'])}", ""] + [f"- [ ] {l}" for l in lines[:40]] + [""]
    return out


def main():
    seen = json.loads((ROOT / "docs/followed.json").read_text(encoding="utf-8"))
    found = library() + program(seen["desktop"])
    if found:
        found = ["Telegram's own apps and library changed. Each line that fits TeleLink becomes a change of its own; what would break Telegram's rules or needs their servers' permission is left out.", ""] + found
        found += ["When all is done: the new `td=` in the three `tools/*-tdlib.sh`, the newest version in `docs/followed.json`, and a release."]
    Path(sys.argv[1]).write_text("\n".join(found), encoding="utf-8")
    print("\n".join(found) or "Nothing new.")


main()
