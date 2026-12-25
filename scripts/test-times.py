#!/usr/bin/env python3
"""Compare a nextest run's test times with a committed baseline.

usage:
  test-times.py report JUNIT_XML... [--baseline FILE] [--summary FILE]
                [--slowest N]
  test-times.py baseline JUNIT_XML... --run ID --job NAME --commit SHA
                --date DATE [--slowest-speed X] [--out FILE]

`report` reads one or more JUnit files as one run (a platform's partitions),
normalizes its times by the runner's speed, and writes a summary page: the
speed, the totals against their budgets, each binary's change against the
baseline and the N slowest tests (default 40). It prints a warning for each
budget the run exceeds, and exits 0 whatever the totals (1 for an unreadable
or malformed file, 2 for a usage error). The summary goes to --summary, else
is appended to $GITHUB_STEP_SUMMARY, else is printed. Under GitHub Actions
(GITHUB_ACTIONS=true) a warning is a `::warning` annotation on stdout;
elsewhere it is `warning: ...` on stderr.

`baseline` writes the baseline (default `.config/test-times.json` in this
repository) from the JUnit files of one run: see AGENTS.md, "Development".

The regression profile writes target/nextest/regression/junit.xml, and the
Regression and Build workflows upload it as an artifact (AGENTS.md, "CI").
"""

import argparse
import hashlib
import json
import math
import os
import statistics
import sys
import tomllib
import xml.etree.ElementTree as ElementTree
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
DEFAULT_BASELINE = REPOSITORY / ".config" / "test-times.json"
DEFAULT_CARGO_TOML = REPOSITORY / "Cargo.toml"
DEFAULT_BUDGET = 1.25
DEFAULT_SLOWEST = 40
# The speed needs this many sample tests present in the run.
MINIMUM_SAMPLE = 50
# The sample: tests of this many seconds on the baseline's run, a sixteenth
# of them by hash, outside the timer-bound target.
SAMPLE_SECONDS = (1.0, 60.0)
SAMPLE_MODULUS = 16
SAMPLE_EXCLUDED_BINARY = "manyhands::ssh_fixture"


class InputError(Exception):
    """A file that cannot be read or is not what it should be."""


def number(text, what):
    try:
        return float(text)
    except ValueError:
        raise InputError(f"{what} is not a number: {text!r}") from None


def parse_junit(paths):
    """The cases `(binary, name, seconds)` of the files read as one run, and
    its wall time: the longest file's (partitions run side by side)."""
    cases = []
    wall = 0.0
    for path in paths:
        try:
            root = ElementTree.parse(path).getroot()
        except (OSError, ElementTree.ParseError) as error:
            raise InputError(f"{path}: {error}") from None
        if root.tag not in ("testsuites", "testsuite"):
            raise InputError(f"{path}: not a JUnit file (root `{root.tag}`)")
        wall = max(wall, number(root.get("time") or 0, f"{path}: time"))
        for case in root.iter("testcase"):
            name = case.get("name")
            if not name:
                raise InputError(f"{path}: a testcase without a name")
            cases.append(
                (
                    case.get("classname", ""),
                    name,
                    number(case.get("time") or 0, f"{path}: time of {name}"),
                )
            )
    return cases, wall


def sample_key(binary, name):
    return f"{binary} {name}"


def in_sample(binary, name, seconds):
    if binary == SAMPLE_EXCLUDED_BINARY:
        return False
    low, high = SAMPLE_SECONDS
    if not low <= seconds <= high:
        return False
    digest = hashlib.sha256(sample_key(binary, name).encode("utf-8")).hexdigest()
    return int(digest, 16) % SAMPLE_MODULUS == 0


