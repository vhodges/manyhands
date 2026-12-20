"""The selection and its check (Wave 08 Cycle 05, design Part D and Part E).

The pure parts of `measure.py select` and `measure.py check`: no file, no
LLVM tool and no repository is read here (`measure.py` reads the inputs and
calls these). The module is named `selection`, not `select`, so that it does
not shadow the standard library's `select` when scripts/coverage is on the
import path.

Selection (`select`). Every group starts kept. The candidates are taken by
cost (their Windows plus macOS seconds in the reference run), highest first,
ties by key; a candidate that is not protected is excluded if, without it,
  (i)   every line it covers in a platform file is still covered by a kept
        group;
  (ii)  the kept groups still cover at least the target (the aim, then the
        floor) of the suite's covered product lines;
  (iii) every cause (Cycle 04's, causes.py) keeps a failing test.
The pass for the floor continues from the aim's state, so the floor's list
holds the aim's exclusions first, in order, then its own.

Protected groups are never excluded: (a) a group that holds a test that runs
on Windows or macOS only; (b) a group that holds a test that failed or was
stopped under coverage, has no profile file or carries an `error`.

Filterset. Each excluded group is one clause of the default filter (design
Part D's table). `verify_clauses` evaluates each clause, as nextest would, on
every test name known and fails unless it matches exactly its group's tests.

Check (`check`). `run_check` applies the restorations design Part D names to
an exclusion list, measuring the kept groups' covered regions through a
function it is given.
"""

import math
import re

import causes
import group

VERSION = 1
LISTS = ("aim", "floor")
PLATFORMS = ("windows", "macos")
# The run the seconds come from (the design's reference run).
REFERENCE_RUN = "50615081947"
PLATFORM_EXPRESSION = 'cfg(any(windows, target_os = "macos"))'
LINE_BITS = 24
EXAMPLES = 5
LIST_LIMIT = 200
MAX_PASSES = 40


class SelectionError(ValueError):
    """An input that selection cannot use, or a result it cannot accept."""


# ---------------------------------------------------------------------------
# Groups, costs and protections


def index_groups(groups):
    """`({key: group}, {key or member key: the group's key})`: a small
    group's members belong to its kept group."""
    by_key = {entry["key"]: entry for entry in groups}
    owner = {}
    for entry in groups:
        owner[entry["key"]] = entry["key"]
        for member in entry.get("members", ()):
            owner[member] = entry["key"]
    return by_key, owner


def owner_of(owner, binary, name, solo):
    """The key of the groups.json entry that holds the test, or None."""
    return owner.get(group.group_key(binary, name, solo))


def group_seconds(entry, seconds):
    """`(windows seconds, macos seconds)` of the group's tests."""
    windows = macos = 0.0
    for name in entry["tests"]:
        per_platform = seconds.get((entry["binary"], name))
        if per_platform:
            windows += per_platform.get("windows", 0.0)
            macos += per_platform.get("macos", 0.0)
    return windows, macos


def protections(groups, owner, solo, summary, platform_only):
    """`{key: [{"kind", "rule", "count", "examples"}]}`: why a group is
    protected. Rule (a) is a test that runs on Windows or macOS only
    (`platform_only`, a set of `(binary, name)`); rule (b) a test that failed
    or was stopped under coverage, no profile file, or an `error`."""
    found = {}

    def add(key, rule, kind, example):
        kinds = found.setdefault(key, {})
        entry = kinds.setdefault(kind, {"kind": kind, "rule": rule, "count": 0, "examples": []})
        entry["count"] += 1
        if len(entry["examples"]) < EXAMPLES:
            entry["examples"].append(example)

    for binary, name in sorted(platform_only):
        key = owner_of(owner, binary, name, solo)
        if key is not None:
            add(key, "a", "windows-or-macos-only-test", name)
    for status, kind in (("failed", "failed-under-coverage"), ("stopped", "stopped-under-coverage")):
        for test in summary["tests"].get(status, []):
            key = owner_of(owner, test["binary"], test["name"], solo)
            if key is not None:
                add(key, "b", kind, test["name"])
    no_profile = {entry["key"] for entry in summary["groups"].get("no_profile", [])}
    for entry in groups:
        if not entry.get("has_profile") or entry["key"] in no_profile:
            add(entry["key"], "b", "no-profile", "no profile file")
        if "error" in entry:
            add(entry["key"], "b", "error", str(entry["error"]))
    return {key: sorted(kinds.values(), key=lambda reason: reason["kind"]) for key, kinds in found.items()}


