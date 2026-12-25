#!/usr/bin/env python3
"""Measure which product code each group of tests covers (Wave 08 Cycle 05,
design Parts B and C).

usage:
  measure.py run --out DIR [--inputs DIR] [-E FILTERSET]
  measure.py report --out DIR [--inputs DIR] [--jobs N] [--fresh]
  measure.py select --out DIR [--inputs DIR] [--aim 95] [--floor 90] [--causes FILE]
  measure.py check --out DIR [--inputs DIR] --list aim|floor [--jobs N] [--causes FILE]

Run it inside Devenv (it does not call `devenv shell` itself); `LLVM_COV` and
`LLVM_PROFDATA` name the LLVM tools. `DIR` lives under target/coverage/.
`--inputs` (default target/coverage/inputs) holds `reference/<artifact>/
junit.xml` (the reference run's files), `inventory/` and `solo.txt`. The
`select` and `check` subcommands (design Part D) are added to `COMMANDS`.

`run` removes target/nextest/regression/junit.xml, then runs

  cargo llvm-cov nextest --profile regression --all-features --locked
      --no-fail-fast --no-report [-E FILTERSET]

with runner.sh as the host's target runner and MANYHANDS_COVERAGE_GROUPS=
DIR/groups and MANYHANDS_COVERAGE_SOLO=INPUTS/solo.txt, so each test's
profile is filed in its group's directory under DIR/groups (runner.sh, group.py).
It refuses uncommitted changes in src/, tests/, Cargo.toml, Cargo.lock and
.config/nextest.toml, a malformed solo list and inputs without reference/RUN
(the reference Build run's id, one line). It writes
DIR/run.json before cargo starts and again after (commit, inputs, reference_run, solo_sha256,
start, end, exit status, the stray default_*.profraw files it moved to
DIR/stray, and each executable's mtime and size), and copies the JUnit file, if the run wrote one
after its start, to DIR/junit.xml. `report` refuses sources (those paths) or inputs other
than run.json's. Its exit status is cargo's (nextest answers 100 when tests failed).
It refuses a DIR whose groups directory already holds a run.

`report` merges the profiles of each candidate group (a group of at least 30
seconds' cost in the reference Windows and macOS runs, or a solo test) and,
together, of each binary's small groups (one kept group per binary), exports
each against the group's test binary and the instrumented manyhands-cli, and
counts covered and instrumented product lines, regions and functions (product
code: product.py). Regions are keyed by file and span and functions by file
and the start of their first region (as llvm-cov groups the instantiations of a
generic function), so one instantiated in several binaries counts once. Each
binary's tally is exported against its group's test binary and the
instrumented manyhands-cli, so it includes the CLI's lines. It writes
DIR/summary.json, DIR/groups.json, DIR/summary.md and DIR/timings.json, and
works under DIR/merged and DIR/export, which it reuses on a rerun unless
`--fresh` is given. At most --jobs LLVM tools run at once (default 2). It
exits 1, after writing its files, when a merge or an export failed (listed
under `errors`).

`select` (design Part D; the pure parts are selection.py) reads `report`'s
summary.json and groups.json, the reference run's JUnit files and the cause
table (cycle-04-causes.json), refuses a src/ or inputs other than the run's
(`check_run`, as `report` does), and writes DIR/selection.json and
DIR/selection.md: an aim list and a floor list of the groups Windows and macOS
skip. It fails when the groups' covered lines do not union to the suite's, when
a cause has a test missing from the reference run for any reason but a gate
(ruling R-E5: a cause all of whose tests are gated off is listed, not failed),
or when a group's filterset clause does not match exactly its group's tests.
`check` applies DIR/restored.json (the review by hand's restorations) to a
list, merges the kept groups' profiles per binary (the ones `report` merged,
under DIR/merged), exports them, restores groups until every covered region of
a platform file is kept (for a lost region, the cheapest excluded group whose own
export holds it, cached per group in DIR/export/<dir>.platform-regions.json) and
the kept regions reach the floor, and writes
DIR/check-<list>.md, DIR/check-<list>.json and DIR/default-filter-<list>.toml
(design Part E's block). Both run in Devenv (`check` needs LLVM_COV and
LLVM_PROFDATA) and read the binaries and exports of the run.

DIR/selection.json
  {"version": 1, "commit": "<the run's>", "aim": 95.0, "floor": 90.0,
   "suite_lines": n, "groups": n, "candidates": n,
   "causes": {"count": n, "single": n,   causes holding one failing test
              "unrepresentable": [{"id", "platform", "title"}],
              "stale_absent": [{"id", "tests"}]},
   "protected": [{"key", "binary",
                  "reasons": [{"kind", "rule": "a" | "b", "count",
                               "examples": [...]}]}],
   "zero_lines_review": ["<key>", ...],   for the review, not protected
   "tests_compared": {"run", "reference_linux", "only_in_run_count",
                      "only_in_reference_count", "only_in_run": [...],
                      "only_in_reference": [...]},     lists cut at 200
   "notes": ["..."],
   "lists": {"aim": LIST, "floor": LIST}}
  LIST = {"target_percent", "kept_lines", "kept_percent", "excluded_count",
          "saved_seconds": {"windows", "macos", "total"},
          "retained": {"protected", "platform-lines", "target", "cause"},
                                        candidates kept, by the condition
                                        that failed first
          "excluded": [{"key", "binary", "kind", "tests": [...],
                        "windows_seconds", "macos_seconds", "seconds",
                        "only_lines",   lines only it covered when excluded
                        "platform_lines",   of those, in platform files: 0
                        "platform_lines_shared", "order"}],   in the order
                                        of exclusion; the floor's list holds
                                        the aim's first
          "causes": [{"id", "platform", "title", "unrepresentable",
                      "kept_tests": [{"binary", "name", "group"}]}]}

DIR/restored.json (written by hand)
  {"restored": [{"list": "aim" | "floor", "key": "<group key>",
                 "reason": "<text>"}]}     a key the list does not exclude
                                        is an error

The JSON shapes of `report` (version 1; `select` and `check` read the first two):

DIR/groups.json
  {"version": 1,
   "groups": [GROUP, ...]}              sorted by key
  GROUP = {"key": "manyhands repository::activity::tests",
                                        group.py's key; a binary's small
                                        groups, kept together, are
                                        "<binary id> *small"
           "binary": "manyhands",       the nextest binary id
           "kind": "module" | "words" | "short" | "solo" | "small",
           "candidate": true | false,   at least 30 seconds, or solo;
                                        false for a small group
           "tests": ["name", ...],      sorted; those of the run
           "cost": 42.1,                Windows + macOS seconds, reference run
           "members": ["key", ...],     small groups only: the groups pooled
           "has_profile": true | false, any profile file in the group's
                                        directory (a small group: in any
                                        member's)
           "executable": "/path",       the test binary (when known)
           "lines": {"src/a.rs": [[10, 14], [20, 20]], ...},
                                        covered product lines per file, as
                                        sorted, inclusive line ranges
           "error": "..."}              only when the merge or export failed

DIR/summary.json
  {"version": 1, "generated": "<UTC time>", "out": "DIR",
   "tests": {"total": 9030, "source": "junit" | "reference-linux",
             "failed": [{"binary", "name", "message"}, ...],
             "stopped": [{"binary", "name", "message"}, ...]},
   "groups": {"total": 2343, "candidates": 681, "small_binaries": 52,
              "no_profile": [{"key", "binary", "tests": <count>,
                              "directory": <the directory exists>}, ...],
              "unfiled_profiles": <profile files in DIR/unfiled>,
              "zero_lines": ["<key>", ...],  groups with profiles and no
                                        covered product line
              "zero_lines_review": [...],  of those, the candidate groups of
                                        binaries that have product code (for
                                        the review by hand: a defect, or free
                                        to exclude)
              "keyless_directories": [{"directory", "profiles"}, ...]},
   "zero_line_binaries": ["<binary id>", ...],  product code instrumented and
                                        none covered
   "test_code_only_binaries": [...],    profiles, no product code instrumented
   "stray_profiles": <default_*.profraw files `run` moved to DIR/stray>,
   "unmeasured_binaries": {"<binary id>": "<why its merge failed>"},
   "suite": TALLY,
   "binaries": {"<binary id>": TALLY, ...},
   "errors": [{"what", "message"}, ...],
   "warnings": ["...", ...]}
  TALLY = {"lines": COUNT, "regions": COUNT, "functions": COUNT}
  COUNT = {"covered": n, "instrumented": n}

A `failed` test has a `failure` or `error` child in DIR/junit.xml; a `stopped`
one is a failure whose message, type or text says it timed out (nextest's
stop). DIR/timings.json lists each LLVM run: {"name", "kind", "seconds",
"max_rss_kb", "exit"}.
"""

import argparse
import concurrent.futures
import datetime
import hashlib
import itertools
import json
import os
import posixpath
import re
import shutil
import subprocess
import sys
import threading
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import causes  # noqa: E402
import group  # noqa: E402
import product  # noqa: E402
import selection  # noqa: E402

