#!/usr/bin/env python3
"""The table of Cycle 04's failure causes: its loader and its checks.

usage:
  causes.py check CAUSES.json [--junit PLATFORM=PATH ...]

The table (scripts/coverage/cycle-04-causes.json) is committed data (Wave 08
Cycle 05, design Part D, ruling R-17). Each row is one cause on one platform,
with the tests of Cycle 04's inventory runs that failed from it:

  {"source": {...},                       optional, free-form record of the runs
   "causes": [{"id": "<short id>",
               "platform": "windows" | "macos",
               "title": "<one line>",
               "evidence": "<Cycle 04 design F-n or ledger entry>",
               "note": "<optional remark>",
               "tests": [{"binary": "<nextest binary id>",
                          "name": "<test name today>",
                          "inventory_name": "<the name in the inventory run,
                                              when it differs>",
                          "absent": "<why the test is gone from the platform
                                      today, when it is>"}]}]}

A failure that no named cause explains is a cause of its own: its id is
`single-<n>`, its evidence is `inventory run <run id>` and it holds one test.
A platform's failure appears in exactly one cause. A test counts toward its
cause only if it runs on the cause's platform today: `check` takes the
reference run's JUnit files per platform, reads the (binary, name) pairs
there, and reports the tests it does not find and the causes left with no
test that it does.

Standard library only; the checks that need no files are functions the unit
tests (scripts/tests/test_causes.py) call.
"""

import argparse
import json
import re
import sys
import xml.etree.ElementTree as ET

PLATFORMS = ("windows", "macos")
SINGLE_PREFIX = "single-"
SINGLE_EVIDENCE = "inventory run "
ID_PATTERN = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
SINGLE_PATTERN = re.compile(r"^single-[1-9][0-9]*$")

CAUSE_KEYS = {"id", "platform", "title", "evidence", "tests", "note"}
CAUSE_REQUIRED = {"id", "platform", "title", "evidence", "tests"}
TEST_KEYS = {"binary", "name", "inventory_name", "absent"}
TEST_REQUIRED = {"binary", "name"}


class CauseError(ValueError):
    """A cause table that does not hold to its shape."""


def _text(value, what):
    if not isinstance(value, str) or not value.strip():
        raise CauseError(f"{what} must be a non-empty string")
    return value


def _line(value, what):
    _text(value, what)
    if "\n" in value or "\r" in value:
        raise CauseError(f"{what} must be one line")
    return value


def _keys(entry, allowed, required, what):
    if not isinstance(entry, dict):
        raise CauseError(f"{what} must be an object")
    extra = sorted(set(entry) - allowed)
    if extra:
        raise CauseError(f"{what} has unknown keys {extra}")
    missing = sorted(required - set(entry))
    if missing:
        raise CauseError(f"{what} lacks {missing}")


def _check_test(test, where):
    _keys(test, TEST_KEYS, TEST_REQUIRED, where)
    _line(test["binary"], f"{where} binary")
    _line(test["name"], f"{where} name")
    if "inventory_name" in test:
        _line(test["inventory_name"], f"{where} inventory_name")
        if test["inventory_name"] == test["name"]:
            raise CauseError(f"{where} inventory_name repeats name")
    if "absent" in test:
        _line(test["absent"], f"{where} absent")


def inventory_key(test):
    """The (binary, name) a test had in the inventory run."""
    return (test["binary"], test.get("inventory_name", test["name"]))


def validate(data):
    """Check a loaded table's shape and return it; raise CauseError if it fails.

    The checks: the keys of each level; platforms; unique ids; `single-<n>`
    ids with an inventory-run evidence and one test, and no other id in that
    form; each test once in its cause; and each platform's inventory failure
    in at most one cause.
    """
    _keys(data, {"source", "causes"}, {"causes"}, "the table")
    if "source" in data and not isinstance(data["source"], dict):
        raise CauseError("source must be an object")
    causes = data["causes"]
    if not isinstance(causes, list) or not causes:
        raise CauseError("causes must be a non-empty list")
    ids = set()
    claimed = {}
    for index, cause in enumerate(causes):
        where = f"cause {index}"
        _keys(cause, CAUSE_KEYS, CAUSE_REQUIRED, where)
        cause_id = _line(cause["id"], f"{where} id")
        where = f"cause {cause_id}"
        if not ID_PATTERN.match(cause_id):
            raise CauseError(f"{where}: the id is not lower-case words joined by -")
        if cause_id in ids:
            raise CauseError(f"{where}: the id is used twice")
        ids.add(cause_id)
        platform = cause["platform"]
        if platform not in PLATFORMS:
            raise CauseError(f"{where}: platform {platform!r} is not one of {PLATFORMS}")
        _line(cause["title"], f"{where} title")
        _line(cause["evidence"], f"{where} evidence")
        if "note" in cause:
            _line(cause["note"], f"{where} note")
        tests = cause["tests"]
        if not isinstance(tests, list) or not tests:
            raise CauseError(f"{where}: tests must be a non-empty list")
        is_single = cause_id.startswith(SINGLE_PREFIX)
        if is_single:
            if not SINGLE_PATTERN.match(cause_id):
                raise CauseError(f"{where}: a single cause's id is single-<n>")
            if not cause["evidence"].startswith(SINGLE_EVIDENCE):
                raise CauseError(f"{where}: a single cause's evidence names its inventory run")
            if len(tests) != 1:
                raise CauseError(f"{where}: a single cause holds one test")
        seen = set()
        for number, test in enumerate(tests):
            _check_test(test, f"{where} test {number}")
            key = inventory_key(test)
            if key in seen:
                raise CauseError(f"{where}: {key[0]} {key[1]} is listed twice")
            seen.add(key)
            owner = claimed.setdefault((platform, key), cause_id)
            if owner != cause_id:
                raise CauseError(
                    f"{where}: {platform} failure {key[0]} {key[1]} is also in cause {owner}"
                )
    return data