def analyse_causes(table, present, solo, owner):
    """The table's causes as rows `{"id", "platform", "title", "tests",
    "keepers", "absent"}`: `tests` are those that run on the platform today
    (in `present`, a `{platform: {(binary, name)}}`), `keepers` the keys of
    the groups that hold them (a test of no group of groups.json is never
    excluded and counts as its own keeper). A cause with no test that runs
    (every one gated off its platform: ruling R-E5) cannot be represented;
    a cause with a test missing for any other reason is an error."""
    try:
        names = causes.check_names(table, present)
    except causes.CauseError as error:
        raise SelectionError(str(error)) from None
    if names["missing"]:
        shown = "; ".join(f"{cause}: {binary} {name}" for cause, binary, name in names["missing"][:EXAMPLES])
        raise SelectionError(
            f"{len(names['missing'])} cause tests are not in the reference run's JUnit for their "
            f"platform and are not marked absent ({shown})"
        )
    stale = {(cause, binary, name) for cause, binary, name in names["stale"]}
    rows = []
    for cause in table["causes"]:
        tests = [
            (test["binary"], test["name"])
            for test in cause["tests"]
            if (test["binary"], test["name"]) in present[cause["platform"]]
        ]
        keepers = set()
        for binary, name in tests:
            key = owner_of(owner, binary, name, solo)
            keepers.add(key if key is not None else f"\0{binary} {name}")
        rows.append(
            {
                "id": cause["id"],
                "platform": cause["platform"],
                "title": cause["title"],
                "tests": tests,
                "keepers": keepers,
                "absent": not tests,
                "stale": sorted(name for ident, _, name in stale if ident == cause["id"]),
            }
        )
    return rows


# ---------------------------------------------------------------------------
# The greedy selection


class _Lines:
    """Dense integer ids for `(file, line)`."""

    def __init__(self, platform_files):
        self.index = {}
        self.platform_files = platform_files
        self.platform_indices = set()

    def ids(self, entry):
        found = []
        for file, ranges in entry["lines"].items():
            index = self.index.get(file)
            if index is None:
                index = self.index[file] = len(self.index)
                if file in self.platform_files:
                    self.platform_indices.add(index)
            base = index << LINE_BITS
            for first, last in ranges:
                if last >= 1 << LINE_BITS:
                    raise SelectionError(f"{file}: line {last} is too large")
                found.extend(range(base + first, base + last + 1))
        return found

    def is_platform(self, line_id):
        return (line_id >> LINE_BITS) in self.platform_indices


class _Engine:
    def __init__(self, groups, platform_files, suite_covered, cause_rows):
        self.lines = _Lines(platform_files)
        self.counts = {}
        for entry in groups:
            for line_id in self.lines.ids(entry):
                self.counts[line_id] = self.counts.get(line_id, 0) + 1
        self.kept_lines = len(self.counts)
        self.suite = suite_covered
        self.alive = {row["id"]: len(row["keepers"]) for row in cause_rows}
        self.cause_index = {}
        for row in cause_rows:
            for key in row["keepers"]:
                self.cause_index.setdefault(key, []).append(row["id"])

    def attempt(self, entry, target):
        """Excludes the group if conditions (i) to (iii) hold; returns the
        facts of the exclusion, else the name of the condition that failed."""
        ids = self.lines.ids(entry)
        counts = self.counts
        only = [line_id for line_id in ids if counts[line_id] == 1]
        if any(self.lines.is_platform(line_id) for line_id in only):
            return "platform-lines"
        if (self.kept_lines - len(only)) * 100 < target * self.suite:
            return "target"
        for cause in self.cause_index.get(entry["key"], ()):
            if self.alive[cause] <= 1:
                return "cause"
        platform_shared = sum(1 for line_id in ids if counts[line_id] > 1 and self.lines.is_platform(line_id))
        for line_id in ids:
            counts[line_id] -= 1
        self.kept_lines -= len(only)
        for cause in self.cause_index.get(entry["key"], ()):
            self.alive[cause] -= 1
        return {"only_lines": len(only), "platform_lines": 0, "platform_lines_shared": platform_shared}