COVERAGE_DIRECTORY = Path(__file__).resolve().parent
REPOSITORY = COVERAGE_DIRECTORY.parent.parent
DEFAULT_INPUTS = REPOSITORY / "target" / "coverage" / "inputs"
RUNNER = COVERAGE_DIRECTORY / "runner.sh"
CAUSES_FILE = COVERAGE_DIRECTORY / "cycle-04-causes.json"
UNDER_MEASURED_FILE = COVERAGE_DIRECTORY / "under-measured.json"
# A group costing at least this many seconds is a candidate (design Conventions).
CANDIDATE_SECONDS = 30.0
DEFAULT_JOBS = 2
VERSION = 1
CLI_BINARY = "manyhands-cli"
TIMED_OUT = re.compile(r"time[ds]?[ _-]?out", re.IGNORECASE)
TALLY_KINDS = ("lines", "regions", "functions")


class InputError(Exception):
    """A file or setting that cannot be used."""


# ---------------------------------------------------------------------------
# Line sets and LLVM's output


def to_ranges(lines):
    """Sorted, inclusive `[first, last]` ranges of a set of line numbers."""
    ranges = []
    for line in sorted(lines):
        if ranges and line == ranges[-1][1] + 1:
            ranges[-1][1] = line
        else:
            ranges.append([line, line])
    return ranges


def from_ranges(ranges):
    lines = set()
    for first, last in ranges:
        lines.update(range(first, last + 1))
    return lines


def parse_lcov(text):
    """`{file: {line: count}}` of an lcov export; a line seen twice keeps the
    larger count."""
    files = {}
    current = None
    for line in text.splitlines():
        if line.startswith("SF:"):
            current = files.setdefault(line[3:], {})
        elif line.startswith("DA:") and current is not None:
            fields = line[3:].split(",")
            number, count = int(fields[0]), int(fields[1])
            current[number] = max(count, current.get(number, 0))
        elif line == "end_of_record":
            current = None
    return files


def relative_path(path, root):
    """A path under `root` as a `/`-separated relative path, else None. The
    path is normalized first (`.` and `..` resolved lexically): the SSH
    targets include src/ as `tests/../src/lib.rs`, so their coverage names
    `<root>/tests/../src/...`."""
    root = posixpath.normpath(str(root))
    path = posixpath.normpath(path)
    if path.startswith(root + "/"):
        return path[len(root) + 1 :]
    return None


def ignore_regexes(root):
    """`-ignore-filename-regex` values (POSIX extended) for test files. The
    first does not match `tests/../src/...`, which is product code; the
    paths are normalized and filtered again when they are read."""
    escaped = re.sub(r"([.^$*+?()\[\]{}|\\])", r"\\\1", str(root).rstrip("/"))
    return [
        f"^{escaped}/(tests|examples|benches)/([^.]|\\.[^.]|\\.\\.[^/])",
        f"^{escaped}/src/(.*/)?(tests|test_support)(/|\\.rs$)",
        f"^{escaped}/src/(.*/)?[^/]*_tests(/|\\.rs$)",
    ]


def parse_export(export, root, is_product=None):
    """The regions, functions and test-code lines of a `llvm-cov export
    -format=text` document, for product files only.

    `{"lines": {}, "regions": {file: [[ls, cs, le, ce, covered]]},
    "functions": [[file, first line, first column, covered]],
    "test_lines": {file: [[first, last]]}}`. Only code regions count. The
    lines of a test function's regions are test code, and its regions and the
    function are dropped.
    """
    if is_product is None:
        is_product = product.is_product_path
    regions = {}
    functions = []
    test_lines = {}

    def product_file(path):
        relative = relative_path(path, root)
        return relative if relative is not None and is_product(relative) else None

    for entry in export["data"][0]["functions"]:
        name = entry["name"]
        filenames = entry["filenames"]
        files = [product_file(path) for path in filenames]
        is_test = product.is_test_function(name)
        first_region = None
        for region in entry["regions"]:
            start_line, start_column, end_line, end_column, count, file_id, _, kind = region
            if kind != 0 or file_id >= len(files):
                continue
            file = files[file_id]
            if file is None:
                continue
            if is_test:
                test_lines.setdefault(file, set()).update(range(start_line, end_line + 1))
                continue
            regions.setdefault(file, []).append(
                [start_line, start_column, end_line, end_column, 1 if count > 0 else 0]
            )
            if file_id == 0 and first_region is None:
                first_region = (start_line, start_column)
        if not is_test and files and files[0] is not None and first_region is not None:
            # A function is its file and its first region's start, as llvm-cov
            # groups the instantiations of a generic function.
            functions.append(
                [files[0], first_region[0], first_region[1], 1 if entry.get("count", 0) > 0 else 0]
            )
    return {
        "lines": {},
        "regions": regions,
        "functions": functions,
        "test_lines": {file: to_ranges(lines) for file, lines in test_lines.items()},
    }


def _union_lines(parsed, root, is_product):
    """`{file: (instrumented lines, covered lines)}` of the product files of
    a parsed lcov export. Two records that name one file (`<root>/src/a.rs`
    and `<root>/tests/../src/a.rs`) are unioned."""
    files = {}
    for path, counts in parsed.items():
        relative = relative_path(path, root)
        if relative is None or not is_product(relative):
            continue
        instrumented, covered = files.setdefault(relative, (set(), set()))
        instrumented.update(counts)
        covered.update(line for line, count in counts.items() if count > 0)
    return files


def lcov_lines(parsed, root, is_product):
    """`{file: {"instrumented": ranges, "covered": ranges}}` of the product
    files of a parsed lcov export."""
    return {
        file: {"instrumented": to_ranges(instrumented), "covered": to_ranges(covered)}
        for file, (instrumented, covered) in _union_lines(parsed, root, is_product).items()
    }


def covered_line_ranges(parsed, root, is_product):
    """`{file: covered ranges}` of the product files of a parsed lcov export."""
    return {
        file: to_ranges(covered)
        for file, (_, covered) in _union_lines(parsed, root, is_product).items()
    }


# ---------------------------------------------------------------------------
# Counting


def test_line_sets(raws, spans):
    """`{file: set of lines}` of test code: every binary's test functions'
    lines and the `#[cfg(test)]` item spans of the sources."""
    tests = {}
    for raw in raws.values():
        for file, ranges in raw["test_lines"].items():
            tests.setdefault(file, set()).update(from_ranges(ranges))
    for file, file_spans in spans.items():
        for first, last in file_spans:
            tests.setdefault(file, set()).update(range(first, last + 1))
    return tests


def _tally_sets(raw, tests):
    instrumented = {kind: set() for kind in TALLY_KINDS}
    covered = {kind: set() for kind in TALLY_KINDS}
    for file, entry in raw["lines"].items():
        blocked = tests.get(file, set())
        every = from_ranges(entry["instrumented"]) - blocked
        hit = from_ranges(entry["covered"]) - blocked
        instrumented["lines"].update((file, line) for line in every)
        covered["lines"].update((file, line) for line in hit)
    for file, regions in raw["regions"].items():
        blocked = tests.get(file, set())
        for start_line, start_column, end_line, end_column, hit in regions:
            if start_line in blocked:
                continue
            key = (file, start_line, start_column, end_line, end_column)
            instrumented["regions"].add(key)
            if hit:
                covered["regions"].add(key)
    for file, line, column, hit in raw["functions"]:
        if line in tests.get(file, set()):
            continue
        key = (file, line, column)
        instrumented["functions"].add(key)
        if hit:
            covered["functions"].add(key)
    return instrumented, covered


def _counts(instrumented, covered):
    return {
        kind: {"covered": len(covered[kind]), "instrumented": len(instrumented[kind])}
        for kind in TALLY_KINDS
    }


def assemble(raws, spans):
    """The counts of each binary's raw export and of the whole suite:
    `{"binaries": {id: TALLY}, "suite": TALLY}` over product code."""
    tests = test_line_sets(raws, spans)
    suite_instrumented = {kind: set() for kind in TALLY_KINDS}
    suite_covered = {kind: set() for kind in TALLY_KINDS}
    binaries = {}
    for binary in sorted(raws):
        instrumented, covered = _tally_sets(raws[binary], tests)
        binaries[binary] = _counts(instrumented, covered)
        for kind in TALLY_KINDS:
            suite_instrumented[kind] |= instrumented[kind]
            suite_covered[kind] |= covered[kind]
    return {"binaries": binaries, "suite": _counts(suite_instrumented, suite_covered)}


def product_lines(covered, test_lines, product_files):
    """A group's covered lines as `{file: ranges}`: product files only, test
    code removed."""
    lines = {}
    for file, numbers in covered.items():
        if file not in product_files:
            continue
        kept = set(numbers) - test_lines.get(file, set())
        if kept:
            lines[file] = to_ranges(kept)
    return lines


def percent(count):
    if not count["instrumented"]:
        return "n/a"
    return f"{100.0 * count['covered'] / count['instrumented']:.1f}%"


# ---------------------------------------------------------------------------
# Inputs: JUnit files, costs and groups


