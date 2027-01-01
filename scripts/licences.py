#!/usr/bin/env python3
"""Prints the licences of every crate in a program. Usage: licences.py PACKAGE TARGET"""

import json
import pathlib
import re
import subprocess
import sys

package, target = sys.argv[1:]
run = subprocess.run(
    ["cargo", "metadata", "--locked", "--format-version=1", "--filter-platform", target],
    check=True,
    stdout=subprocess.PIPE,
)
data = json.loads(run.stdout)
packages = {p["id"]: p for p in data["packages"]}
nodes = {n["id"]: n for n in data["resolve"]["nodes"]}

todo = [i for i, p in packages.items() if p["name"] == package]
used = set()
while todo:
    at = todo.pop()
    if at in used:
        continue
    used.add(at)
    for dep in nodes[at]["deps"]:
        # Not what only builds or tests it.
        if any(k["kind"] is None for k in dep["dep_kinds"]):
            todo.append(dep["pkg"])

FILE = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice|unlicense|ofl)")
texts = {}
bare = []
for p in sorted((packages[i] for i in used), key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    name = f"{p['name']} {p['version']} ({p['license'] or 'see its licence file'})"
    folder = pathlib.Path(p["manifest_path"]).parent
    # A crate in a workspace can have its licence at the top.
    top = next((f for f in [folder, *folder.parents] if (f / ".git").exists()), folder)
    found = [f for d in dict.fromkeys([folder, top]) for f in sorted(d.iterdir())]
    found = [f for f in found if FILE.match(f.name) and f.is_file()]
    if not found:
        bare.append(name)
    for file in found:
        texts.setdefault(file.read_text(errors="replace").strip(), []).append(name)

for text, names in texts.items():
    print("=" * 80, *dict.fromkeys(names), "-" * 80, text, "", sep="\n")
if bare:
    print("=" * 80, "Without a licence file of their own:", *bare, sep="\n")