def _percent(part, whole):
    return round(100.0 * part / whole, 3) if whole else 0.0


def select(
    groups_doc, summary, seconds, linux_names, present, platform_files, table, solo, aim, floor,
    commit=None,
):
    """The selection (design Part D) as the dictionary `selection.json`
    holds. Inputs: groups.json and summary.json (as `report` writes them);
    `seconds`, `{(binary, name): {"windows": s, "macos": s}}` of the reference
    run; `linux_names`, `{(binary, name)}` of its Linux JUnit; `present`,
    `{"windows": {...}, "macos": {...}}` of its Windows and macOS JUnit;
    `platform_files`, a set of paths; the cause table; the solo list."""
    if not 0 < floor <= aim <= 100:
        raise SelectionError(f"the floor ({floor}) and the aim ({aim}) must satisfy 0 < floor <= aim <= 100")
    groups = groups_doc["groups"]
    by_key, owner = index_groups(groups)
    suite_covered = summary["suite"]["lines"]["covered"]
    cause_rows = analyse_causes(table, present, solo, owner)

    platform_only = (present["windows"] | present["macos"]) - linux_names
    protected = protections(groups, owner, solo, summary, platform_only)

    engine = _Engine(groups, platform_files, suite_covered, cause_rows)
    if engine.kept_lines != suite_covered:
        errored = sum(1 for entry in groups if "error" in entry)
        raise SelectionError(
            f"the groups cover {engine.kept_lines} product lines together, the suite's summary "
            f"counts {suite_covered}: the union of the groups' lines must equal the suite's"
            + (f" ({errored} groups carry an error, and their lines are missing)" if errored else "")
        )

    run_tests = {(entry["binary"], name) for entry in groups for name in entry["tests"]}
    comparison = {
        "run": len(run_tests),
        "reference_linux": len(linux_names),
        "only_in_run": [f"{b} {n}" for b, n in sorted(run_tests - linux_names)],
        "only_in_reference": [f"{b} {n}" for b, n in sorted(linux_names - run_tests)],
    }

    candidates = sorted(
        (entry for entry in groups if entry["candidate"] and entry["kind"] != "small"),
        key=lambda entry: (-sum(group_seconds(entry, seconds)), entry["key"]),
    )
    excluded = []
    snapshots = {}
    for name, target in (("aim", aim), ("floor", floor)):
        retained = {"protected": 0, "platform-lines": 0, "target": 0, "cause": 0}
        chosen = {entry["key"] for entry in excluded}
        for entry in candidates:
            if entry["key"] in chosen:
                continue
            if entry["key"] in protected:
                retained["protected"] += 1
                continue
            outcome = engine.attempt(entry, target)
            if isinstance(outcome, str):
                retained[outcome] += 1
                continue
            windows, macos = group_seconds(entry, seconds)
            excluded.append(
                {
                    "key": entry["key"],
                    "binary": entry["binary"],
                    "kind": entry["kind"],
                    "tests": entry["tests"],
                    "windows_seconds": round(windows, 3),
                    "macos_seconds": round(macos, 3),
                    "seconds": round(windows + macos, 3),
                    **outcome,
                    "order": len(excluded) + 1,
                }
            )
        snapshots[name] = (list(excluded), engine.kept_lines, retained)

    lists = {}
    for name, (entries, kept_lines, retained) in snapshots.items():
        gone = {entry["key"] for entry in entries}
        lists[name] = {
            "target_percent": aim if name == "aim" else floor,
            "kept_lines": kept_lines,
            "kept_percent": _percent(kept_lines, suite_covered),
            "excluded_count": len(entries),
            "saved_seconds": {
                "windows": round(sum(entry["windows_seconds"] for entry in entries), 3),
                "macos": round(sum(entry["macos_seconds"] for entry in entries), 3),
                "total": round(sum(entry["seconds"] for entry in entries), 3),
            },
            "retained": retained,
            "excluded": entries,
            "causes": cause_tests(cause_rows, gone, owner, solo),
        }
    return {
        "version": VERSION,
        "commit": commit,
        "aim": aim,
        "floor": floor,
        "suite_lines": suite_covered,
        "groups": len(groups),
        "candidates": len(candidates),
        "causes": {
            "count": len(cause_rows),
            "single": sum(1 for row in cause_rows if len(row["tests"]) == 1),
            "unrepresentable": [
                {"id": row["id"], "platform": row["platform"], "title": row["title"]}
                for row in cause_rows
                if row["absent"]
            ],
            "stale_absent": [
                {"id": row["id"], "tests": row["stale"]} for row in cause_rows if row["stale"]
            ],
        },
        "protected": [
            {"key": key, "binary": by_key[key]["binary"], "reasons": reasons}
            for key, reasons in sorted(protected.items())
            if key in by_key
        ],
        "zero_lines_review": list(summary["groups"].get("zero_lines_review", [])),
        "tests_compared": {
            "run": comparison["run"],
            "reference_linux": comparison["reference_linux"],
            "only_in_run_count": len(comparison["only_in_run"]),
            "only_in_reference_count": len(comparison["only_in_reference"]),
            "only_in_run": comparison["only_in_run"][:LIST_LIMIT],
            "only_in_reference": comparison["only_in_reference"][:LIST_LIMIT],
        },
        "notes": ([] if summary["tests"].get("source") == "junit" else [
            "the run left no junit.xml: failed and stopped tests are unknown, so protection (b) "
            "covers only the groups without a profile or with an error"
        ]),
        "lists": lists,
    }


