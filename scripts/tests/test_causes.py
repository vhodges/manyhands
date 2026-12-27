"""Unit tests of scripts/coverage/causes.py (Wave 08 Cycle 05, design Part D, R-17).

Run: python3 -B -m unittest discover -s scripts/tests

They write small fixtures of their own and never read target/coverage/inputs/.
The one test of the committed table (scripts/coverage/cycle-04-causes.json)
checks its shape only; its names against the reference run's JUnit files are
the one-off command `causes.py check` of the plan's Task 6, which the later
`select` repeats.
"""

import contextlib
import copy
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parents[2]
COVERAGE = REPOSITORY / "scripts" / "coverage"
sys.path.insert(0, str(COVERAGE))

import causes  # noqa: E402

WIN_RUN = 50365398322
MAC_RUN = 50331970003


def test(binary, name, **more):
    return {"binary": binary, "name": name, **more}


def fixture():
    """A small valid table: two named causes, a renamed test, a gated one, singles."""
    return {
        "source": {"inventory_runs": {"windows": WIN_RUN, "macos": MAC_RUN}},
        "causes": [
            {
                "id": "win-paths",
                "platform": "windows",
                "title": "Paths compared as spelled",
                "evidence": "Cycle 04 design F-3",
                "tests": [
                    test("manyhands", "a::one"),
                    test("manyhands", "a::two_new", inventory_name="a::two_old"),
                    test("manyhands::cli", "local::three"),
                ],
            },
            {
                "id": "win-hostile",
                "platform": "windows",
                "title": "A file name Windows cannot hold",
                "evidence": "Cycle 04 ledger Task 7b",
                "note": "gated since",
                "tests": [
                    test("manyhands::mutation_remote", "c4_hostile", absent="left out on Windows"),
                ],
            },
            {
                "id": "macos-var",
                "platform": "macos",
                "title": "The /var alias",
                "evidence": "Cycle 04 design F-6",
                "tests": [test("manyhands", "a::one"), test("manyhands", "b::four")],
            },
            {
                "id": "single-1",
                "platform": "windows",
                "title": "Unassigned: five",
                "evidence": f"inventory run {WIN_RUN}",
                "tests": [test("manyhands", "c::five")],
            },
            {
                "id": "single-2",
                "platform": "macos",
                "title": "Unassigned: six",
                "evidence": f"inventory run {MAC_RUN}",
                "tests": [test("manyhands::bin/manyhands", "d::six")],
            },
        ],
    }


def present():
    return {
        "windows": {
            ("manyhands", "a::one"),
            ("manyhands", "a::two_new"),
            ("manyhands::cli", "local::three"),
            ("manyhands", "c::five"),
        },
        "macos": {
            ("manyhands", "a::one"),
            ("manyhands", "b::four"),
            ("manyhands::bin/manyhands", "d::six"),
        },
    }