def load(path):
    """Read and validate the table at `path`."""
    with open(path, encoding="utf-8") as handle:
        try:
            data = json.load(handle)
        except json.JSONDecodeError as error:
            raise CauseError(f"{path} is not JSON: {error}") from error
    return validate(data)


def counts(data):
    """The numbers `select` prints before it selects.

    Returns {"causes": n, "single": n (causes holding one failure), "tests": n,
    "by_platform": {platform: {"causes": n, "single": n, "tests": n}}}. A cause
    holds a single failure when it has one test, whether or not its id is
    single-<n>.
    """
    by_platform = {p: {"causes": 0, "single": 0, "tests": 0} for p in PLATFORMS}
    for cause in data["causes"]:
        row = by_platform[cause["platform"]]
        row["causes"] += 1
        row["tests"] += len(cause["tests"])
        if len(cause["tests"]) == 1:
            row["single"] += 1
    return {
        "causes": sum(row["causes"] for row in by_platform.values()),
        "single": sum(row["single"] for row in by_platform.values()),
        "tests": sum(row["tests"] for row in by_platform.values()),
        "by_platform": by_platform,
    }


def check_names(data, present):
    """Check the table against the tests that run today.

    `present` maps a platform to a set of (binary, name) pairs, the tests of
    the reference run's JUnit files for that platform. Returns a dict:

      "missing":    [(cause id, binary, name)] tests not in present that carry
                    no `absent` reason, so nothing says why they are gone;
      "stale":      [(cause id, binary, name)] tests with an `absent` reason
                    that are in present after all;
      "no_present": [cause id] causes none of whose tests is in present.
    """
    missing, stale, no_present = [], [], []
    for cause in data["causes"]:
        names = present.get(cause["platform"])
        if names is None:
            raise CauseError(f"no tests given for platform {cause['platform']}")
        found = 0
        for test in cause["tests"]:
            here = (test["binary"], test["name"]) in names
            if here:
                found += 1
                if "absent" in test:
                    stale.append((cause["id"], test["binary"], test["name"]))
            elif "absent" not in test:
                missing.append((cause["id"], test["binary"], test["name"]))
        if not found:
            no_present.append(cause["id"])
    return {"missing": missing, "stale": stale, "no_present": no_present}


def causes_without_present_test(data, present):
    """The ids of the causes none of whose tests is in `present` (see check_names)."""
    return check_names(data, present)["no_present"]


def read_present(paths):
    """The (binary, name) pairs of the testcases in some JUnit files.

    A binary is a testcase's `classname`, a name its `name` (nextest's JUnit
    writes the binary id and the test name there).
    """
    names = set()
    for path in paths:
        for case in ET.parse(path).getroot().iter("testcase"):
            names.add((case.get("classname"), case.get("name")))
    return names


def _main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check", help="validate a table and check its test names")
    check.add_argument("table")
    check.add_argument(
        "--junit",
        action="append",
        default=[],
        metavar="PLATFORM=PATH",
        help="a JUnit file of the reference run for a platform (repeat for each file)",
    )
    args = parser.parse_args(argv)
    try:
        data = load(args.table)
    except (OSError, CauseError) as error:
        print(f"causes: {error}", file=sys.stderr)
        return 1
    total = counts(data)
    print(f"causes: {total['causes']}; holding a single failure: {total['single']}; tests: {total['tests']}")
    for platform in PLATFORMS:
        row = total["by_platform"][platform]
        print(f"  {platform}: {row['causes']} causes, {row['single']} single, {row['tests']} tests")
    if not args.junit:
        return 0
    files = {}
    for spec in args.junit:
        platform, _, path = spec.partition("=")
        if platform not in PLATFORMS or not path:
            print(f"causes: --junit wants PLATFORM=PATH, got {spec!r}", file=sys.stderr)
            return 1
        files.setdefault(platform, []).append(path)
    try:
        present = {platform: read_present(paths) for platform, paths in files.items()}
        result = check_names(data, present)
    except (OSError, ET.ParseError, CauseError) as error:
        print(f"causes: {error}", file=sys.stderr)
        return 1
    for cause_id, binary, name in result["missing"]:
        print(f"missing: {cause_id}: {binary} {name}")
    for cause_id, binary, name in result["stale"]:
        print(f"stale absent: {cause_id}: {binary} {name}")
    for cause_id in result["no_present"]:
        print(f"no present test: {cause_id}")
    print(
        f"missing {len(result['missing'])}, stale {len(result['stale'])}, "
        f"causes without a present test {len(result['no_present'])}"
    )
    return 1 if result["missing"] or result["stale"] else 0


if __name__ == "__main__":
    sys.exit(_main(sys.argv[1:]))