def cause_tests(cause_rows, excluded, owner, solo):
    """For each cause, its tests that still run when the groups in `excluded`
    (a set of keys) are skipped: `[{"id", "platform", "title", "kept_tests":
    [{"binary", "name", "group"}]}]`."""
    found = []
    for row in cause_rows:
        kept = []
        for binary, name in row["tests"]:
            key = owner_of(owner, binary, name, solo)
            if key is None or key not in excluded:
                kept.append({"binary": binary, "name": name, "group": key})
        found.append(
            {"id": row["id"], "platform": row["platform"], "title": row["title"],
             "unrepresentable": row["absent"], "kept_tests": kept}
        )
    return found


# ---------------------------------------------------------------------------
# restored.json


def load_restored(data):
    """`{"aim": [{"key", "reason"}], "floor": [...]}` of a parsed restored.json
    (`{"restored": [{"list", "key", "reason"}]}`; None means no file)."""
    found = {name: [] for name in LISTS}
    if data is None:
        return found
    if not isinstance(data, dict) or set(data) != {"restored"} or not isinstance(data["restored"], list):
        raise SelectionError('restored.json must be {"restored": [{"list", "key", "reason"}]}')
    for number, entry in enumerate(data["restored"]):
        where = f"restored.json entry {number}"
        if not isinstance(entry, dict) or set(entry) != {"list", "key", "reason"}:
            raise SelectionError(f'{where} must be {{"list", "key", "reason"}}')
        if entry["list"] not in LISTS:
            raise SelectionError(f"{where}: list must be one of {LISTS}")
        for field in ("key", "reason"):
            if not isinstance(entry[field], str) or not entry[field].strip():
                raise SelectionError(f"{where}: {field} must be a non-empty string")
        if any(other["key"] == entry["key"] for other in found[entry["list"]]):
            raise SelectionError(f"{where}: {entry['key']} is restored twice in the {entry['list']} list")
        found[entry["list"]].append({"key": entry["key"], "reason": entry["reason"]})
    return found


def apply_restored(order, restored):
    """The exclusion order without the keys the review restored; a key that
    the list does not exclude is an error."""
    gone = {entry["key"] for entry in restored}
    unknown = sorted(gone - set(order))
    if unknown:
        raise SelectionError(
            f"restored.json restores groups that the list does not exclude: {', '.join(unknown)}"
        )
    return [key for key in order if key not in gone]


# ---------------------------------------------------------------------------
# The filterset (design Part D's table)

_META = set("\\.+*?()|[]{}^$#&-~")
_PLAIN = re.compile(r"^[^()\\\s]+$")


def regex_escape(text):
    return "".join("\\" + char if char in _META else char for char in text)


def _plain(text, what, regex=False):
    """A binary id or test name that goes into an `=` matcher ends at the
    first `)`, and a regex (`regex=True`) at the first `/`: those cannot
    occur."""
    if not _PLAIN.match(text) or (regex and "/" in text):
        raise SelectionError(f"{what} {text!r} holds a character that a filterset clause cannot carry")
    return text