def read_junit(path):
    """The tests that ran, as `{"binary", "name", "seconds", "status",
    "message"}` (status `passed`, `failed` or `stopped`). A skipped test did not
    run; a flaky one that passed on a retry passed."""
    try:
        root = ElementTree.parse(path).getroot()
    except (OSError, ElementTree.ParseError) as error:
        raise InputError(f"{path}: {error}") from None
    if root.tag not in ("testsuites", "testsuite"):
        raise InputError(f"{path}: not a JUnit file (root `{root.tag}`)")
    cases = []
    for case in root.iter("testcase"):
        name, binary = case.get("name"), case.get("classname")
        if not name or not binary:
            raise InputError(f"{path}: a testcase without a name or classname")
        if case.find("skipped") is not None:
            continue
        status, message = "passed", ""
        for child in case:
            if child.tag in ("failure", "error"):
                message = child.get("message") or (child.text or "").strip()
                text = " ".join([child.get("message") or "", child.get("type") or "", child.text or ""])
                status = "stopped" if TIMED_OUT.search(text) else "failed"
                break
        try:
            seconds = float(case.get("time") or 0)
        except ValueError:
            raise InputError(f"{path}: time of {name} is not a number") from None
        cases.append(
            {"binary": binary, "name": name, "seconds": seconds, "status": status, "message": message}
        )
    return cases


def reference_files(reference):
    return sorted(Path(reference).glob("*/junit.xml"))


def read_costs(reference):
    """`{(binary, name): seconds}`: a test's Windows plus macOS seconds in the
    reference run (partitions read together; Linux's times do not count)."""
    costs = {}
    found = False
    for path in reference_files(reference):
        artifact = path.parent.name
        if "windows" not in artifact and "apple-darwin" not in artifact:
            continue
        found = True
        for case in read_junit(path):
            key = (case["binary"], case["name"])
            costs[key] = costs.get(key, 0.0) + case["seconds"]
    if not found:
        raise InputError(f"{reference}: no Windows or macOS junit.xml under it")
    return costs


LINUX_ARTIFACT = re.compile(r"junit-x86_64-unknown-linux-gnu(-\d+of\d+)?")


def is_linux_artifact(artifact):
    """Whether a reference directory is Linux x86_64's artifact, unsplit or one
    of its `<k>of<n>` partitions; aarch64's, like any other, is not."""
    return LINUX_ARTIFACT.fullmatch(artifact) is not None


def read_reference_linux(reference):
    """Every case of Linux x86_64's artifact, its partitions together."""
    cases = []
    found = False
    for path in reference_files(reference):
        if is_linux_artifact(path.parent.name):
            found = True
            cases.extend(read_junit(path))
    if not found:
        raise InputError(f"{reference}: no Linux x86_64 junit.xml under it")
    return cases


def partition_groups(tests, solo, costs, threshold=CANDIDATE_SECONDS):
    """Every group of `tests` (`(binary, name)` pairs) as `{"key", "binary",
    "kind", "tests", "cost", "candidate"}`, sorted by key."""
    groups = {}
    for binary, name in tests:
        key = group.group_key(binary, name, solo)
        entry = groups.setdefault(
            key,
            {
                "key": key,
                "binary": binary,
                "kind": group.group_kind(binary, name, solo),
                "tests": [],
                "cost": 0.0,
            },
        )
        entry["tests"].append(name)
        entry["cost"] += costs.get((binary, name), 0.0)
    for entry in groups.values():
        entry["tests"].sort()
        entry["candidate"] = entry["kind"] == "solo" or entry["cost"] >= threshold
    return [groups[key] for key in sorted(groups)]


def pool_small(groups):
    """The candidates, and each binary's other groups together as one kept
    group `<binary> *small` (kind `small`, listing its members)."""
    pooled = [entry for entry in groups if entry["candidate"]]
    small = {}
    for entry in groups:
        if entry["candidate"]:
            continue
        kept = small.setdefault(
            entry["binary"],
            {
                "key": group.small_key(entry["binary"]),
                "binary": entry["binary"],
                "kind": "small",
                "tests": [],
                "cost": 0.0,
                "candidate": False,
                "members": [],
            },
        )
        kept["tests"].extend(entry["tests"])
        kept["cost"] += entry["cost"]
        kept["members"].append(entry["key"])
    for kept in small.values():
        kept["tests"].sort()
        kept["members"].sort()
    pooled.extend(small.values())
    return sorted(pooled, key=lambda entry: entry["key"])


def build_groups(tests, solo, costs, threshold=CANDIDATE_SECONDS):
    return pool_small(partition_groups(tests, solo, costs, threshold))


def scan_group_directories(groups_directory):
    """`{key: {"directory", "executable", "profiles"}}` of the group
    directories that runner.sh made (those with a `key` file)."""
    found = {}
    groups_directory = Path(groups_directory)
    if not groups_directory.is_dir():
        return found
    for directory in sorted(groups_directory.iterdir()):
        key_file = directory / "key"
        if not directory.is_dir() or not key_file.is_file():
            continue
        key = key_file.read_text(encoding="utf-8").strip()
        binary_file = directory / "binary"
        executable = (
            binary_file.read_text(encoding="utf-8").strip() if binary_file.is_file() else None
        )
        found[key] = {
            "directory": directory,
            "executable": executable or None,
            "profiles": sorted(directory.glob("*.profraw")),
        }
    return found


def keyless_directories(groups_directory):
    """Group directories that hold profiles but no `key` file (runner.sh's
    second group.py call failed): `[{"directory", "profiles"}]`."""
    found = []
    groups_directory = Path(groups_directory)
    if groups_directory.is_dir():
        for directory in sorted(groups_directory.iterdir()):
            if directory.is_dir() and not (directory / "key").is_file():
                profiles = len(list(directory.glob("*.profraw")))
                if profiles:
                    found.append({"directory": str(directory), "profiles": profiles})
    return found


def groups_without_profile(groups, found):
    """The groups whose directory holds no profile file (or is missing)."""
    missing = []
    for entry in groups:
        directory = found.get(entry["key"])
        if directory is not None and directory["profiles"]:
            continue
        missing.append(
            {
                "key": entry["key"],
                "binary": entry["binary"],
                "tests": len(entry["tests"]),
                "directory": directory is not None,
            }
        )
    return missing


# ---------------------------------------------------------------------------
# The run


def parse_host_triple(text):
    for line in text.splitlines():
        if line.startswith("host:"):
            return line.split(":", 1)[1].strip()
    raise InputError("`rustc -vV` names no host")


def runner_variable(triple):
    return "CARGO_TARGET_" + triple.upper().replace("-", "_") + "_RUNNER"


def plan_run(out, inputs, filterset, host_triple, cwd, environ):
    """The command and environment of `run`, with `DIR` made absolute."""
    out = Path(cwd) / out if not Path(out).is_absolute() else Path(out)
    inputs = Path(cwd) / inputs if not Path(inputs).is_absolute() else Path(inputs)
    argv = [
        "cargo", "llvm-cov", "nextest", "--profile", "regression", "--all-features",
        "--locked", "--no-fail-fast", "--no-report",
    ]
    if filterset:
        argv += ["-E", filterset]
    env = dict(environ)
    env[runner_variable(host_triple)] = str(RUNNER)
    env["MANYHANDS_COVERAGE_GROUPS"] = str(out / "groups")
    env["MANYHANDS_COVERAGE_SOLO"] = str(inputs / "solo.txt")
    env["MANYHANDS_COVERAGE_PYTHON"] = sys.executable
    return {"out": out, "inputs": inputs, "argv": argv, "env": env}


def _now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")


def _git_head():
    done = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=REPOSITORY, capture_output=True, text=True
    )
    return done.stdout.strip() if done.returncode == 0 else None


def _git(repository, *arguments):
    done = subprocess.run(
        ["git", "-C", str(repository), *arguments], capture_output=True, text=True
    )
    return done.returncode, done.stdout


# What a measurement measures: the product's sources, the tests that ran, and
# the manifest, lock file and nextest profile that built and selected them.
MEASURED_PATHS = ("src", "tests", "Cargo.toml", "Cargo.lock", ".config/nextest.toml")

# The nextest profile gains the smaller set's block only after a measurement
# (selection.toml_block); it does not belong to what the measurement ran, so
# the comparison with the run's commit stops reading the profile there.
PROFILE_PATH = ".config/nextest.toml"
PROFILE_BLOCK_START = "# The smaller Windows and macOS set"


def source_changes(repository):
    """The measured files (MEASURED_PATHS) with uncommitted changes
    (untracked included)."""
    status, output = _git(
        repository, "status", "--porcelain", "--untracked-files=all", "--", *MEASURED_PATHS
    )
    if status != 0:
        raise InputError(f"{repository}: git status failed")
    return [line[3:] for line in output.splitlines()]


def _profile_before_block(text):
    """The nextest profile without the smaller set's block and what follows."""
    kept = []
    for line in text.splitlines(keepends=True):
        if line.startswith(PROFILE_BLOCK_START):
            break
        kept.append(line)
    return "".join(kept).rstrip()


def measured_changes(repository, commit):
    """The measured files that differ between `commit` and HEAD, the nextest
    profile's block aside."""
    status, output = _git(repository, "diff", "--name-only", commit, "HEAD", "--", *MEASURED_PATHS)
    if status != 0:
        raise InputError(f"git diff against {commit} failed")
    changed = output.split()
    if PROFILE_PATH in changed:
        texts = []
        for revision in (commit, "HEAD"):
            found, text = _git(repository, "show", f"{revision}:{PROFILE_PATH}")
            texts.append(_profile_before_block(text if found == 0 else ""))
        if texts[0] == texts[1]:
            changed.remove(PROFILE_PATH)
    return changed