def harness_free_targets(cargo_toml):
    """The SSH-harness targets: Cargo.toml's `harness = false` test targets,
    as nextest's binary ids."""
    try:
        data = tomllib.loads(Path(cargo_toml).read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise InputError(f"{cargo_toml}: {error}") from None
    return sorted(
        f"manyhands::{target['name']}"
        for target in data.get("test", [])
        if target.get("harness") is False
    )


def by_binary(cases):
    binaries = {}
    for binary, _, seconds in cases:
        entry = binaries.setdefault(binary, {"tests": 0, "seconds": 0.0})
        entry["tests"] += 1
        entry["seconds"] += seconds
    return {
        binary: {"tests": entry["tests"], "seconds": round(entry["seconds"], 3)}
        for binary, entry in sorted(binaries.items())
    }


def build_baseline(cases, ssh_targets, source, budget, slowest_speed):
    seconds = sum(case[2] for case in cases)
    return {
        "source": source,
        "budget": budget,
        "slowest_speed": slowest_speed,
        "ssh_targets": ssh_targets,
        "totals": {"tests": len(cases), "seconds": round(seconds, 3)},
        "binaries": by_binary(cases),
        "sample": {
            sample_key(binary, name): seconds
            for binary, name, seconds in sorted(cases)
            if in_sample(binary, name, seconds)
        },
    }


def load_baseline(path):
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise InputError(f"{path}: {error}") from None
    try:
        for key in ("budget", "slowest_speed"):
            if not isinstance(data[key], (int, float)) or data[key] <= 0:
                raise InputError(f"{path}: `{key}` must be a positive number")
        if not isinstance(data["ssh_targets"], list):
            raise InputError(f"{path}: `ssh_targets` must be a list")
        for key in ("totals", "binaries", "sample"):
            if not isinstance(data[key], dict):
                raise InputError(f"{path}: `{key}` must be an object")
        if not isinstance(data["totals"]["seconds"], (int, float)):
            raise InputError(f"{path}: `totals.seconds` must be a number")
    except KeyError as error:
        raise InputError(f"{path}: missing {error}") from None
    return data


def total_of(cases, binaries=None):
    return sum(
        seconds for binary, _, seconds in cases if binaries is None or binary in binaries
    )


def evaluate(cases, wall, baseline):
    """The run against the baseline: speed, totals, binaries and warnings."""
    times = {(binary, name): seconds for binary, name, seconds in cases}
    ratios = []
    for key, base in baseline["sample"].items():
        binary, _, name = key.partition(" ")
        if (binary, name) in times and base > 0:
            ratios.append(times[(binary, name)] / base)
    too_few = len(ratios) < MINIMUM_SAMPLE
    speed = 1.0 if too_few else statistics.median(ratios)
    # A median that is 0 or less, or not finite, is no speed either: dividing
    # by it would fail or lose the totals.
    unusable = not too_few and not (math.isfinite(speed) and speed > 0)
    if unusable:
        speed = 1.0
    stale = too_few or unusable

    budget = baseline["budget"]
    slowest = baseline["slowest_speed"]
    ssh = set(baseline["ssh_targets"])
    base_ssh = sum(
        entry["seconds"]
        for binary, entry in baseline["binaries"].items()
        if binary in ssh
    )
    totals = {}
    for label, raw, base in (
        ("whole", total_of(cases), baseline["totals"]["seconds"]),
        ("ssh", total_of(cases, ssh), base_ssh),
    ):
        totals[label] = {
            "raw": raw,
            "normalized": raw / speed,
            "baseline": base,
            "budget": budget * base,
            "ceiling": budget * slowest * base,
        }

    run_binaries = by_binary(cases)
    binaries = []
    for binary in sorted(set(run_binaries) | set(baseline["binaries"])):
        now = run_binaries.get(binary, {"tests": 0, "seconds": 0.0})
        before = baseline["binaries"].get(binary)
        binaries.append(
            {
                "binary": binary,
                "tests": now["tests"],
                "seconds": now["seconds"],
                "normalized": now["seconds"] / speed,
                "baseline": before["seconds"] if before else None,
                "baseline_tests": before["tests"] if before else None,
            }
        )
    binaries.sort(key=lambda entry: (-entry["seconds"], entry["binary"]))

    result = {
        "speed": speed,
        "stale": stale,
        "speed_unusable": unusable,
        "matched": len(ratios),
        "sample": len(baseline["sample"]),
        "wall": wall,
        "tests": len(cases),
        "budget": budget,
        "slowest_speed": slowest,
        "totals": totals,
        "binaries": binaries,
        "warnings": [],
    }
    result["warnings"] = warnings_of(result)
    return result


def seconds_text(value):
    return f"{value:,.0f} s"


def warnings_of(result):
    warnings = []
    names = {"whole": "the whole run", "ssh": "the SSH-harness targets"}
    budget = result["budget"]
    if result["stale"]:
        reason = (
            f"{result['matched']} of its {result['sample']} sample tests are in this run, "
            f"fewer than {MINIMUM_SAMPLE}"
        )
        if result["speed_unusable"]:
            reason = (
                f"the sample's times in this run give a speed that is not positive or "
                f"finite ({result['matched']} of its {result['sample']} sample tests present)"
            )
        warnings.append(
            f"stale baseline: {reason}, so the runner's "
            "speed is unknown and times are not normalized. Regenerate it with "
            "`test-times.py baseline` (AGENTS.md)."
        )
    for label in ("whole", "ssh"):
        total = result["totals"][label]
        if total["normalized"] > total["budget"]:
            warnings.append(
                f"normalized time of {names[label]} is "
                f"{seconds_text(total['normalized'])} against a budget of "
                f"{seconds_text(total['budget'])} ({budget} times the baseline's "
                f"{seconds_text(total['baseline'])}): after allowing for the "
                f"runner's speed ({result['speed']:.2f}), the suite got slower. "
                "Find the tests that grew (the binaries table), or accept the "
                "added time and regenerate the baseline."
            )
    for label in ("whole", "ssh"):
        total = result["totals"][label]
        if total["raw"] > total["ceiling"]:
            warnings.append(
                f"raw time of {names[label]} is {seconds_text(total['raw'])} "
                f"against a ceiling of {seconds_text(total['ceiling'])} "
                f"({budget} times {result['slowest_speed']} times the baseline's "
                f"{seconds_text(total['baseline'])}): more than "
                "the slowest runners measured would explain. A slowdown of every "
                "test alike shows here and not in the normalized figures."
            )
    return warnings


def render_summary(result, cases, slowest):
    lines = ["## Test times", ""]
    speed = f"**Speed:** {result['speed']:.2f}"
    if result["stale"]:
        why = (
            "their times give a speed that is not positive or finite"
            if result["speed_unusable"]
            else f"fewer than {MINIMUM_SAMPLE}"
        )
        speed += (
            f" (stale baseline: {result['matched']} of {result['sample']} sample "
            f"tests present, {why}; times are not normalized)"
        )
    else:
        speed += (
            f" (median of {result['matched']} of {result['sample']} sample tests "
            "against the baseline's run)"
        )
    lines += [speed, ""]
    lines += [
        f"**Wall time:** {result['wall']} s, {result['tests']:,} tests",
        "",
        "### Totals",
        "",
        "| | Raw | Normalized | Baseline | Budget | Ceiling |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for label, name in (("whole", "Whole run"), ("ssh", "SSH-harness targets")):
        total = result["totals"][label]
        lines.append(
            f"| {name} | {seconds_text(total['raw'])} "
            f"| {seconds_text(total['normalized'])} "
            f"| {seconds_text(total['baseline'])} "
            f"| {seconds_text(total['budget'])} "
            f"| {seconds_text(total['ceiling'])} |"
        )
    lines += [""]
    if result["warnings"]:
        lines += [f"- Warning: {warning}" for warning in result["warnings"]] + [""]
    lines += [
        "### Binaries, costliest first",
        "",
        "| Binary | Tests | Seconds | Normalized | Baseline | Change |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for entry in result["binaries"]:
        if entry["baseline"] is None:
            baseline, change = "none", "new"
        else:
            baseline = f"{entry['baseline']:,.1f}"
            if entry["baseline"] > 0:
                change = f"{(entry['normalized'] / entry['baseline'] - 1) * 100:+.1f}%"
            else:
                change = "new"
        lines.append(
            f"| `{entry['binary']}` | {entry['tests']:,} | {entry['seconds']:,.1f} "
            f"| {entry['normalized']:,.1f} | {baseline} | {change} |"
        )
    lines += ["", f"### The {slowest} slowest tests", "", "```"]
    ranked = sorted(cases, key=lambda case: case[2], reverse=True)[:slowest]
    for binary, name, seconds in ranked:
        lines.append(f"{seconds:10.3f}  {binary}  {name}")
    lines += ["```", ""]
    return "\n".join(lines)


def emit_warnings(warnings):
    annotate = os.environ.get("GITHUB_ACTIONS") == "true"
    for warning in warnings:
        if annotate:
            text = warning.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
            print(f"::warning title=Test time::{text}")
        else:
            print(f"warning: {warning}", file=sys.stderr)


def write_summary(text, target):
    if target:
        Path(target).write_text(text, encoding="utf-8")
        return
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        with open(step_summary, "a", encoding="utf-8") as handle:
            handle.write(text)
        return
    print(text, end="")


def command_report(args):
    baseline = load_baseline(args.baseline)
    cases, wall = parse_junit(args.junit)
    result = evaluate(cases, wall, baseline)
    # The warnings first: a summary that cannot be written must not lose them.
    emit_warnings(result["warnings"])
    try:
        write_summary(render_summary(result, cases, args.slowest), args.summary)
    except OSError as error:
        raise InputError(f"summary: {error}") from None
    return 0


def command_baseline(args, parser):
    out = Path(args.out)
    existing = None
    if out.exists():
        existing = load_baseline(out)
    slowest_speed = args.slowest_speed
    if slowest_speed is None:
        if existing is None:
            parser.error(f"--slowest-speed is required: there is no {out} to keep it from")
        slowest_speed = existing["slowest_speed"]
    budget = existing["budget"] if existing else DEFAULT_BUDGET
    cases, _ = parse_junit(args.junit)
    source = {
        "run": args.run,
        "job": args.job,
        "commit": args.commit,
        "date": args.date,
    }
    baseline = build_baseline(
        cases, harness_free_targets(args.cargo_toml), source, budget, slowest_speed
    )
    try:
        out.write_text(json.dumps(baseline, indent=2) + "\n", encoding="utf-8")
    except OSError as error:
        raise InputError(f"{out}: {error}") from None
    print(
        f"{out}: {len(cases)} tests, {baseline['totals']['seconds']:,.1f} s, "
        f"sample of {len(baseline['sample'])}"
    )
    return 0


def positive_count(text):
    try:
        value = int(text)
    except ValueError:
        value = 0
    if value < 1:
        raise argparse.ArgumentTypeError("must be a positive whole number")
    return value


def positive_speed(text):
    try:
        value = float(text)
    except ValueError:
        value = 0.0
    if not value > 0:
        raise argparse.ArgumentTypeError("must be a positive number")
    return value


def build_parser():
    parser = argparse.ArgumentParser(
        prog="test-times.py",
        description="Compare a nextest run's test times with the baseline.",
    )
    commands = parser.add_subparsers(dest="command", required=True)

    report = commands.add_parser("report", help="summarize a run against the baseline")
    report.add_argument("junit", nargs="+", metavar="JUNIT_XML")
    report.add_argument("--baseline", default=str(DEFAULT_BASELINE), metavar="FILE")
    report.add_argument("--summary", metavar="FILE")
    report.add_argument(
        "--slowest", type=positive_count, default=DEFAULT_SLOWEST, metavar="N"
    )

    baseline = commands.add_parser("baseline", help="write the baseline from a run")
    baseline.add_argument("junit", nargs="+", metavar="JUNIT_XML")
    baseline.add_argument("--run", required=True, metavar="ID")
    baseline.add_argument("--job", required=True, metavar="NAME")
    baseline.add_argument("--commit", required=True, metavar="SHA")
    baseline.add_argument("--date", required=True, metavar="DATE")
    baseline.add_argument("--slowest-speed", type=positive_speed, metavar="X")
    baseline.add_argument("--out", default=str(DEFAULT_BASELINE), metavar="FILE")
    # The targets with `harness = false` are read from here.
    baseline.add_argument(
        "--cargo-toml", default=str(DEFAULT_CARGO_TOML), metavar="FILE",
        help=argparse.SUPPRESS,
    )
    return parser


def main(argv):
    parser = build_parser()
    try:
        args = parser.parse_args(argv)
        if args.command == "report":
            return command_report(args)
        return command_baseline(args, parser)
    except SystemExit as exit_:
        return exit_.code if isinstance(exit_.code, int) else 2
    except InputError as error:
        print(f"test-times.py: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