def solo_tests_by_natural_key(solo):
    """`{(binary, key): [test name]}`: the solo tests whose group would be
    `key` if they were not solo."""
    found = {}
    for binary, name in sorted(solo):
        found.setdefault((binary, group.group_key(binary, name, frozenset())), []).append(name)
    return found


def clause(entry, solo_by_key):
    """The default-filter clause of an excluded candidate group."""
    if entry["kind"] == "small":
        raise SelectionError(f"{entry['key']}: a binary's small groups have no clause")
    binary = _plain(entry["binary"], "the binary id")
    head = f"binary_id(={binary})"
    kind = entry["kind"]
    _, _, text = group.split_key(entry["key"])
    if kind == "solo":
        return f"{head} & test(={_plain(text, 'the test name')})"
    if kind == "module":
        regex = f"^{regex_escape(_plain(text, 'the module', regex=True))}::[^:]+$"
    elif kind == "words":
        regex = f"^{regex_escape(_plain(text, 'the key', regex=True))}(_[^:]*)?$"
    elif kind == "short":
        regex = f"^{regex_escape(_plain(text, 'the name', regex=True))}$"
    else:
        raise SelectionError(f"{entry['key']}: unknown kind {kind}")
    text = f"{head} & test(/{regex}/)"
    solos = solo_by_key.get((entry["binary"], entry["key"]), []) if kind in ("module", "words") else []
    if solos:
        text += " & not (" + " | ".join(f"test(={_plain(name, 'the test name')})" for name in solos) + ")"
    return text


_CLAUSE = re.compile(
    r"^binary_id\(=(?P<binary>[^)]*)\) & test\((?:=(?P<exact>[^)]*)|/(?P<regex>(?:[^/\\]|\\.)*)/)\)"
    r"(?: & not \((?P<solos>test\(=[^)]*\)(?: \| test\(=[^)]*\))*)\))?$"
)
_EXACT = re.compile(r"^test\(=([^)]*)\)$")


def parse_clause(text):
    """The clause as `(binary, exact name or None, compiled regex or None,
    solo names)`; the grammar is the one `clause` writes."""
    found = _CLAUSE.match(text)
    if not found:
        raise SelectionError(f"cannot read the clause {text!r}")
    solos = []
    if found.group("solos"):
        for part in found.group("solos").split(" | "):
            solo = _EXACT.match(part)
            if not solo:
                raise SelectionError(f"cannot read the clause {text!r}")
            solos.append(solo.group(1))
    regex = re.compile(found.group("regex")) if found.group("regex") is not None else None
    return found.group("binary"), found.group("exact"), regex, frozenset(solos)


def clause_matches(parsed, binary, name):
    wanted, exact, regex, solos = parsed
    if binary != wanted or name in solos:
        return False
    if exact is not None:
        return name == exact
    return regex.search(name) is not None


def verify_clauses(groups, known, solo, solo_by_key=None):
    """Checks every candidate group's clause against every known test (a set
    of `(binary, name)`): it must match exactly the tests whose group it is.
    Returns `{key: clause}`; raises SelectionError listing the mismatches."""
    solo_by_key = solo_tests_by_natural_key(solo) if solo_by_key is None else solo_by_key
    clauses = {}
    parsed = {}
    by_binary = {}
    for entry in groups:
        if entry["kind"] == "small" or not entry.get("candidate", True):
            continue
        text = clause(entry, solo_by_key)
        clauses[entry["key"]] = text
        parsed[entry["key"]] = parse_clause(text)
        by_binary.setdefault(entry["binary"], []).append(entry["key"])
    problems = []
    for binary, name in sorted(known):
        expected = group.group_key(binary, name, solo)
        for key in by_binary.get(binary, ()):
            matches = clause_matches(parsed[key], binary, name)
            if matches != (key == expected):
                problems.append(
                    f"the clause of {key} {'matches' if matches else 'misses'} {binary} {name} "
                    f"(its group is {expected})"
                )
    if problems:
        raise SelectionError(
            f"{len(problems)} clause mismatches: " + "; ".join(problems[:EXAMPLES])
        )
    return clauses


def default_filter(clauses):
    """The nextest default filter that skips the groups of `clauses`."""
    if not clauses:
        raise SelectionError("nothing is excluded: there is no filter to write")
    body = "\n  | ".join(clauses)
    return f"not (\n  {body}\n)\n"