def solo_checksum(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def check_solo(path):
    """The solo list before a run: a bad line would make every group.py call
    fail and file every test's profile under `unfiled/`."""
    if not Path(path).is_file():
        raise InputError(f"{path}: no solo list; see the plan's Task 0")
    return _load_solo(path)


def read_reference_run(inputs):
    """The id of the Build run whose JUnit files `inputs/reference/` holds,
    from `inputs/reference/RUN` (one line, written when the inputs are made)."""
    path = Path(inputs) / "reference" / "RUN"
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        raise InputError(
            f"{path}: no reference run id; write the Build run's id there (one line), "
            "since the filter's header names the run its seconds come from"
        ) from None
    lines = text.split()
    if len(lines) != 1 or not lines[0].isdigit():
        raise InputError(f"{path}: it must hold the reference Build run's numeric id on one line")
    return lines[0]


def reference_run_id(run, inputs):
    """The reference run of a measurement: run.json's `reference_run`, else
    (a run.json made before the field) the inputs' `reference/RUN`."""
    recorded = run.get("reference_run")
    return str(recorded) if recorded else read_reference_run(inputs)


def check_run(out, requested_inputs, repository=None, warnings=None):
    """What `report` may rely on: `out`'s run.json says which commit and
    inputs the run used. Refuses when the measured files (MEASURED_PATHS) are
    dirty or differ from the run's commit, when `--inputs` names other inputs, or when solo.txt
    changed. Returns the inputs to use. There is no override: a run is made by
    `run`, so a report of other sources or inputs is a different measurement."""
    repository = REPOSITORY if repository is None else repository
    run_file = Path(out) / "run.json"
    if not run_file.is_file():
        raise InputError(f"{run_file}: no run.json; `run` writes it")
    try:
        run = json.loads(run_file.read_text(encoding="utf-8"))
    except ValueError as error:
        raise InputError(f"{run_file}: {error}") from None
    inputs = Path(run.get("inputs") or "")
    if not run.get("inputs") or not run.get("commit"):
        raise InputError(f"{run_file}: it names no commit or inputs")
    if requested_inputs is not None and Path(requested_inputs).resolve() != inputs.resolve():
        raise InputError(f"the run used the inputs {inputs}, not {requested_inputs}")
    solo = inputs / "solo.txt"
    if not solo.is_file() or solo_checksum(solo) != run.get("solo_sha256"):
        raise InputError(f"{solo} is not the solo list that the run used")
    if _git(repository, "cat-file", "-e", f"{run['commit']}^{{commit}}")[0] != 0:
        raise InputError(f"the run's commit {run['commit']} is not in {repository}")
    dirty = source_changes(repository)
    if dirty:
        raise InputError(
            f"uncommitted changes in {', '.join(dirty[:3])}; the run measured {run['commit']}"
        )
    changed = measured_changes(repository, run["commit"])
    if changed:
        raise InputError(
            f"{', '.join(changed[:3])}{', ...' if len(changed) > 3 else ''} differs from the run's "
            f"commit {run['commit']}; check that commit out, or run again"
        )
    recorded = run.get("executables")
    if recorded is None:
        if warnings is not None:
            warnings.append("run.json records no executables: whether the test binaries changed since the run is not checked")
    else:
        changed = changed_executables(recorded)
        if changed:
            raise InputError(
                "binaries changed since the run (profiles would be exported against other code): "
                + ", ".join(f"{path} ({reason})" for path, reason in changed[:3])
            )
    return inputs


def collect_stray(repository, out):
    """Moves the `default_*.profraw` files that children with a cleared
    environment wrote into the repository root to `out`/stray; returns how
    many."""
    stray = sorted(Path(repository).glob("default_*.profraw"))
    if stray:
        (Path(out) / "stray").mkdir(parents=True, exist_ok=True)
    for path in stray:
        shutil.move(str(path), str(Path(out) / "stray" / path.name))
    return len(stray)


def snapshot_executables(paths):
    """`{path: {"mtime_ns", "size"}}` of the executables that exist."""
    snapshot = {}
    for path in sorted(set(paths)):
        try:
            info = os.stat(path)
        except OSError:
            continue
        snapshot[path] = {"mtime_ns": info.st_mtime_ns, "size": info.st_size}
    return snapshot


def changed_executables(recorded):
    """`[(path, reason)]` of the recorded executables that are missing or
    differ in modification time or size."""
    changed = []
    for path, was in recorded.items():
        try:
            info = os.stat(path)
        except OSError:
            changed.append((path, "missing"))
            continue
        if info.st_mtime_ns != was["mtime_ns"] or info.st_size != was["size"]:
            changed.append((path, "modified or resized"))
    return changed


def read_run(out):
    try:
        return json.loads((Path(out) / "run.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def command_run(args):
    inputs = Path(args.inputs)
    done = subprocess.run(["rustc", "-vV"], capture_output=True, text=True)
    if done.returncode != 0:
        raise InputError(f"`rustc -vV` failed: {done.stderr.strip()}")
    plan = plan_run(
        Path(args.out), inputs, args.filterset, parse_host_triple(done.stdout), Path.cwd(), os.environ
    )
    out = plan["out"]
    solo_file = plan["inputs"] / "solo.txt"
    check_solo(solo_file)
    reference_run = read_reference_run(plan["inputs"])
    dirty = source_changes(REPOSITORY)
    if dirty:
        raise InputError(
            f"uncommitted changes in {', '.join(dirty[:3])}: commit them first, so that "
            "the run's commit says what it measured"
        )
    groups = out / "groups"
    if groups.exists() and any(groups.iterdir()):
        raise InputError(f"{out} already holds a run; use a new --out")
    out.mkdir(parents=True, exist_ok=True)
    junit = REPOSITORY / "target" / "nextest" / "regression" / "junit.xml"
    junit.unlink(missing_ok=True)
    start, started = time.time(), _now()
    record = {
        "version": VERSION,
        "commit": _git_head(),
        "inputs": str(plan["inputs"]),
        "solo_sha256": solo_checksum(solo_file),
        "reference_run": reference_run,
        "filterset": args.filterset,
        "argv": plan["argv"],
        "start": started,
        "end": None,
        "exit_status": None,
        "junit": False,
    }
    # Written first: a run that is killed still says what it measured.
    (out / "run.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    status = subprocess.run(plan["argv"], cwd=REPOSITORY, env=plan["env"]).returncode
    copied = junit.is_file() and junit.stat().st_mtime >= start
    if copied:
        shutil.copyfile(junit, out / "junit.xml")
    stray = collect_stray(REPOSITORY, out)
    executables = [entry["executable"] for entry in scan_group_directories(groups).values() if entry["executable"]]
    executables.append(str(_target_directory() / "llvm-cov-target" / "debug" / CLI_BINARY))
    record.update(
        {
            "end": _now(),
            "exit_status": status,
            "junit": copied,
            "stray_profiles": stray,
            "executables": snapshot_executables(executables),
        }
    )
    (out / "run.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return status


# ---------------------------------------------------------------------------
# The report


def merge_argv(profdata, list_file, output):
    # The default failure mode: an invalid input (a profile file cut short by
    # a killed process) fails the merge, which is recorded; it is not skipped.
    return [profdata, "merge", "-sparse", f"-input-files={list_file}", "-o", str(output)]


def export_argv(cov, profdata, objects, form, ignore):
    argv = [cov, "export", f"-instr-profile={profdata}", f"-format={form}"]
    if form == "lcov":
        argv.append("-skip-functions")
    argv += [f"-ignore-filename-regex={regex}" for regex in ignore]
    argv.append(str(objects[0]))
    for extra in objects[1:]:
        argv += ["-object", str(extra)]
    return argv


class Tools:
    """The LLVM tools, the job pool's limit, and the record of each run."""

    def __init__(self, cov, profdata, logs):
        self.cov, self.profdata, self.logs = cov, profdata, Path(logs)
        self.timings = []
        self.lock = threading.Lock()
        self.logs.mkdir(parents=True, exist_ok=True)

    def run(self, name, kind, argv, stdout=None):
        """Runs a tool; `stdout` (a path) is written whole or not at all.
        Returns the output path. Raises InputError on a failure."""
        log = self.logs / f"{name}.log"
        partial = Path(f"{stdout}.partial") if stdout else None
        started = time.monotonic()
        with open(partial if partial else os.devnull, "wb") as output, open(log, "wb") as errors:
            process = subprocess.Popen(argv, stdout=output, stderr=errors)
            _, status, usage = os.wait4(process.pid, 0)
            process.returncode = os.waitstatus_to_exitcode(status)
        seconds = time.monotonic() - started
        with self.lock:
            self.timings.append(
                {
                    "name": name,
                    "kind": kind,
                    "seconds": round(seconds, 2),
                    "max_rss_kb": usage.ru_maxrss,
                    "exit": process.returncode,
                }
            )
        if process.returncode != 0:
            if partial:
                partial.unlink(missing_ok=True)
            raise InputError(f"{kind} failed with status {process.returncode}; see {log}")
        # A mismatch warning means profiles of other binaries than the
        # exported ones (C-7): the figures would be wrong, so it is an error.
        if re.search(rb"mismatch", log.read_bytes(), re.IGNORECASE):
            if partial:
                partial.unlink(missing_ok=True)
            raise InputError(f"{kind} warned of a mismatch between profile and binary; see {log}")
        if partial:
            partial.replace(stdout)
        return stdout


def llvm_tools(out):
    cov, profdata = os.environ.get("LLVM_COV"), os.environ.get("LLVM_PROFDATA")
    if not cov or not profdata:
        raise InputError("LLVM_COV and LLVM_PROFDATA are not set; run inside `devenv shell`")
    return Tools(cov, profdata, Path(out) / "logs")


def _target_directory():
    return Path(os.environ.get("CARGO_TARGET_DIR") or REPOSITORY / "target")


def load_cases(out, inputs):
    junit = Path(out) / "junit.xml"
    if junit.is_file():
        return read_junit(junit), "junit", []
    cases = read_reference_linux(Path(inputs) / "reference")
    return cases, "reference-linux", [
        f"{junit} is missing: the tests are the reference run's Linux tests, and failed or stopped tests are unknown"
    ]


def _cached(path, fresh, compute):
    path = Path(path)
    if not fresh and path.is_file():
        return json.loads(path.read_text(encoding="utf-8"))
    value = compute()
    path.parent.mkdir(parents=True, exist_ok=True)
    partial = Path(f"{path}.partial")
    partial.write_text(json.dumps(value, separators=(",", ":")), encoding="utf-8")
    partial.replace(path)
    return value


def _run_all(jobs, items, function):
    """Applies `function` to each item with at most `jobs` at once; returns
    `[(item, result or None, error or None)]` in order."""
    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        futures = [(item, pool.submit(function, item)) for item in items]
        for item, future in futures:
            try:
                results.append((item, future.result(), None))
            except Exception as error:  # one failed export must not end the report
                results.append((item, None, str(error) or type(error).__name__))
    return results


def build_report(out, inputs, jobs, fresh, tools, warnings=None):
    """Merges, exports and counts; returns `(summary, groups)` dictionaries."""
    out = Path(out)
    errors, warnings = [], list(warnings or [])
    solo = _load_solo(Path(inputs) / "solo.txt")
    cases, source, notes = load_cases(out, inputs)
    warnings.extend(notes)
    costs = read_costs(Path(inputs) / "reference")
    everything = partition_groups([(c["binary"], c["name"]) for c in cases], solo, costs)
    pooled = pool_small(everything)
    found = scan_group_directories(out / "groups")
    for key in sorted(set(found) - {entry["key"] for entry in everything}):
        warnings.append(f"the directory of group `{key}` holds no test of the run")

    keyless = keyless_directories(out / "groups")
    if keyless:
        warnings.append(
            f"{len(keyless)} group directories hold profiles but no `key` file (runner.sh's key "
            "step failed), so their coverage is in no group: "
            + ", ".join(entry["directory"] for entry in keyless[:3])
        )
    stray = read_run(out).get("stray_profiles") or 0
    unfiled = sorted((out / "unfiled").glob("*.profraw"))
    if unfiled:
        warnings.append(
            f"{len(unfiled)} profile files are in {out / 'unfiled'}: runner.sh could not name "
            "their group (a bad solo list?), so their coverage is in no group"
        )

    analysis = product.analyse(REPOSITORY)
    product_files = set(analysis.product_files)
    root = str(REPOSITORY)
    ignore = ignore_regexes(root)
    cli = _target_directory() / "llvm-cov-target" / "debug" / CLI_BINARY
    cli_objects = [str(cli)] if cli.is_file() else []
    if not cli_objects:
        warnings.append(f"{cli} not found: the CLI's own lines are not exported")

    merged, exported = out / "merged", out / "export"
    merged.mkdir(parents=True, exist_ok=True)

    # What each pooled group is made of.
    unit = {}
    for entry in pooled:
        members = entry.get("members") or [entry["key"]]
        profiles, executable = [], None
        for member in members:
            directory = found.get(member)
            if directory is None:
                continue
            profiles.extend(directory["profiles"])
            executable = executable or directory["executable"]
        unit[entry["key"]] = {"profiles": profiles, "executable": executable}

    def merge_to(name, listing, output):
        """Merges into `output` through a partial file, so a merge that fails
        or is killed leaves no profile, and `--fresh` never keeps an old one."""
        if fresh:
            output.unlink(missing_ok=True)
        elif output.is_file():
            return output
        partial = Path(f"{output}.partial")
        partial.unlink(missing_ok=True)
        try:
            tools.run(name, "merge", merge_argv(tools.profdata, listing, partial))
        except BaseException:
            partial.unlink(missing_ok=True)
            raise
        partial.replace(output)
        return output

    def merge_group(key):
        output = merged / f"{group.directory_name(key)}.profdata"
        listing = Path(f"{output}.list")
        listing.write_text("\n".join(str(p) for p in unit[key]["profiles"]) + "\n", encoding="utf-8")
        return merge_to(f"merge-{group.directory_name(key)}", listing, output)

    with_profile = [key for key in unit if unit[key]["profiles"]]
    group_profiles, merge_errors = {}, {}
    for key, result, error in _run_all(jobs, with_profile, merge_group):
        if error:
            merge_errors[key] = error
            errors.append({"what": f"merge {key}", "message": error})
        else:
            group_profiles[key] = result

    # One merged profile per binary, from its groups'.
    binaries = {}
    for entry in pooled:
        if entry["key"] in group_profiles:
            binaries.setdefault(entry["binary"], []).append(entry["key"])

    def binary_executable(binary):
        for key in binaries[binary]:
            if unit[key]["executable"]:
                return unit[key]["executable"]
        return None

    def merge_binary(binary):
        output = merged / f"{group.directory_name(group.binary_key(binary))}.profdata"
        listing = Path(f"{output}.list")
        listing.write_text(
            "\n".join(str(group_profiles[key]) for key in binaries[binary]) + "\n", encoding="utf-8"
        )
        return merge_to(f"merge-{group.directory_name(group.binary_key(binary))}", listing, output)

    binary_profiles, unmeasured = {}, {}
    for binary, result, error in _run_all(jobs, sorted(binaries), merge_binary):
        if error:
            unmeasured[binary] = error
            errors.append({"what": f"merge binary {binary}", "message": error})
        else:
            binary_profiles[binary] = result

    def objects_of(executable):
        objects = [executable] + [path for path in cli_objects if path != executable]
        return objects

    def export_group(key):
        name = group.directory_name(key)

        def compute():
            executable = unit[key]["executable"]
            if not executable or not Path(executable).exists():
                raise InputError(f"the test binary of {key} is missing ({executable})")
            text = tools.run(
                f"export-{name}", "export-lcov",
                export_argv(tools.cov, group_profiles[key], objects_of(executable), "lcov", ignore),
                stdout=exported / f"{name}.lcov",
            )
            parsed = parse_lcov(Path(text).read_text(encoding="utf-8", errors="replace"))
            Path(text).unlink()
            return covered_line_ranges(parsed, root, product_files.__contains__)

        return _cached(exported / f"{name}.lines.json", fresh, compute)

    def export_binary(binary):
        name = group.directory_name(group.binary_key(binary))

        def compute():
            executable = binary_executable(binary)
            if not executable or not Path(executable).exists():
                raise InputError(f"the test binary of {binary} is missing ({executable})")
            objects = objects_of(executable)
            profile = binary_profiles[binary]
            lcov = tools.run(
                f"export-{name}-lcov", "export-lcov",
                export_argv(tools.cov, profile, objects, "lcov", ignore),
                stdout=exported / f"{name}.lcov",
            )
            lines = lcov_lines(
                parse_lcov(Path(lcov).read_text(encoding="utf-8", errors="replace")),
                root, product_files.__contains__,
            )
            Path(lcov).unlink()
            text = tools.run(
                f"export-{name}-text", "export-text",
                export_argv(tools.cov, profile, objects, "text", ignore),
                stdout=exported / f"{name}.json",
            )
            with open(text, encoding="utf-8", errors="replace") as handle:
                raw = parse_export(json.load(handle), root, product_files.__contains__)
            Path(text).unlink()
            raw["lines"] = lines
            return raw

        return _cached(exported / f"{name}.raw.json", fresh, compute)

    exported.mkdir(parents=True, exist_ok=True)
    work = [("group", key) for key in sorted(group_profiles)] + [
        ("binary", binary) for binary in sorted(binary_profiles)
    ]
    covered_lines, raws, export_errors = {}, {}, {}
    for (kind, name), result, error in _run_all(
        jobs, work, lambda item: export_group(item[1]) if item[0] == "group" else export_binary(item[1])
    ):
        if error:
            errors.append({"what": f"export {name}", "message": error})
            if kind == "group":
                export_errors[name] = error
        elif kind == "group":
            covered_lines[name] = result
        else:
            raws[name] = result

    totals = assemble(raws, analysis.test_spans)
    tests = test_line_sets(raws, analysis.test_spans)
    groups_out = []
    for entry in pooled:
        key = entry["key"]
        item = {
            "key": key,
            "binary": entry["binary"],
            "kind": entry["kind"],
            "candidate": entry["candidate"],
            "tests": entry["tests"],
            "cost": round(entry["cost"], 3),
        }
        if "members" in entry:
            item["members"] = entry["members"]
        item["has_profile"] = bool(unit[key]["profiles"])
        if unit[key]["executable"]:
            item["executable"] = unit[key]["executable"]
        item["lines"] = product_lines(
            {file: from_ranges(ranges) for file, ranges in covered_lines.get(key, {}).items()},
            tests,
            product_files,
        )
        # A group whose merge or export failed has no lines to give: say so,
        # so that a selection never reads it as a group that covers nothing.
        if key in merge_errors:
            item["error"] = f"merge failed: {merge_errors[key]}"
        elif key in export_errors:
            item["error"] = export_errors[key]
        groups_out.append(item)

    # A binary with profiles whose product code is not instrumented at all is
    # test code only (expected, as editor_feasibility). One whose product code
    # is instrumented but never covered, and a group with profiles and no
    # covered product line, point at a filtering defect (T-1) or at a group
    # that is free to exclude: both go to the review by hand.
    test_code_only = sorted(
        binary
        for binary in binary_profiles
        if binary in totals["binaries"] and totals["binaries"][binary]["lines"]["instrumented"] == 0
    )
    zero_line_binaries = sorted(
        binary
        for binary in binary_profiles
        if binary in totals["binaries"]
        and totals["binaries"][binary]["lines"]["instrumented"] > 0
        and totals["binaries"][binary]["lines"]["covered"] == 0
    )
    zero_item = [
        item for item in groups_out
        if item["has_profile"] and "error" not in item and not item["lines"]
    ]
    zero_lines = [item["key"] for item in zero_item]
    zero_review = [
        item["key"] for item in zero_item
        if item["candidate"] and item["binary"] not in test_code_only
    ]
    if zero_review or zero_line_binaries:
        warnings.append(
            f"{len(zero_review)} candidate groups and {len(zero_line_binaries)} binaries have "
            "profiles but cover no product line: a filtering defect is likelier than a test that "
            "covers nothing"
        )

    summary = {
        "version": VERSION,
        "generated": _now(),
        "out": str(out),
        "tests": {
            "total": len(cases),
            "source": source,
            "failed": [
                {"binary": c["binary"], "name": c["name"], "message": c["message"]}
                for c in cases if c["status"] == "failed"
            ],
            "stopped": [
                {"binary": c["binary"], "name": c["name"], "message": c["message"]}
                for c in cases if c["status"] == "stopped"
            ],
        },
        "groups": {
            "total": len(everything),
            "candidates": sum(1 for entry in everything if entry["candidate"]),
            "small_binaries": sum(1 for entry in pooled if entry["kind"] == "small"),
            "no_profile": groups_without_profile(everything, found),
            "unfiled_profiles": len(unfiled),
            "zero_lines": zero_lines,
            "zero_lines_review": zero_review,
            "keyless_directories": keyless,
        },
        "zero_line_binaries": zero_line_binaries,
        "test_code_only_binaries": test_code_only,
        "stray_profiles": stray,
        "unmeasured_binaries": unmeasured,
        "suite": totals["suite"],
        "binaries": totals["binaries"],
        "errors": errors,
        "warnings": warnings,
    }
    return summary, {"version": VERSION, "groups": groups_out}


def _load_solo(path):
    try:
        return group.load_solo(path)
    except group.SoloError as error:
        raise InputError(str(error)) from None


def render_summary(summary):
    """The Markdown `summary.md`."""
    lines = ["# Coverage baseline", "", f"Generated {summary['generated']}.", ""]
    lines += ["## The whole suite (product code)", "", "| | covered | instrumented | |", "| --- | ---: | ---: | ---: |"]
    for kind in TALLY_KINDS:
        count = summary["suite"][kind]
        lines.append(f"| {kind} | {count['covered']} | {count['instrumented']} | {percent(count)} |")
    tests = summary["tests"]
    groups = summary["groups"]
    lines += [
        "",
        f"{tests['total']} tests ({tests['source']}) in {groups['total']} groups: "
        f"{groups['candidates']} candidates, and the small groups of "
        f"{groups['small_binaries']} binaries kept together.",
        "",
        "## Each binary",
        "",
        "| binary | lines | regions | functions |",
        "| --- | ---: | ---: | ---: |",
    ]
    for binary, tally in sorted(summary["binaries"].items()):
        cells = " | ".join(
            f"{tally[kind]['covered']}/{tally[kind]['instrumented']} ({percent(tally[kind])})"
            for kind in TALLY_KINDS
        )
        lines.append(f"| {binary} | {cells} |")
    for title, entries in (("Failed tests", tests["failed"]), ("Stopped tests", tests["stopped"])):
        lines += ["", f"## {title} ({len(entries)})", ""]
        lines += [f"- {entry['binary']} {entry['name']}" for entry in entries] or ["None."]
    missing = groups["no_profile"]
    lines += ["", f"## Groups that left no profile ({len(missing)})", ""]
    lines += [
        f"- {entry['key']} ({entry['tests']} tests"
        + ("" if entry["directory"] else ", no directory")
        + ")"
        for entry in missing
    ] or ["None."]
    lines += [
        "",
        "## Known classes of loss",
        "",
        "- Not measurable on stable Rust: doctests and branch coverage (F-4).",
        "- A profile is written by an `atexit` handler, so a process ended by a signal, "
        "`_exit` or `abort` writes none (F-6): its coverage is missing from its group.",
        "- The factory's sandbox starts its command with a cleared environment, so an "
        "instrumented child there does not see `LLVM_PROFILE_FILE` and writes its profile "
        "elsewhere or none (F-6).",
        f"- Children started with a cleared environment wrote {summary['stray_profiles']} stray "
        "`default_*.profraw` files into the repository root; `run` moved them to `stray/`, "
        "and their coverage is in no group (F-6).",
        "- A relative profile path would be lost in the temporary homes the tests start "
        "children in (F-6); the runner's path is absolute, so this does not apply here.",
        "- A single lost profile inside a pooled group cannot be seen (R-7).",
        "- A binary's tally counts its test binary and the instrumented manyhands-cli, so "
        "it includes the CLI's lines; the suite's counts do not count a line twice.",
    ]
    if groups["zero_lines_review"] or summary["zero_line_binaries"]:
        lines += [
            "",
            "## Profiles that cover no product line (check the filtering)",
            "",
            "A candidate group here covers no product line: either a filtering defect, or a group "
            "that is free to exclude. Review each by hand before the selection.",
        ]
        lines += [f"- group {key}" for key in groups["zero_lines_review"]]
        lines += [f"- binary {binary} (product code instrumented, none covered)" for binary in summary["zero_line_binaries"]]
    if summary["test_code_only_binaries"]:
        lines += ["", "## Binaries whose code is all test code (expected)", ""]
        lines += [f"- {binary}" for binary in summary["test_code_only_binaries"]]
    for entry in groups["keyless_directories"]:
        lines += ["", f"- {entry['directory']} ({entry['profiles']} profile files, no `key` file): in no group"]
    if groups["unfiled_profiles"]:
        lines += ["", f"{groups['unfiled_profiles']} profile files are in `unfiled/` (no group)."]
    if summary["unmeasured_binaries"]:
        lines += ["", "## Binaries left out of the counts (their merge failed)", ""]
        lines += [f"- {binary}: {message}" for binary, message in sorted(summary["unmeasured_binaries"].items())]
    if summary["errors"]:
        lines += ["", "## Errors", ""] + [f"- {e['what']}: {e['message']}" for e in summary["errors"]]
    if summary["warnings"]:
        lines += ["", "## Warnings", ""] + [f"- {w}" for w in summary["warnings"]]
    return "\n".join(lines) + "\n"


def command_report(args):
    out = Path(args.out).resolve()
    if not out.is_dir():
        raise InputError(f"{out}: not a directory; `run` first")
    notes = []
    inputs = check_run(out, args.inputs, warnings=notes)
    tools = llvm_tools(out)
    summary, groups = build_report(out, inputs, args.jobs, args.fresh, tools, notes)
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    (out / "groups.json").write_text(json.dumps(groups, separators=(",", ":")) + "\n", encoding="utf-8")
    (out / "summary.md").write_text(render_summary(summary), encoding="utf-8")
    (out / "timings.json").write_text(json.dumps(tools.timings, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {out}/summary.json, groups.json, summary.md and timings.json")
    return 1 if summary["errors"] else 0


# ---------------------------------------------------------------------------
# select and check (design Part D); the pure parts are in selection.py


def read_json(path, what):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except OSError as error:
        raise InputError(f"{path}: {error}; {what}") from None
    except ValueError as error:
        raise InputError(f"{path}: {error}") from None


def read_reference(reference):
    """What the reference run's JUnit files say: `({(binary, name):
    {"windows": s, "macos": s}}, {(binary, name)} of Linux, {"windows":
    {...}, "macos": {...}})`. A platform's partitions are read together."""
    seconds, linux = {}, set()
    present = {"windows": set(), "macos": set()}
    found = set()
    for path in reference_files(reference):
        artifact = path.parent.name
        if "windows" in artifact:
            platform = "windows"
        elif "apple-darwin" in artifact:
            platform = "macos"
        elif is_linux_artifact(artifact):
            platform = "linux"
        else:
            continue
        found.add(platform)
        for case in read_junit(path):
            pair = (case["binary"], case["name"])
            if platform == "linux":
                linux.add(pair)
                continue
            present[platform].add(pair)
            per_platform = seconds.setdefault(pair, {})
            per_platform[platform] = per_platform.get(platform, 0.0) + case["seconds"]
    missing = {"windows", "macos", "linux"} - found
    if missing:
        raise InputError(f"{reference}: no junit.xml for {', '.join(sorted(missing))}")
    return seconds, linux, present


def read_restored(out):
    """The review's `restored.json` as `selection.load_restored` reads it."""
    path = Path(out) / "restored.json"
    data = read_json(path, "") if path.is_file() else None
    try:
        return selection.load_restored(data)
    except selection.SelectionError as error:
        raise InputError(f"{path}: {error}") from None


def load_causes(path):
    try:
        return causes.load(path)
    except (OSError, causes.CauseError) as error:
        raise InputError(f"{path}: {error}") from None


class Measurement:
    """What `select` and `check` both read: the report's files, the reference
    run, the platform files and the cause table."""

    def __init__(self, out, requested_inputs, causes_path):
        self.out = Path(out).resolve()
        if not self.out.is_dir():
            raise InputError(f"{self.out}: not a directory; `run` and `report` first")
        self.notes = []
        self.inputs = check_run(self.out, requested_inputs, warnings=self.notes)
        self.run = read_run(self.out)
        self.summary = read_json(self.out / "summary.json", "`report` writes it")
        self.groups_doc = read_json(self.out / "groups.json", "`report` writes it")
        for what, document in (("summary.json", self.summary), ("groups.json", self.groups_doc)):
            if document.get("version") != VERSION:
                raise InputError(f"{what} has version {document.get('version')}, not {VERSION}")
        self.solo = _load_solo(self.inputs / "solo.txt")
        self.seconds, self.linux, self.present = read_reference(self.inputs / "reference")
        self.table = load_causes(causes_path)
        self.analysis = product.analyse(REPOSITORY)
        self.platform_files = set(self.analysis.platform_files)
        self.groups = self.groups_doc["groups"]
        self.by_key, self.owner = selection.index_groups(self.groups)
        run_tests = {(entry["binary"], name) for entry in self.groups for name in entry["tests"]}
        self.known = self.linux | run_tests | self.present["windows"] | self.present["macos"]

    def clauses(self):
        """Every group's clause, each checked against every known test."""
        try:
            return selection.verify_clauses(self.groups, self.known, self.solo)
        except selection.SelectionError as error:
            raise InputError(str(error)) from None


def command_select(args):
    measurement = Measurement(args.out, args.inputs, args.causes)
    out = measurement.out
    restored = read_restored(out)
    try:
        sites = selection.load_sites(read_json(args.sites, "it is committed"))
    except selection.SelectionError as error:
        raise InputError(f"{args.sites}: {error}") from None
    total = causes.counts(measurement.table)
    print(f"causes: {total['causes']}; holding a single failure: {total['single']}")
    try:
        result = selection.select(
            measurement.groups_doc, measurement.summary, measurement.seconds, measurement.linux,
            measurement.present, measurement.platform_files, measurement.table, measurement.solo,
            args.aim, args.floor, commit=measurement.run.get("commit"), sites=sites, require_sites=True,
        )
        for name in selection.LISTS:
            selection.apply_restored([entry["key"] for entry in result["lists"][name]["excluded"]], restored[name])
    except selection.SelectionError as error:
        raise InputError(str(error)) from None
    measurement.clauses()
    result["notes"].extend(measurement.notes)
    (out / "selection.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    (out / "selection.md").write_text(selection.render_selection(result, restored), encoding="utf-8")
    for name in selection.LISTS:
        chosen = result["lists"][name]
        print(
            f"{name}: excludes {chosen['excluded_count']} groups, keeps {chosen['kept_lines']} lines "
            f"({chosen['kept_percent']}%), saves {chosen['saved_seconds']['total']:.0f} test-seconds"
        )
    print(f"wrote {out}/selection.json and selection.md")
    return 0


def load_suite_raws(out, summary):
    """Each measured binary's export, which `report` cached."""
    raws = {}
    for binary in sorted(summary["binaries"]):
        path = Path(out) / "export" / f"{group.directory_name(group.binary_key(binary))}.raw.json"
        raws[binary] = read_json(path, "`report` writes it")
    return raws


def covered_regions(raws, tests):
    """The set of covered regions `(file, line, column, end line, end column)`
    of the raw exports, over product code."""
    found = set()
    for raw in raws.values():
        found |= _tally_sets(raw, tests)[1]["regions"]
    return found


def instrumented_cli():
    cli = _target_directory() / "llvm-cov-target" / "debug" / CLI_BINARY
    if not cli.is_file():
        raise InputError(f"{cli} not found: the kept regions would miss the CLI's own regions")
    return cli


def group_platform_regions(measurement, name, tools, jobs, tests):
    """`group_regions(keys)` for `selection.run_check`: `{key: set of the
    covered regions of the group in platform files}`, from a text export of
    the group's merged profile (against its test binary and the instrumented
    CLI, with report's rules). Each is cached in
    DIR/export/<dir>.platform-regions.json beside the profile's size and
    modification time, so it is reused across passes, lists and runs of
    `check` and redone when `report` made the profile again."""
    out = measurement.out
    root = str(REPOSITORY)
    ignore = ignore_regexes(root)
    product_files = set(measurement.analysis.product_files)
    platform_files = measurement.platform_files
    cli = instrumented_cli()

    def one(key):
        tag = group.directory_name(key)
        profile = out / "merged" / f"{tag}.profdata"
        if not profile.is_file():
            raise InputError(f"{profile}: the merged profile of {key} is missing; run `report` again")
        info = profile.stat()
        stamp = {"size": info.st_size, "mtime_ns": info.st_mtime_ns}
        cache = out / "export" / f"{tag}.platform-regions.json"
        if cache.is_file():
            try:
                saved = json.loads(cache.read_text(encoding="utf-8"))
                if saved.get("profile") == stamp:
                    return {tuple(region) for region in saved["regions"]}
            except (ValueError, KeyError, TypeError):
                pass
        executable = measurement.by_key[key].get("executable")
        if not executable or not Path(executable).exists():
            raise InputError(f"the test binary of {key} is missing ({executable})")
        work = out / f"check-{name}" / "export"
        work.mkdir(parents=True, exist_ok=True)
        objects = [executable] + ([str(cli)] if str(cli) != executable else [])
        exported = tools.run(
            f"check-{name}-group-{tag}", "export-text",
            export_argv(tools.cov, profile, objects, "text", ignore),
            stdout=work / f"group-{tag}.json",
        )
        with open(exported, encoding="utf-8", errors="replace") as handle:
            raw = parse_export(json.load(handle), root, product_files.__contains__)
        Path(exported).unlink()
        raw["lines"] = {}
        covered = {
            region for region in _tally_sets(raw, tests)[1]["regions"] if region[0] in platform_files
        }
        partial = Path(f"{cache}.partial")
        partial.write_text(
            json.dumps({"profile": stamp, "regions": sorted(covered)}, separators=(",", ":")),
            encoding="utf-8",
        )
        partial.replace(cache)
        return covered

    def group_regions(keys):
        found = {}
        for key, regions, error in _run_all(jobs, keys, one):
            if error:
                raise InputError(f"check {key}: {error}")
            found[key] = regions
        return found

    return group_regions


def kept_measurer(measurement, name, tools, jobs, tests, whole):
    """`measure(kept keys)` for `selection.run_check`: merges the kept groups'
    profiles (those `report` merged, under DIR/merged) per binary, exports
    each against its test binary and the instrumented CLI, and returns the
    covered product regions. A binary is measured once per set of kept
    groups, and one with all its groups kept reuses `whole[binary]`, its
    export of the whole suite. A group that has a profile but no merged one,
    or a missing instrumented CLI, is an error."""
    out = measurement.out
    work = out / f"check-{name}"
    root = str(REPOSITORY)
    ignore = ignore_regexes(root)
    product_files = set(measurement.analysis.product_files)
    cli = instrumented_cli()
    counter = itertools.count(1)
    binary_of, with_profile = {}, {}
    for entry in measurement.groups:
        key = entry["key"]
        binary_of[key] = entry["binary"]
        profile = out / "merged" / f"{group.directory_name(key)}.profdata"
        if profile.is_file():
            with_profile.setdefault(entry["binary"], set()).add(key)
        elif entry.get("has_profile") and "error" not in entry:
            raise InputError(f"{profile}: the merged profile of {key} is missing; run `report` again")
    with_profile = {binary: frozenset(keys) for binary, keys in with_profile.items()}

    def compute_many(items):
        number = next(counter)

        def one(item):
            binary, keys = item
            tag = f"pass{number}-{group.directory_name(group.binary_key(binary))}"
            members = [(key, out / "merged" / f"{group.directory_name(key)}.profdata") for key in keys]
            executable = next(
                (measurement.by_key[key].get("executable") for key, _ in members
                 if measurement.by_key[key].get("executable")),
                None,
            )
            if not executable or not Path(executable).exists():
                raise InputError(f"the test binary of {binary} is missing ({executable})")
            (work / "merged").mkdir(parents=True, exist_ok=True)
            (work / "export").mkdir(parents=True, exist_ok=True)
            listing = work / "merged" / f"{tag}.list"
            listing.write_text("\n".join(str(profile) for _, profile in members) + "\n", encoding="utf-8")
            merged = work / "merged" / f"{tag}.profdata"
            partial = Path(f"{merged}.partial")
            tools.run(f"check-{name}-merge-{tag}", "merge", merge_argv(tools.profdata, listing, partial))
            partial.replace(merged)
            objects = [executable] + ([str(cli)] if str(cli) != executable else [])
            exported = tools.run(
                f"check-{name}-export-{tag}", "export-text",
                export_argv(tools.cov, merged, objects, "text", ignore),
                stdout=work / "export" / f"{tag}.json",
            )
            with open(exported, encoding="utf-8", errors="replace") as handle:
                raw = parse_export(json.load(handle), root, product_files.__contains__)
            Path(exported).unlink()
            raw["lines"] = {}
            return _tally_sets(raw, tests)[1]["regions"]

        found = []
        for (binary, _), regions, error in _run_all(jobs, items, one):
            if error:
                raise InputError(f"check {binary}: {error}")
            found.append(regions)
        return found

    return selection.binary_measurer(binary_of, with_profile, compute_many, whole)


def command_check(args):
    measurement = Measurement(args.out, args.inputs, args.causes)
    out = measurement.out
    name = args.list
    selected = read_json(out / "selection.json", "`select` writes it")
    if selected.get("version") != VERSION:
        raise InputError(f"selection.json has version {selected.get('version')}, not {VERSION}")
    if selected.get("commit") != measurement.run.get("commit"):
        raise InputError("selection.json is of another run than run.json: select again")
    chosen = selected["lists"][name]
    restored = read_restored(out)[name]
    try:
        order = selection.apply_restored([entry["key"] for entry in chosen["excluded"]], restored)
    except selection.SelectionError as error:
        raise InputError(f"restored.json: {error}") from None
    # Everything that can be refused is refused before the first measurement.
    clauses = measurement.clauses()
    reference_run = reference_run_id(measurement.run, measurement.inputs)
    tools = llvm_tools(out)
    raws = load_suite_raws(out, measurement.summary)
    tests = test_line_sets(raws, measurement.analysis.test_spans)
    suite_regions = covered_regions(raws, tests)
    expected = measurement.summary["suite"]["regions"]["covered"]
    if len(suite_regions) != expected:
        raise InputError(
            f"the exports in {out / 'export'} hold {len(suite_regions)} covered regions, summary.json "
            f"counts {expected}: run `report --fresh`"
        )
    notes = list(measurement.notes)
    whole = {binary: _tally_sets(raw, tests)[1]["regions"] for binary, raw in raws.items()}
    shown = {entry["key"]: entry for entry in chosen["excluded"]}
    entries = {}
    for entry in measurement.groups:
        windows, macos = selection.group_seconds(entry, measurement.seconds)
        entries[entry["key"]] = {
            "cost": windows + macos,
            "windows_seconds": windows,
            "macos_seconds": macos,
            "seconds": windows + macos,
            "lines": entry["lines"],
            "only_lines": shown.get(entry["key"], {}).get("only_lines", 0),
        }
    measure = kept_measurer(measurement, name, tools, args.jobs, tests, whole)
    date = (measurement.run.get("start") or measurement.summary.get("generated") or "")[:10]
    commit = (measurement.run.get("commit") or "")[:8]
    try:
        result = selection.run_check(
            order, entries, suite_regions, measurement.platform_files, measure,
            selected["floor"], selected["aim"],
            group_regions=group_platform_regions(measurement, name, tools, args.jobs, tests),
            batch=max(8, 4 * args.jobs),
        )
        rows = selection.analyse_causes(measurement.table, measurement.present, measurement.solo, measurement.owner)
        gone = set(result["excluded"])
        cause_list = selection.cause_tests(rows, gone, measurement.owner, measurement.solo)
        for cause in cause_list:
            if not cause["unrepresentable"] and not cause["kept_tests"]:
                raise selection.SelectionError(f"cause {cause['id']} keeps no failing test")
    except selection.CheckFailed as error:
        (out / f"check-{name}.md").write_text(
            selection.render_check_failure(
                name, error, restored, selected["floor"], selected["aim"], commit, date
            ),
            encoding="utf-8",
        )
        raise InputError(f"{error} (the attempt is in {out}/check-{name}.md)") from None
    except selection.SelectionError as error:
        raise InputError(str(error)) from None
    excluded_entries = [dict(entries[key], key=key) for key in result["excluded"]]
    document = selection.render_check(
        name, chosen, result, restored, entries, clauses, selected["floor"], selected["aim"],
        cause_list, commit, date,
    )
    if notes:
        document += "\n## Notes\n\n" + "\n".join(f"- {note}" for note in notes) + "\n"
    (out / f"check-{name}.md").write_text(document, encoding="utf-8")
    (out / f"check-{name}.json").write_text(
        json.dumps(
            {
                "version": VERSION,
                "list": name,
                "commit": measurement.run.get("commit"),
                "excluded": result["excluded"],
                "restored_by_hand": restored,
                "restored_by_check": result["restorations"],
                "passes": result["passes"],
                "kept_regions": result["kept_regions"],
                "suite_regions": result["suite_regions"],
                "platform_regions": result["platform_regions"],
                "measurements": result["measurements"],
                "percent": result["percent"],
                "aim_reached": result["aim_reached"],
                "saved_seconds": {
                    "windows": round(sum(e["windows_seconds"] for e in excluded_entries), 3),
                    "macos": round(sum(e["macos_seconds"] for e in excluded_entries), 3),
                },
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    try:
        block = selection.toml_block(
            date, commit, result["percent"], excluded_entries, [clauses[key] for key in result["excluded"]],
            reference_run,
        )
    except selection.SelectionError as error:
        raise InputError(str(error)) from None
    (out / f"default-filter-{name}.toml").write_text(block, encoding="utf-8")
    print(
        f"{name}: {len(result['excluded'])} groups excluded, kept regions {selection.format_percent(result['percent'])}% "
        f"(aim {'reached' if result['aim_reached'] else 'not reached'}); "
        f"wrote {out}/check-{name}.md, check-{name}.json and default-filter-{name}.toml"
    )
    return 0


# ---------------------------------------------------------------------------
# The command line


def _add_run_arguments(parser):
    parser.add_argument("--out", required=True, help="the measurement's directory, under target/coverage/")
    parser.add_argument("--inputs", default=str(DEFAULT_INPUTS), help="the inputs (default: target/coverage/inputs)")
    parser.add_argument(
        "-E", dest="filterset", metavar="FILTERSET", default=None,
        help="a nextest filterset, passed through to cargo llvm-cov nextest",
    )


def _add_report_arguments(parser):
    parser.add_argument("--out", required=True, help="the directory of the run")
    parser.add_argument(
        "--inputs", default=None,
        help="the inputs; the run's own (from run.json) when omitted, and refused if they differ",
    )
    parser.add_argument(
        "--jobs", type=int, default=DEFAULT_JOBS,
        help="LLVM tools run at once (default %(default)s)",
    )
    parser.add_argument("--fresh", action="store_true", help="redo the merges and exports that DIR already holds")


def _add_select_arguments(parser):
    parser.add_argument("--out", required=True, help="the directory of the run and its report")
    parser.add_argument("--inputs", default=None, help="the inputs; the run's own when omitted")
    parser.add_argument("--aim", type=float, default=95.0, help="percent of the suite's lines the aim list keeps (default %(default)s)")
    parser.add_argument("--floor", type=float, default=90.0, help="percent of lines the floor list keeps (default %(default)s)")
    parser.add_argument("--causes", default=str(CAUSES_FILE), help="the cause table (default: cycle-04-causes.json)")
    parser.add_argument(
        "--sites", default=str(UNDER_MEASURED_FILE),
        help="the known under-measured sites (default: under-measured.json); each must match a test of the run",
    )


def _add_check_arguments(parser):
    parser.add_argument("--out", required=True, help="the directory of the run and its selection")
    parser.add_argument("--inputs", default=None, help="the inputs; the run's own when omitted")
    parser.add_argument("--list", required=True, choices=selection.LISTS, help="the list to check")
    parser.add_argument("--jobs", type=int, default=DEFAULT_JOBS, help="LLVM tools run at once (default %(default)s)")
    parser.add_argument("--causes", default=str(CAUSES_FILE), help="the cause table (default: cycle-04-causes.json)")


# Subcommand -> (help, adds its arguments, handler).
COMMANDS = {
    "run": ("run the whole suite instrumented, filing each test's profile by group", _add_run_arguments, command_run),
    "report": ("merge and export each group's profiles and count the coverage", _add_report_arguments, command_report),
    "select": ("choose the groups that Windows and macOS skip (aim and floor lists)", _add_select_arguments, command_select),
    "check": ("check a list's kept regions and write its default filter", _add_check_arguments, command_check),
}


def build_parser():
    parser = argparse.ArgumentParser(
        prog="measure.py", description="Measure which product code each group of tests covers."
    )
    subcommands = parser.add_subparsers(dest="command", required=True, metavar="COMMAND")
    for name, (summary, add_arguments, _) in COMMANDS.items():
        add_arguments(subcommands.add_parser(name, help=summary, description=summary))
    return parser


def main(argv=None):
    args = build_parser().parse_args(argv)
    try:
        return COMMANDS[args.command][2](args)
    except InputError as error:
        print(f"measure.py: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
