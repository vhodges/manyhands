"""Unit tests of scripts/test-times.py (Wave 08 Cycle 05, design Part F).

Run: python3 -B -m unittest discover -s scripts/tests

The script's name has a hyphen, so it is imported by path. The tests write
their own small JUnit files and read no run's artifacts; the one test that
reads repository files reads .config/test-times.json and Cargo.toml.
"""

import contextlib
import hashlib
import importlib.util
import io
import json
import os
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

REPOSITORY = Path(__file__).resolve().parents[2]


def load_script():
    spec = importlib.util.spec_from_file_location(
        "test_times", REPOSITORY / "scripts" / "test-times.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


tt = load_script()


def junit(cases, wall=100.0):
    """JUnit text for cases of (binary, name, seconds)."""
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        f'<testsuites name="nextest-run" tests="{len(cases)}" failures="0" time="{wall}">',
    ]
    for binary, name, seconds in cases:
        lines.append(
            f'<testcase name="{name}" classname="{binary}" time="{seconds}"/>'
        )
    lines.append("</testsuites>")
    return "\n".join(lines) + "\n"


class TempDirTestCase(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.dir = Path(holder.name)

    def write(self, name, text):
        path = self.dir / name
        path.write_text(text, encoding="utf-8")
        return path

    def write_junit(self, name, cases, wall=100.0):
        return self.write(name, junit(cases, wall))


def sample_baseline(count=60, seconds=2.0, binary_seconds=None):
    """A baseline whose sample holds `count` tests of `seconds` each."""
    binaries = binary_seconds or {
        "manyhands": {"tests": 100, "seconds": 1000.0},
        "manyhands::mutation_remote": {"tests": 50, "seconds": 500.0},
    }
    return {
        "source": {"run": "1", "job": "job", "commit": "abc", "date": "2026-12-20"},
        "budget": 1.25,
        "slowest_speed": 1.8,
        "ssh_targets": ["manyhands::mutation_remote"],
        "totals": {
            "tests": sum(b["tests"] for b in binaries.values()),
            "seconds": sum(b["seconds"] for b in binaries.values()),
        },
        "binaries": binaries,
        "sample": {f"manyhands t{i}": seconds for i in range(count)},
    }


def sample_cases(factor=1.0, count=60, seconds=2.0):
    return [("manyhands", f"t{i}", seconds * factor) for i in range(count)]


class ParsingTest(TempDirTestCase):
    def test_one_file(self):
        path = self.write_junit(
            "a.xml", [("manyhands", "x::a", 1.5), ("manyhands::cli", "b", 2.0)], wall=42.5
        )
        cases, wall = tt.parse_junit([path])
        self.assertEqual(
            cases, [("manyhands", "x::a", 1.5), ("manyhands::cli", "b", 2.0)]
        )
        self.assertEqual(wall, 42.5)

    def test_several_files_are_one_run(self):
        one = self.write_junit("1.xml", [("manyhands", "a", 1.0)], wall=30.0)
        two = self.write_junit("2.xml", [("manyhands", "b", 2.0)], wall=50.0)
        cases, wall = tt.parse_junit([one, two])
        self.assertEqual(cases, [("manyhands", "a", 1.0), ("manyhands", "b", 2.0)])
        self.assertEqual(wall, 50.0, "partitions run side by side: the longest")

    def test_a_missing_time_is_zero(self):
        path = self.write(
            "a.xml",
            '<testsuites time="3"><testcase name="a" classname="b"/></testsuites>',
        )
        self.assertEqual(tt.parse_junit([path])[0], [("b", "a", 0.0)])

    def test_a_testsuite_root_has_no_wall(self):
        path = self.write(
            "a.xml", '<testsuite><testcase name="a" classname="b" time="1"/></testsuite>'
        )
        self.assertEqual(tt.parse_junit([path]), ([("b", "a", 1.0)], 0.0))

    def test_unreadable_and_malformed_files_raise(self):
        bad = {
            "not xml": "<testsuites",
            "wrong root": "<html/>",
            "bad time": '<testsuites><testcase name="a" classname="b" time="x"/></testsuites>',
            "no name": '<testsuites><testcase classname="b" time="1"/></testsuites>',
            "bad wall": '<testsuites time="x"/>',
        }
        for label, text in bad.items():
            with self.subTest(label):
                path = self.write("bad.xml", text)
                with self.assertRaises(tt.InputError):
                    tt.parse_junit([path])
        with self.assertRaises(tt.InputError):
            tt.parse_junit([self.dir / "missing.xml"])


class SpeedTest(unittest.TestCase):
    def evaluate(self, cases, baseline=None):
        return tt.evaluate(cases, 10.0, baseline or sample_baseline())

    def test_speed_is_the_median_of_the_sample_ratios(self):
        cases = sample_cases(1.0)
        # 60 tests: 20 at 1.0, 20 at 2.0, 20 at 3.0 times; median ratio 2.0.
        cases = [
            (b, n, s * (1 + i // 20)) for i, (b, n, s) in enumerate(cases)
        ]
        result = self.evaluate(cases)
        self.assertEqual(result["speed"], 2.0)
        self.assertFalse(result["stale"])
        self.assertEqual(result["matched"], 60)

    def test_only_sample_tests_present_in_the_run_count(self):
        cases = sample_cases(1.5) + [("manyhands", "other", 99.0)]
        result = self.evaluate(cases)
        self.assertEqual(result["speed"], 1.5)
        self.assertEqual(result["matched"], 60)

    def test_stale_under_fifty_present(self):
        result = self.evaluate(sample_cases(1.5, count=49))
        self.assertTrue(result["stale"])
        self.assertEqual(result["matched"], 49)
        self.assertEqual(result["speed"], 1.0, "normalized figures equal raw ones")
        self.assertEqual(
            result["totals"]["whole"]["normalized"], result["totals"]["whole"]["raw"]
        )
        self.assertEqual(sum("stale" in w for w in result["warnings"]), 1)

    def test_a_speed_that_is_not_positive_or_finite_is_stale_not_an_error(self):
        # Fix wave, finding 10: a median of 0 divided the totals by zero.
        for label, factor in (("zero", 0.0), ("negative", -1.0), ("infinite", float("inf")), ("nan", float("nan"))):
            with self.subTest(label):
                result = self.evaluate(sample_cases(factor))
                self.assertTrue(result["stale"])
                self.assertEqual(result["speed"], 1.0)
                whole = result["totals"]["whole"]
                self.assertEqual(repr(whole["normalized"]), repr(whole["raw"]))
                [warning] = [w for w in result["warnings"] if "stale" in w]
                self.assertIn("not positive", warning)
                self.assertNotIn("fewer than", warning)
                self.assertIn("not normalized", tt.render_summary(result, sample_cases(factor), 5))

    def test_fifty_present_is_not_stale(self):
        result = self.evaluate(sample_cases(1.5, count=50))
        self.assertFalse(result["stale"])
        self.assertEqual(result["speed"], 1.5)
        self.assertFalse(any("stale" in w for w in result["warnings"]))


class WarningsTest(unittest.TestCase):
    """Whole baseline 1500 s, SSH 500 s; budget 1.25 and ceiling 2.25 times."""

    def run_at(self, speed, whole, ssh):
        """A run whose sample ran `speed` times the baseline's, with the
        given raw whole and SSH totals."""
        cases = sample_cases(speed)
        sample_total = sum(c[2] for c in cases)
        cases.append(("manyhands::mutation_remote", "ssh", ssh))
        cases.append(("manyhands", "rest", whole - sample_total - ssh))
        return tt.evaluate(cases, 10.0, sample_baseline())

    def test_no_warning_at_the_baseline(self):
        result = self.run_at(1.0, 1500.0, 500.0)
        self.assertEqual(result["warnings"], [])

    def test_normalized_whole_at_just_under_just_over(self):
        # speed 1: normalized == raw; the limit is 1.25 * 1500 = 1875.
        self.assertEqual(self.run_at(1.0, 1875.0, 500.0)["warnings"], [])
        result = self.run_at(1.0, 1875.5, 500.0)
        self.assertEqual(len(result["warnings"]), 1)
        self.assertIn("normalized", result["warnings"][0])
        self.assertIn("whole", result["warnings"][0])
        self.assertEqual(self.run_at(1.0, 1874.5, 500.0)["warnings"], [])

    def test_normalized_ssh_at_just_under_just_over(self):
        # the limit is 1.25 * 500 = 625.
        self.assertEqual(self.run_at(1.0, 1500.0, 625.0)["warnings"], [])
        result = self.run_at(1.0, 1500.0, 625.5)
        self.assertEqual(len(result["warnings"]), 1)
        self.assertIn("normalized", result["warnings"][0])
        self.assertIn("SSH", result["warnings"][0])

    def test_normalized_figures_divide_by_the_speed(self):
        # Everything 1.5 times slower: raw 2250 normalizes to 1500.
        result = self.run_at(1.5, 2250.0, 750.0)
        self.assertEqual(result["warnings"], [])
        whole = result["totals"]["whole"]
        self.assertEqual(whole["raw"], 2250.0)
        self.assertAlmostEqual(whole["normalized"], 1500.0)

    def test_raw_ceiling_is_two_and_a_quarter_times(self):
        # ceiling 2.25 * 1500 = 3375 whole, 2.25 * 500 = 1125 SSH. At speed
        # 1.5 normalized is raw / 1.5, so raw 3375 normalizes to 2250 and
        # also trips the normalized budget; the raw warning is the new one.
        result = self.run_at(1.5, 3375.0, 750.0)
        self.assertFalse(any("raw" in w for w in result["warnings"]))
        result = self.run_at(1.5, 3375.5, 750.0)
        self.assertTrue(any("raw" in w and "whole" in w for w in result["warnings"]))
        result = self.run_at(1.5, 2250.0, 1125.5)
        self.assertTrue(any("raw" in w and "SSH" in w for w in result["warnings"]))
        result = self.run_at(1.5, 2250.0, 1125.0)
        self.assertFalse(any("raw" in w for w in result["warnings"]))

    def test_each_breach_is_its_own_warning(self):
        result = self.run_at(1.0, 4000.0, 2000.0)
        self.assertEqual(len(result["warnings"]), 4, result["warnings"])
        for needle in ("normalized", "raw", "whole", "SSH"):
            self.assertTrue(any(needle in w for w in result["warnings"]), needle)

    def test_a_warning_says_figure_budget_and_meaning(self):
        warning = self.run_at(1.0, 1900.0, 500.0)["warnings"][0]
        self.assertIn("1,900", warning)
        self.assertIn("1,875", warning)
        self.assertIn("1.25", warning)

    def test_the_budget_comes_from_the_baseline(self):
        baseline = sample_baseline()
        baseline["budget"] = 0.5
        cases = sample_cases(1.0) + [("manyhands", "rest", 1380.0)]
        result = tt.evaluate(cases, 10.0, baseline)
        self.assertTrue(any("normalized" in w and "whole" in w for w in result["warnings"]))


class SummaryTest(unittest.TestCase):
    def setUp(self):
        self.cases = sample_cases(1.0) + [
            ("manyhands::new_binary", "slow", 30.0),
            ("manyhands::new_binary", "fast", 5.0),
        ]
        self.result = tt.evaluate(self.cases, 1234.5, sample_baseline())

    def test_the_summary_holds_its_parts(self):
        text = tt.render_summary(self.result, self.cases, 40)
        self.assertIn("Speed", text)
        self.assertIn("1.00", text)
        self.assertIn("1234.5", text)
        self.assertIn("| Whole run", text)
        self.assertIn("| SSH-harness targets", text)
        for binary in ("manyhands", "manyhands::mutation_remote", "manyhands::new_binary"):
            self.assertIn(f"`{binary}`", text)
        self.assertIn("slowest", text.lower())

    def test_binaries_are_costliest_first_with_change(self):
        text = tt.render_summary(self.result, self.cases, 40)
        new = text.index("`manyhands::new_binary`")
        remote = text.index("`manyhands::mutation_remote`")
        # new_binary 35 s, the library 120 s, mutation_remote absent (0 s).
        self.assertLess(text.index("| `manyhands` |"), new)
        self.assertLess(new, remote)
        self.assertIn("-100.0%", text, "a binary the run lacks")
        self.assertIn("new", text, "a binary the baseline lacks")

    def test_the_slowest_list_is_limited_and_ordered(self):
        text = tt.render_summary(self.result, self.cases, 1)
        lines = [l for l in text.splitlines() if l.strip().endswith("slow") or l.strip().endswith("fast")]
        self.assertEqual(len(lines), 1, "one test fits")
        self.assertIn("30.000  manyhands::new_binary  slow", lines[0])
        self.assertNotIn("manyhands::new_binary  fast", text)

    def test_stale_baseline_is_stated(self):
        cases = sample_cases(1.0, count=10)
        result = tt.evaluate(cases, 1.0, sample_baseline())
        self.assertIn("stale", tt.render_summary(result, cases, 5).lower())


class BaselineTest(TempDirTestCase):
    def cargo(self, targets):
        text = ['[package]\nname = "x"\n']
        for name, harness in targets:
            text.append(f'\n[[test]]\nname = "{name}"\n')
            if harness is False:
                text.append("harness = false\n")
        return self.write("Cargo.toml", "".join(text))

    def cases(self):
        cases = []
        for i in range(400):
            cases.append(("manyhands", f"mod::t{i}", 1.0 + (i % 59)))
        cases += [
            ("manyhands", "too_fast", 0.999),
            ("manyhands", "too_slow", 60.001),
            ("manyhands::ssh_fixture", "timer", 5.0),
            ("manyhands::mutation_remote", "c1_a", 4.0),
        ]
        cases += [("manyhands::mutation_remote", f"c5_x_{i}", 3.0) for i in range(100)]
        return cases

    def build(self, cases=None, **extra):
        junit_path = self.write_junit("run.xml", cases or self.cases())
        out = self.dir / "baseline.json"
        argv = [
            "baseline", str(junit_path), "--run", "7", "--job", "linux",
            "--commit", "abcdef0", "--date", "2026-12-20",
            "--slowest-speed", "1.8", "--out", str(out),
            "--cargo-toml", str(self.cargo([("a", True), ("b", False), ("ssh_fixture", False)])),
        ]
        argv += extra.get("argv", [])
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(tt.main(argv), 0)
        return json.loads(out.read_text(encoding="utf-8")), out

    def test_the_sample_is_chosen_by_the_stated_hash(self):
        cases = self.cases()
        baseline, _ = self.build(cases)
        expected = {}
        for binary, name, seconds in cases:
            key = f"{binary} {name}"
            if (
                1.0 <= seconds <= 60.0
                and binary != "manyhands::ssh_fixture"
                and int(hashlib.sha256(key.encode()).hexdigest(), 16) % 16 == 0
            ):
                expected[key] = seconds
        self.assertGreater(len(expected), 10)
        self.assertEqual(baseline["sample"], expected)
        self.assertNotIn("manyhands too_fast", baseline["sample"])
        self.assertNotIn("manyhands too_slow", baseline["sample"])
        self.assertNotIn("manyhands::ssh_fixture timer", baseline["sample"])

    def test_the_sample_is_the_same_twice(self):
        first, first_path = self.build()
        text = first_path.read_text(encoding="utf-8")
        second, second_path = self.build()
        self.assertEqual(text, second_path.read_text(encoding="utf-8"))
        self.assertEqual(first, second)

    def test_sample_boundaries_are_inclusive(self):
        picked = []
        i = 0
        while len(picked) < 2:
            key = f"manyhands b{i}"
            if int(hashlib.sha256(key.encode()).hexdigest(), 16) % 16 == 0:
                picked.append(f"b{i}")
            i += 1
        cases = [("manyhands", picked[0], 1.0), ("manyhands", picked[1], 60.0)]
        baseline, _ = self.build(cases)
        self.assertEqual(len(baseline["sample"]), 2)

    def test_the_file_records_source_totals_and_targets(self):
        cases = self.cases()
        baseline, _ = self.build(cases)
        self.assertEqual(
            baseline["source"],
            {"run": "7", "job": "linux", "commit": "abcdef0", "date": "2026-12-20"},
        )
        self.assertEqual(baseline["budget"], 1.25)
        self.assertEqual(baseline["slowest_speed"], 1.8)
        self.assertEqual(
            baseline["ssh_targets"], ["manyhands::b", "manyhands::ssh_fixture"]
        )
        self.assertEqual(baseline["totals"]["tests"], len(cases))
        self.assertAlmostEqual(
            baseline["totals"]["seconds"], sum(c[2] for c in cases), places=3
        )
        remote = baseline["binaries"]["manyhands::mutation_remote"]
        self.assertEqual(remote["tests"], 101)
        self.assertAlmostEqual(remote["seconds"], 304.0, places=3)

    def test_slowest_speed_defaults_to_the_existing_file(self):
        _, out = self.build()
        junit_path = self.dir / "run.xml"
        argv = [
            "baseline", str(junit_path), "--run", "8", "--job", "linux",
            "--commit", "fff", "--date", "2027-01-01", "--out", str(out),
            "--cargo-toml", str(self.dir / "Cargo.toml"),
        ]
        existing = json.loads(out.read_text(encoding="utf-8"))
        existing["slowest_speed"] = 2.5
        existing["budget"] = 0.5
        out.write_text(json.dumps(existing), encoding="utf-8")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(tt.main(argv), 0)
        again = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(again["slowest_speed"], 2.5)
        self.assertEqual(again["budget"], 0.5)
        self.assertEqual(again["source"]["run"], "8")

    def test_no_slowest_speed_and_no_file_is_a_usage_error(self):
        junit_path = self.write_junit("run.xml", self.cases())
        argv = [
            "baseline", str(junit_path), "--run", "8", "--job", "j", "--commit", "c",
            "--date", "d", "--out", str(self.dir / "none.json"),
            "--cargo-toml", str(self.cargo([("b", False)])),
        ]
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(tt.main(argv), 2)


class ReportCommandTest(TempDirTestCase):
    def setUp(self):
        super().setUp()
        self.baseline = self.write("baseline.json", json.dumps(sample_baseline()))
        self.fast = self.write_junit("fast.xml", sample_cases(1.0))
        self.slow = self.write_junit(
            "slow.xml", sample_cases(1.0) + [("manyhands", "rest", 5000.0)]
        )

    def report(self, junit_path, *extra, env=None):
        out, err = io.StringIO(), io.StringIO()
        environment = {"GITHUB_ACTIONS": "", "GITHUB_STEP_SUMMARY": ""}
        environment.update(env or {})
        with mock.patch.dict(os.environ, environment), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = tt.main(
                ["report", str(junit_path), "--baseline", str(self.baseline), *extra]
            )
        return code, out.getvalue(), err.getvalue()

    def test_summary_goes_to_the_file_when_given(self):
        target = self.dir / "summary.md"
        code, out, err = self.report(
            self.fast, "--summary", str(target),
            env={"GITHUB_STEP_SUMMARY": str(self.dir / "step.md")},
        )
        self.assertEqual((code, out, err), (0, "", ""))
        self.assertIn("Speed", target.read_text(encoding="utf-8"))
        self.assertFalse((self.dir / "step.md").exists())

    def test_summary_is_appended_to_the_step_summary(self):
        step = self.dir / "step.md"
        step.write_text("earlier\n", encoding="utf-8")
        code, out, _ = self.report(self.fast, env={"GITHUB_STEP_SUMMARY": str(step)})
        self.assertEqual((code, out), (0, ""))
        text = step.read_text(encoding="utf-8")
        self.assertTrue(text.startswith("earlier\n"))
        self.assertIn("Speed", text)

    def test_summary_is_printed_otherwise(self):
        code, out, _ = self.report(self.fast)
        self.assertEqual(code, 0)
        self.assertIn("Speed", out)

    def test_warnings_are_annotations_under_github_actions(self):
        target = self.dir / "summary.md"
        code, out, err = self.report(
            self.slow, "--summary", str(target), env={"GITHUB_ACTIONS": "true"}
        )
        self.assertEqual(code, 0, "warnings never fail")
        lines = out.splitlines()
        self.assertTrue(lines)
        for line in lines:
            self.assertTrue(line.startswith("::warning title=Test time::"), line)
        self.assertEqual(err, "")

    def test_warnings_go_to_stderr_elsewhere(self):
        target = self.dir / "summary.md"
        code, out, err = self.report(self.slow, "--summary", str(target))
        self.assertEqual((code, out), (0, ""))
        lines = err.splitlines()
        self.assertTrue(lines)
        for line in lines:
            self.assertTrue(line.startswith("warning: "), line)

    def test_warnings_come_out_even_when_the_summary_cannot_be_written(self):
        # Fix wave, finding 10: they used to follow the write.
        code, out, err = self.report(self.slow, "--summary", str(self.dir))
        self.assertEqual(code, 1)
        self.assertIn("summary:", err)
        self.assertIn("warning: ", err)
        self.assertLess(err.index("warning: "), err.index("summary:"))

    def test_a_run_whose_sample_took_no_time_still_reports(self):
        zero = self.write_junit("zero.xml", sample_cases(0.0))
        target = self.dir / "summary.md"
        code, out, err = self.report(zero, "--summary", str(target))
        self.assertEqual((code, out), (0, ""))
        self.assertIn("Speed", target.read_text(encoding="utf-8"))
        self.assertIn("stale", err)

    def test_only_true_means_github_actions(self):
        _, out, err = self.report(
            self.slow, "--summary", str(self.dir / "s.md"),
            env={"GITHUB_ACTIONS": "false"},
        )
        self.assertEqual(out, "")
        self.assertIn("warning: ", err)

    def test_several_files_are_one_run(self):
        out, err = io.StringIO(), io.StringIO()
        half = len(sample_cases()) // 2
        one = self.write_junit("one.xml", sample_cases()[:half])
        two = self.write_junit("two.xml", sample_cases()[half:])
        with mock.patch.dict(os.environ, {"GITHUB_ACTIONS": "", "GITHUB_STEP_SUMMARY": ""}), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = tt.main(
                ["report", str(one), str(two), "--baseline", str(self.baseline)]
            )
        self.assertEqual(code, 0)
        self.assertIn("60 of 60", out.getvalue())

    def test_exit_codes(self):
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(tt.main(["report"]), 2)
            self.assertEqual(tt.main([]), 2)
            self.assertEqual(tt.main(["nonsense"]), 2)
            self.assertEqual(
                tt.main(["report", str(self.dir / "missing.xml"),
                         "--baseline", str(self.baseline)]), 1)
            broken = self.write("broken.xml", "<testsuites")
            self.assertEqual(
                tt.main(["report", str(broken), "--baseline", str(self.baseline)]), 1)
            self.assertEqual(
                tt.main(["report", str(self.fast),
                         "--baseline", str(self.dir / "absent.json")]), 1)
            bad = self.write("bad.json", "{}")
            self.assertEqual(
                tt.main(["report", str(self.fast), "--baseline", str(bad)]), 1)

    def test_slowest_count_is_an_option(self):
        _, out, _ = self.report(self.slow, "--slowest", "1")
        self.assertIn("5000.000  manyhands  rest", out)
        self.assertNotIn("manyhands  t1\n", out)


class RepositoryBaselineTest(unittest.TestCase):
    def test_ssh_targets_are_the_harness_free_test_targets(self):
        baseline = json.loads(
            (REPOSITORY / ".config" / "test-times.json").read_text(encoding="utf-8")
        )
        cargo = tomllib.loads((REPOSITORY / "Cargo.toml").read_text(encoding="utf-8"))
        expected = sorted(
            f"manyhands::{target['name']}"
            for target in cargo["test"]
            if target.get("harness") is False
        )
        self.assertEqual(len(expected), 11)
        self.assertEqual(baseline["ssh_targets"], expected)


if __name__ == "__main__":
    unittest.main()