def toml_block(date, commit, regions_percent, excluded, clauses):
    """Part E's `default-filter-<list>.toml`: `excluded` is the exclusion
    entries and `clauses` their clauses, in the same order."""
    for text in clauses:
        if "'''" in text:
            raise SelectionError(f"a clause holds ''': {text}")
    lines = [
        "# The smaller Windows and macOS set (Wave 08 Cycle 05, decisions 2 to 4):",
        f"# measured {date} at {commit}; kept product regions {regions_percent:.1f}% of the whole",
        "# suite's; each excluded group with its Windows + macOS seconds in run",
        f"# {REFERENCE_RUN}:",
    ]
    lines += [f"#   {entry['key']}  {entry['seconds']:.0f}" for entry in excluded]
    lines += [
        "[[profile.regression.overrides]]",
        f"platform = '{PLATFORM_EXPRESSION}'",
        "default-filter = '''",
        default_filter(clauses) + "'''",
    ]
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# The check (design Part D)


def _covers(entry, file, line):
    for first, last in entry["lines"].get(file, ()):
        if first <= line <= last:
            return True
        if first > line:
            return False
    return False


def _covers_file(entry, file):
    return bool(entry["lines"].get(file))


def run_check(order, entries, suite_regions, platform_files, measure, floor, aim, max_passes=MAX_PASSES):
    """Restores groups until every covered region of a platform file is kept
    and the kept regions reach the floor.

    `order`: the keys of the excluded groups, in the order of their
    exclusion. `entries`: `{key: {"cost": seconds, "lines": {file: ranges},
    "only_lines": n}}` for every group. `suite_regions`: the whole suite's
    covered regions, `(file, first line, first column, last line, last
    column)`. `measure(kept keys)` returns the covered regions of the kept
    groups. Returns `{"excluded": [...], "restorations": [{"key", "pass",
    "kind", "reason"}], "passes": [...], "kept_regions", "suite_regions",
    "percent", "aim_reached", "floor_reached"}`.

    Platform pass: for each lost region of a platform file, the cheapest
    excluded group whose lines include the region's first line (ties by key);
    else the excluded groups that cover any line of the file, in the reverse
    order of exclusion; else it stops (SelectionError). A region whose first
    line a group restored in this pass covers is left to the next pass.
    Floor pass: excluded groups in the reverse order of exclusion, as many as
    their estimated regions need to reach the floor; it measures again.
    """
    excluded = list(order)
    suite = set(suite_regions)
    platform_suite = {region for region in suite if region[0] in platform_files}
    restorations, passes = [], []
    all_keys = list(entries)
    for number in range(1, max_passes + 1):
        gone = set(excluded)
        kept_regions = set(measure([key for key in all_keys if key not in gone])) & suite
        percent = 100.0 * len(kept_regions) / len(suite) if suite else 100.0
        lost = sorted(platform_suite - kept_regions)
        passes.append(
            {"pass": number, "excluded": len(excluded), "kept_regions": len(kept_regions),
             "percent": round(percent, 3), "lost_platform_regions": len(lost)}
        )
        if lost:
            restored_now = []
            for region in lost:
                file, line = region[0], region[1]
                if any(_covers(entries[key], file, line) for key in restored_now):
                    continue
                pick, why = None, ""
                covering = [key for key in excluded if _covers(entries[key], file, line)]
                if covering:
                    pick = min(covering, key=lambda key: (entries[key]["cost"], key))
                    why = f"the cheapest excluded group that covers line {line}"
                else:
                    for key in reversed(excluded):
                        if _covers_file(entries[key], file):
                            pick, why = key, f"the last excluded group that covers any line of {file}"
                            break
                if pick is None:
                    raise SelectionError(
                        f"no excluded group covers {file} (region {line}:{region[2]}-{region[3]}:{region[4]}): "
                        "it cannot be kept; stop and report it"
                    )
                excluded.remove(pick)
                restored_now.append(pick)
                restorations.append(
                    {"key": pick, "pass": number, "kind": "platform-region",
                     "reason": f"region {file}:{line}:{region[2]}-{region[3]}:{region[4]} was lost; {why}"}
                )
            continue
        if len(kept_regions) * 100 < floor * len(suite):
            need = math.ceil(floor * len(suite) / 100) - len(kept_regions)
            lost_regions = len(suite) - len(kept_regions)
            excluded_lines = sum(entries[key].get("only_lines", 0) for key in excluded)
            density = lost_regions / excluded_lines if excluded_lines else 0.0
            take, estimate = [], 0.0
            for key in reversed(excluded):
                take.append(key)
                estimate += entries[key].get("only_lines", 0) * density
                # Without an estimate (no line is known to be lost) one group
                # comes back per pass.
                if estimate >= need or not density:
                    break
            if not take:
                raise SelectionError(
                    f"the kept regions are {percent:.1f}% of the suite's, under the floor ({floor}%), "
                    "and no excluded group is left to restore"
                )
            for key in take:
                excluded.remove(key)
                restorations.append(
                    {"key": key, "pass": number, "kind": "floor",
                     "reason": f"the kept regions were {percent:.1f}% of the suite's, under the floor ({floor}%)"}
                )
            continue
        return {
            "excluded": excluded,
            "restorations": restorations,
            "passes": passes,
            "kept_regions": len(kept_regions),
            "suite_regions": len(suite),
            "percent": round(percent, 3),
            "aim_reached": len(kept_regions) * 100 >= aim * len(suite),
            "floor_reached": True,
        }
    raise SelectionError(f"the check did not settle within {max_passes} passes")