class TempDirTestCase(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.dir = Path(holder.name)

    def write(self, name, text):
        path = self.dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path


class ValidateTests(unittest.TestCase):
    def test_a_valid_table_passes(self):
        data = fixture()
        self.assertIs(causes.validate(data), data)

    def test_the_source_is_optional(self):
        data = fixture()
        del data["source"]
        causes.validate(data)

    def test_the_same_test_may_fail_on_both_platforms(self):
        # ("manyhands", "a::one") is in win-paths and in macos-var: two causes.
        data = fixture()
        names = [
            (cause["platform"], test["name"])
            for cause in data["causes"]
            for test in cause["tests"]
        ]
        self.assertIn(("windows", "a::one"), names)
        self.assertIn(("macos", "a::one"), names)
        causes.validate(data)

    def test_the_shape_is_checked_at_every_level(self):
        def mutate(change):
            data = copy.deepcopy(fixture())
            change(data)
            return data

        rows = {
            "an unknown key of the table": lambda d: d.update(extra=1),
            "no causes": lambda d: d.update(causes=[]),
            "causes not a list": lambda d: d.update(causes={}),
            "source not an object": lambda d: d.update(source=[]),
            "an unknown key of a cause": lambda d: d["causes"][0].update(color="red"),
            "a cause without evidence": lambda d: d["causes"][0].pop("evidence"),
            "a platform the table lacks": lambda d: d["causes"][0].update(platform="linux"),
            "an id with capitals": lambda d: d["causes"][0].update(id="Win-Paths"),
            "an id with a space": lambda d: d["causes"][0].update(id="win paths"),
            "an empty title": lambda d: d["causes"][0].update(title="  "),
            "a title of two lines": lambda d: d["causes"][0].update(title="a\nb"),
            "evidence that is not text": lambda d: d["causes"][0].update(evidence=3),
            "a note of two lines": lambda d: d["causes"][0].update(note="a\nb"),
            "a cause without tests": lambda d: d["causes"][0].update(tests=[]),
            "a test that is not an object": lambda d: d["causes"][0]["tests"].append("a::x"),
            "a test without a name": lambda d: d["causes"][0]["tests"][0].pop("name"),
            "a test with an unknown key": lambda d: d["causes"][0]["tests"][0].update(path="x"),
            "an empty binary": lambda d: d["causes"][0]["tests"][0].update(binary=""),
            "an inventory_name that repeats the name": lambda d: d["causes"][0]["tests"][1].update(
                inventory_name="a::two_new"
            ),
            "an absent reason of two lines": lambda d: d["causes"][1]["tests"][0].update(absent="a\nb"),
            "a second cause with the same id": lambda d: d["causes"][1].update(id="win-paths"),
            "a single id that is not numbered": lambda d: d["causes"][3].update(id="single-x"),
            "a single id without a number": lambda d: d["causes"][3].update(id="single-0"),
            "a single cause with two tests": lambda d: d["causes"][3]["tests"].append(test("manyhands", "c::more")),
            "a single cause that cites a design fact": lambda d: d["causes"][3].update(evidence="Cycle 04 design F-3"),
            "a test twice in its cause": lambda d: d["causes"][0]["tests"].append(test("manyhands", "a::one")),
            "a test twice under its inventory name": lambda d: d["causes"][0]["tests"].append(
                test("manyhands", "a::other", inventory_name="a::two_old")
            ),
            "a platform's failure in two causes": lambda d: d["causes"][3]["tests"].__setitem__(
                0, test("manyhands", "a::one")
            ),
        }
        for label, change in rows.items():
            with self.subTest(label):
                with self.assertRaises(causes.CauseError):
                    causes.validate(mutate(change))

    def test_a_table_that_is_not_an_object_is_refused(self):
        with self.assertRaises(causes.CauseError):
            causes.validate([])


class LoadTests(TempDirTestCase):
    def test_load_reads_and_validates_a_file(self):
        path = self.write("causes.json", json.dumps(fixture()))
        self.assertEqual(causes.load(path)["causes"][0]["id"], "win-paths")

    def test_load_refuses_a_file_that_is_not_json(self):
        path = self.write("causes.json", "{")
        with self.assertRaises(causes.CauseError):
            causes.load(path)

    def test_load_refuses_a_table_that_fails_validation(self):
        data = fixture()
        data["causes"][0]["platform"] = "plan9"
        path = self.write("causes.json", json.dumps(data))
        with self.assertRaises(causes.CauseError):
            causes.load(path)


class CountsTests(unittest.TestCase):
    def test_counts_give_causes_single_failures_and_tests(self):
        got = causes.counts(fixture())
        self.assertEqual(got["causes"], 5)
        self.assertEqual(got["tests"], 3 + 1 + 2 + 1 + 1)
        # win-hostile, single-1 and single-2 hold one failure each.
        self.assertEqual(got["single"], 3)
        self.assertEqual(got["by_platform"]["windows"], {"causes": 3, "single": 2, "tests": 5})
        self.assertEqual(got["by_platform"]["macos"], {"causes": 2, "single": 1, "tests": 3})


class CheckNamesTests(unittest.TestCase):
    def test_a_table_that_matches_what_runs_reports_nothing_but_gated_causes(self):
        got = causes.check_names(fixture(), present())
        self.assertEqual(got["missing"], [])
        self.assertEqual(got["stale"], [])
        # win-hostile's one test is gated off Windows, so the cause has none.
        self.assertEqual(got["no_present"], ["win-hostile"])
        self.assertEqual(causes.causes_without_present_test(fixture(), present()), ["win-hostile"])

    def test_a_name_is_checked_for_its_causes_platform(self):
        here = present()
        here["macos"].discard(("manyhands", "b::four"))
        here["windows"].add(("manyhands", "b::four"))
        got = causes.check_names(fixture(), here)
        self.assertEqual(got["missing"], [("macos-var", "manyhands", "b::four")])
        self.assertEqual(got["no_present"], ["win-hostile"])

    def test_a_renamed_test_counts_by_its_name_today(self):
        here = present()
        here["windows"].discard(("manyhands", "a::two_new"))
        here["windows"].add(("manyhands", "a::two_old"))
        got = causes.check_names(fixture(), here)
        self.assertEqual(got["missing"], [("win-paths", "manyhands", "a::two_new")])

    def test_a_gone_test_with_no_reason_is_missing_and_with_one_is_not(self):
        here = present()
        here["windows"].discard(("manyhands", "c::five"))
        got = causes.check_names(fixture(), here)
        self.assertEqual(got["missing"], [("single-1", "manyhands", "c::five")])
        self.assertEqual(got["no_present"], ["win-hostile", "single-1"])

    def test_a_test_marked_absent_that_runs_is_stale(self):
        here = present()
        here["windows"].add(("manyhands::mutation_remote", "c4_hostile"))
        got = causes.check_names(fixture(), here)
        self.assertEqual(got["stale"], [("win-hostile", "manyhands::mutation_remote", "c4_hostile")])
        self.assertEqual(got["no_present"], [])

    def test_a_cause_keeps_standing_while_one_of_its_tests_runs(self):
        here = present()
        for name in (("manyhands", "a::one"), ("manyhands", "a::two_new")):
            here["windows"].discard(name)
        got = causes.check_names(fixture(), here)
        self.assertEqual(len(got["missing"]), 2)
        self.assertNotIn("win-paths", got["no_present"])

    def test_a_platform_without_tests_is_an_error(self):
        with self.assertRaises(causes.CauseError):
            causes.check_names(fixture(), {"windows": set()})


class JunitTests(TempDirTestCase):
    def write_junit(self, name, cases):
        body = "".join(
            f'<testcase name="{case}" classname="{binary}" time="0.1"/>'
            for binary, case in cases
        )
        return self.write(name, f'<testsuites><testsuite name="x">{body}</testsuite></testsuites>')

    def test_read_present_collects_binary_and_name_over_files(self):
        one = self.write_junit("one.xml", [("manyhands", "a::one"), ("manyhands::cli", "x")])
        two = self.write_junit("two.xml", [("manyhands", "b::two")])
        self.assertEqual(
            causes.read_present([one, two]),
            {("manyhands", "a::one"), ("manyhands::cli", "x"), ("manyhands", "b::two")},
        )

    def run_main(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = causes._main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def junit_files(self):
        win = self.write_junit(
            "win.xml",
            [("manyhands", "a::one"), ("manyhands", "a::two_new"), ("manyhands::cli", "local::three"), ("manyhands", "c::five")],
        )
        mac = self.write_junit(
            "mac.xml",
            [("manyhands", "a::one"), ("manyhands", "b::four"), ("manyhands::bin/manyhands", "d::six")],
        )
        return win, mac

    def test_check_prints_the_counts_and_the_gated_cause(self):
        table = self.write("causes.json", json.dumps(fixture()))
        win, mac = self.junit_files()
        code, out, _ = self.run_main("check", str(table), "--junit", f"windows={win}", "--junit", f"macos={mac}")
        self.assertEqual(code, 0)
        self.assertIn("causes: 5; holding a single failure: 3; tests: 8", out)
        self.assertIn("no present test: win-hostile", out)
        self.assertIn("missing 0, stale 0, causes without a present test 1", out)

    def test_check_fails_on_a_name_that_runs_nowhere(self):
        table = self.write("causes.json", json.dumps(fixture()))
        _, mac = self.junit_files()
        win = self.write_junit("win.xml", [("manyhands", "a::one")])
        code, out, _ = self.run_main("check", str(table), "--junit", f"windows={win}", "--junit", f"macos={mac}")
        self.assertEqual(code, 1)
        self.assertIn("missing: win-paths: manyhands::cli local::three", out)

    def test_check_without_junit_prints_the_counts_only(self):
        table = self.write("causes.json", json.dumps(fixture()))
        code, out, _ = self.run_main("check", str(table))
        self.assertEqual(code, 0)
        self.assertIn("windows: 3 causes, 2 single, 5 tests", out)
        self.assertIn("macos: 2 causes, 1 single, 3 tests", out)

    def test_check_refuses_a_bad_table_and_a_bad_junit_argument(self):
        table = self.write("causes.json", "[]")
        code, _, err = self.run_main("check", str(table))
        self.assertEqual(code, 1)
        self.assertIn("causes:", err)
        good = self.write("good.json", json.dumps(fixture()))
        code, _, err = self.run_main("check", str(good), "--junit", "linux=x.xml")
        self.assertEqual(code, 1)
        self.assertIn("PLATFORM=PATH", err)


class CommittedTableTests(unittest.TestCase):
    def test_the_committed_table_holds_to_its_shape(self):
        data = causes.load(COVERAGE / "cycle-04-causes.json")
        got = causes.counts(data)
        self.assertGreater(got["causes"], 0)
        self.assertEqual(
            {cause["platform"] for cause in data["causes"]}, set(causes.PLATFORMS)
        )
        singles = [c for c in data["causes"] if c["id"].startswith(causes.SINGLE_PREFIX)]
        self.assertEqual(
            [c["id"] for c in singles], [f"single-{n}" for n in range(1, len(singles) + 1)]
        )


if __name__ == "__main__":
    unittest.main()
