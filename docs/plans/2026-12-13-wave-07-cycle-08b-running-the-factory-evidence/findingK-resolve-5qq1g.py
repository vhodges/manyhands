#!/usr/bin/env python3
"""Resolve vh-5qq1g's item-sync conflict in src/repository/read/items.rs.

Usage: python3 resolve-5qq1g.py <repo-root> <operation-id> [--run]

Reads `conflict show`, merges the three versions of items.rs with
`git merge-file`, keeps vh-5qq1g's side of the one hunk in `show_item`
(the call to `show_item_in`), and carries vh-fc17c's change into
`show_item_in` (read `DirtyContexts` once and pass it on). Writes
resolve.json next to this script and prints the `conflict resolve`
command; with --run it runs it.
"""
import hashlib
import json
import os
import subprocess
import sys
import tempfile

VERIFIED_SHA256_PREFIX = "8590ff1290bc724e"  # the file built and tested on defiant

OLD1 = (
    "    let (index, refreshed_at) = stored_index_state(connection, repo)?;\n"
    "    let stored = stored_items(connection, repo)?;\n"
    "    let EffectiveCopy { row, file, index } = effective_copy(repo, &stored, id, index)?;"
)
NEW1 = (
    "    let owed = DirtyContexts::read(connection, repo.registration_id())?;\n"
    "    let (index, refreshed_at) = stored_index_state_with(connection, repo, &owed)?;\n"
    "    let stored = stored_items(connection, repo)?;\n"
    "    let EffectiveCopy { row, file, index } = effective_copy(repo, &stored, id, index)?;"
)
OLD2 = "    let freshness = ContextFreshness::read(connection, repo, &row.context.worktree)?;\n"
NEW2 = "    let freshness = ContextFreshness::read(connection, repo, &row.context.worktree, &owed)?;\n"


def cli(*args):
    out = subprocess.run(["manyhands-cli", *args], capture_output=True, text=True)
    text = out.stdout
    return json.loads(text[text.index("{"):])


def resolve(merged):
    """Keep the side of each hunk that calls show_item_in, then fix show_item_in."""
    lines = merged.splitlines(keepends=True)
    out, i, hunks = [], 0, 0
    while i < len(lines):
        if lines[i].startswith("<<<<<<< "):
            mid = next(j for j in range(i, len(lines)) if lines[j].startswith("======="))
            end = next(j for j in range(mid, len(lines)) if lines[j].startswith(">>>>>>> "))
            local, incoming = lines[i + 1:mid], lines[mid + 1:end]
            if any("show_item_in(connection, repo, &id)" in l for l in local):
                out.extend(local)
            else:
                sys.exit("unexpected hunk: stop and tell Claude")
            hunks += 1
            i = end + 1
        else:
            out.append(lines[i])
            i += 1
    text = "".join(out)
    if hunks != 1:
        sys.exit(f"expected 1 conflict hunk, found {hunks}: stop and tell Claude")
    if text.count(OLD1) != 1 or text.count(OLD2) != 1:
        sys.exit("show_item_in is not as expected: stop and tell Claude")
    return text.replace(OLD1, NEW1).replace(OLD2, NEW2)


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    repo, operation = sys.argv[1], sys.argv[2]
    shown = cli("--json", "conflict", "show", "--repo", repo, "--operation-id", operation)
    if shown.get("outcome") != "success":
        sys.exit(f"conflict show answered {shown.get('code')}")
    data = shown["data"]
    paths = data["paths"]
    names = [p["display_path"] for p in paths]
    if names != ["src/repository/read/items.rs"]:
        sys.exit(f"conflicted paths are {names}, not just items.rs: stop and tell Claude")
    p = paths[0]
    if not p.get("content_available"):
        sys.exit("conflict show gives no content: stop and tell Claude")
    with tempfile.TemporaryDirectory() as tmp:
        files = {}
        for side in ("local", "base", "incoming"):
            files[side] = os.path.join(tmp, side)
            with open(files[side], "w") as f:
                f.write(p[side])
        merged = subprocess.run(
            ["git", "merge-file", "-p", "-L", "local", "-L", "base", "-L", "incoming",
             files["local"], files["base"], files["incoming"]],
            capture_output=True, text=True,
        ).stdout
    source = resolve(merged)
    digest = hashlib.sha256(source.encode()).hexdigest()
    same = digest.startswith(VERIFIED_SHA256_PREFIX)
    print(f"resolved items.rs sha256 {digest[:16]}: "
          + ("identical to the file tested on defiant" if same
             else "DIFFERENT from the tested file (main or the branch moved): check with Claude before --run"))
    here = os.path.dirname(os.path.abspath(__file__))
    out = os.path.join(here, "resolve.json")
    with open(out, "w") as f:
        json.dump({"observation": data["observation"],
                   "resolutions": [{"token": p["token"], "source": source}]}, f)
    rid = subprocess.run(["manyhands-cli", "id", "new"], capture_output=True, text=True).stdout.split()[-1]
    cmd = ["manyhands-cli", "--json", "--non-interactive", "conflict", "resolve", "--repo", repo,
           "--operation-id", operation, "--input", out, "--request-id", rid]
    print("command:", " ".join(cmd))
    if "--run" in sys.argv:
        if not same:
            sys.exit("not running: the result differs from the tested file")
        done = subprocess.run(cmd, capture_output=True, text=True).stdout
        d = json.loads(done[done.index("{"):])
        print(d["outcome"], d["code"], (d.get("data") or {}).get("commit_oid"),
              (d.get("effects") or {}).get("publication"))


if __name__ == "__main__":
    main()