# ---------------------------------------------------------------------------
# Markdown


def _hours(seconds):
    return f"{seconds:.0f} s ({seconds / 3600:.1f} h)"


def render_selection(selection, restored=None):
    """The Markdown `selection.md`; `restored` is `load_restored`'s result of
    the review, when `restored.json` exists."""
    restored = restored or {name: [] for name in LISTS}
    causes = selection["causes"]
    lines = [
        "# The selection (design Part D)",
        "",
        f"At `{selection.get('commit')}`: {selection['groups']} groups, {selection['candidates']} candidates; "
        f"the suite covers {selection['suite_lines']} product lines. Aim {selection['aim']}%, floor "
        f"{selection['floor']}%.",
        "",
        f"Causes: {causes['count']}, of which {causes['single']} hold a single failing test.",
    ]
    for note in selection["notes"]:
        lines += ["", f"Note: {note}"]
    if causes["unrepresentable"]:
        lines += [
            "",
            "## Causes the set cannot represent (every test gated off its platform: R-E5)",
            "",
        ]
        lines += [f"- {c['id']} ({c['platform']}): {c['title']}" for c in causes["unrepresentable"]]
    if causes["stale_absent"]:
        lines += ["", "## Tests marked absent that the reference run holds after all", ""]
        lines += [f"- {c['id']}: {', '.join(c['tests'])}" for c in causes["stale_absent"]]
    compared = selection["tests_compared"]
    lines += [
        "",
        "## The run's tests against the reference run's Linux tests",
        "",
        f"The run holds {compared['run']} tests, the reference {compared['reference_linux']}: "
        f"{compared['only_in_run_count']} only in the run (cost 0), "
        f"{compared['only_in_reference_count']} only in the reference.",
    ]
    for title, key in (("Only in the run", "only_in_run"), ("Only in the reference", "only_in_reference")):
        if compared[key]:
            lines += ["", f"{title} (the first {len(compared[key])}):", ""]
            lines += [f"- {name}" for name in compared[key]]
    lines += ["", f"## Protected groups ({len(selection['protected'])})", ""]
    for entry in selection["protected"]:
        text = "; ".join(
            f"({reason['rule']}) {reason['kind']} x{reason['count']}: " + ", ".join(reason["examples"][:3])
            for reason in entry["reasons"]
        )
        lines.append(f"- {entry['key']}: {text}")
    if not selection["protected"]:
        lines.append("None.")
    lines += [
        "",
        f"## Candidates with no covered product line, for the review by hand "
        f"({len(selection['zero_lines_review'])})",
        "",
    ]
    lines += [f"- {key}" for key in selection["zero_lines_review"]] or ["None."]
    for name in LISTS:
        chosen = selection["lists"][name]
        saved = chosen["saved_seconds"]
        lines += [
            "",
            f"## The {name} list (target {chosen['target_percent']}% of lines)",
            "",
            f"Kept lines: {chosen['kept_lines']} of {selection['suite_lines']} ({chosen['kept_percent']}%). "
            f"Excluded groups: {chosen['excluded_count']}. Saved test-seconds: Windows "
            f"{_hours(saved['windows'])}, macOS {_hours(saved['macos'])}, together {_hours(saved['total'])}.",
            "",
            "Candidates kept, by the first condition that failed: "
            + ", ".join(f"{kind} {count}" for kind, count in chosen["retained"].items())
            + ".",
            "",
            "| # | group | Windows s | macOS s | lines only it covered | tests |",
            "| ---: | --- | ---: | ---: | ---: | ---: |",
        ]
        for entry in chosen["excluded"]:
            lines.append(
                f"| {entry['order']} | {entry['key']} | {entry['windows_seconds']:.0f} | "
                f"{entry['macos_seconds']:.0f} | {entry['only_lines']} | {len(entry['tests'])} |"
            )
        lines += ["", f"### Causes and their kept failing tests ({name})", ""]
        for cause in chosen["causes"]:
            if cause["unrepresentable"]:
                lines.append(f"- {cause['id']} ({cause['platform']}): not representable")
            else:
                shown = ", ".join(test["name"] for test in cause["kept_tests"][:3])
                more = len(cause["kept_tests"]) - 3
                lines.append(
                    f"- {cause['id']} ({cause['platform']}): {len(cause['kept_tests'])} kept: {shown}"
                    + (f", and {more} more" if more > 0 else "")
                )
        lines += ["", f"### Restored by the review by hand ({name})", ""]
        lines += [f"- {entry['key']}: {entry['reason']}" for entry in restored[name]] or ["None."]
    return "\n".join(lines) + "\n"


