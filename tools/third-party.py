#!/usr/bin/env python3
"""Print the licences of the Rust libraries inside home and revive-session.

Usage: tools/third-party.py <target-triple>. Their authors ask that the licence text goes
along with the programs, so package.sh puts this into the download. A library that comes without
one needs its text in tools/licenses/<name>.txt, copied from its own repository.
"""
import json, pathlib, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent / "revive"
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]], cwd=root))
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
OURS = list((root.parent / "tools/licenses").glob("*.txt"))
todo = [i for i, p in packages.items() if p["name"] in ("revive-home", "revive-session")]
used = set()
while todo:
    i = todo.pop()
    if i not in used:
        used.add(i)
        # Only what is compiled in, not what tests or build scripts need.
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

print("Revive contains these Rust libraries. Thanks to their authors.\n")
missing = []
for p in sorted((packages[i] for i in used if packages[i]["source"]), key=lambda p: p["name"]):
    folder = pathlib.Path(p["manifest_path"]).parent
    texts = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE")))
    # A library under "MIT OR Apache-2.0" is used under MIT.
    mit = [f for f in texts if "MIT" in f.name.upper()]
    if "MIT" in (p["license"] or "") and mit:
        texts = mit
    # The parts of one library, such as cozy-chess-types, share a text.
    texts = texts or [f for f in OURS if p["name"].startswith(f.stem)]
    print("=" * 78 + f"\n{p['name']} {p['version']} ({p['license']})\n{p['repository'] or ''}\n")
    for f in texts:
        print(f.read_text(errors="replace").strip() + "\n")
    if not texts:
        missing.append(p["name"])
print("=" * 78 + "\nAlso inside: the Rust standard library (MIT or Apache-2.0, the Rust Project's contributors)"
      "\nand musl libc (MIT, Rich Felker and others).")
if missing:
    sys.exit("no licence text: " + ", ".join(missing))