def render_check(name, selection_list, result, hand, entries, clauses, floor, aim, causes, commit, date):
    """The Markdown `check-<list>.md`."""
    saved_w = sum(entries[key]["windows_seconds"] for key in result["excluded"])
    saved_m = sum(entries[key]["macos_seconds"] for key in result["excluded"])
    lines = [
        f"# The check of the {name} list",
        "",
        f"Measured {date} at `{commit}`. The list excluded {selection_list['excluded_count']} groups; "
        f"the review by hand restored {len(hand)}; the check restored {len(result['restorations'])} more; "
        f"{len(result['excluded'])} groups stay excluded.",
        "",
        f"Kept covered product regions: {result['kept_regions']} of {result['suite_regions']} "
        f"({result['percent']:.1f}%). Floor {floor}%: "
        f"{'reached' if result['floor_reached'] else 'NOT reached'}. Aim {aim}%: "
        f"{'reached' if result['aim_reached'] else 'not reached'}.",
        "",
        f"Saved test-seconds: Windows {_hours(saved_w)}, macOS {_hours(saved_m)}, together "
        f"{_hours(saved_w + saved_m)}.",
        "",
        "Every covered region of a platform file is kept.",
        "",
        "## Restored by the review by hand",
        "",
    ]
    lines += [f"- {entry['key']}: {entry['reason']}" for entry in hand] or ["None."]
    lines += ["", "## Restored by the check", ""]
    lines += [
        f"- pass {r['pass']}, {r['kind']}: {r['key']}: {r['reason']}" for r in result["restorations"]
    ] or ["None."]
    lines += ["", "## Passes", "", "| pass | excluded | kept regions | % | lost platform regions |",
              "| ---: | ---: | ---: | ---: | ---: |"]
    for entry in result["passes"]:
        lines.append(
            f"| {entry['pass']} | {entry['excluded']} | {entry['kept_regions']} | "
            f"{entry['percent']:.1f} | {entry['lost_platform_regions']} |"
        )
    lines += ["", "## Causes and their kept failing tests", ""]
    for cause in causes:
        if cause["unrepresentable"]:
            lines.append(f"- {cause['id']} ({cause['platform']}): not representable (gated off its platform)")
        else:
            lines.append(
                f"- {cause['id']} ({cause['platform']}): "
                + ", ".join(test["name"] for test in cause["kept_tests"][:3])
                + (f", and {len(cause['kept_tests']) - 3} more" if len(cause["kept_tests"]) > 3 else "")
            )
    lines += ["", f"## The excluded groups and their clauses ({len(result['excluded'])})", ""]
    for key in result["excluded"]:
        lines.append(f"- {key}  {entries[key]['seconds']:.0f} s: `{clauses[key]}`")
    return "\n".join(lines) + "\n"
