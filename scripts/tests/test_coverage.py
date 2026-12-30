"""Unit tests of scripts/coverage/ (Wave 08 Cycle 05, design Parts B and C).

Run: python3 -B -m unittest discover -s scripts/tests

They write small fixtures of their own and never read target/coverage/inputs/
or run an LLVM tool. The parts of the tools that call llvm-cov and
llvm-profdata, and cargo, are exercised by the design checkpoint's trial.
"""

import contextlib
import hashlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

REPOSITORY = Path(__file__).resolve().parents[2]
COVERAGE = REPOSITORY / "scripts" / "coverage"
sys.path.insert(0, str(COVERAGE))

import group  # noqa: E402
import measure  # noqa: E402
import product  # noqa: E402
import selection  # noqa: E402


class TempDirTestCase(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.dir = Path(holder.name)

    def write(self, name, text=""):
        path = self.dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path


class GroupKeyTests(unittest.TestCase):
    SOLO = frozenset(
        {
            ("manyhands", "repository::discovery::tests::big"),
            ("manyhands::mutation_remote", "c5_lifecycle_child_big_case"),
        }
    )

    def test_table(self):
        table = [
            # Rule 2: a name with `::` is its test module.
            (
                "manyhands",
                "repository::promotion::run_tests::context_cleanup",
                "manyhands repository::promotion::run_tests",
            ),
            (
                "manyhands::bin/manyhands",
                "desktop::model::relationships::tests::a_row",
                "manyhands::bin/manyhands desktop::model::relationships::tests",
            ),
            ("manyhands::cli", "inventory::lists_everything", "manyhands::cli inventory"),
            ("manyhands", "top::case", "manyhands top"),
            # Rule 2 first, whatever the binary: an SSH target's module name.
            (
                "manyhands::mutation_remote",
                "conformance::every_case",
                "manyhands::mutation_remote conformance",
            ),
            # Rule 3: an SSH-harness target's first three words, or the name.
            (
                "manyhands::mutation_remote",
                "c5_lifecycle_child_something_long",
                "manyhands::mutation_remote c5_lifecycle_child",
            ),
            (
                "manyhands::mutation_remote",
                "c5_resume_complete",
                "manyhands::mutation_remote c5_resume_complete",
            ),
            (
                "manyhands::cli_remote",
                "c4_exits_x",
                "manyhands::cli_remote c4_exits_x",
            ),
            (
                "manyhands::ssh_fixture",
                "only_two",
                "manyhands::ssh_fixture only_two",
            ),
            ("manyhands::ssh_fixture", "single", "manyhands::ssh_fixture single"),
            # Rule 4: any other name without `::`, two words or the name.
            ("manyhands::cli", "index_lists_things_twice", "manyhands::cli index_lists"),
            ("manyhands::cli", "index_lists", "manyhands::cli index_lists"),
            ("manyhands::local_authoring", "context", "manyhands::local_authoring context"),
            (
                "manyhands::local_authoring",
                "context_rejects_comment_directories",
                "manyhands::local_authoring context_rejects",
            ),
            # Rule 1: a solo test is a group of its own.
            (
                "manyhands",
                "repository::discovery::tests::big",
                "manyhands solo repository::discovery::tests::big",
            ),
            (
                "manyhands::mutation_remote",
                "c5_lifecycle_child_big_case",
                "manyhands::mutation_remote solo c5_lifecycle_child_big_case",
            ),
        ]
        for binary, name, expected in table:
            with self.subTest(binary=binary, name=name):
                self.assertEqual(group.group_key(binary, name, self.SOLO), expected)

    def test_a_sibling_of_a_solo_test_is_not_solo(self):
        # The same module, another name; and the same name in another binary.
        self.assertEqual(
            group.group_key("manyhands", "repository::discovery::tests::small", self.SOLO),
            "manyhands repository::discovery::tests",
        )
        self.assertEqual(
            group.group_key("manyhands::cli", "repository::discovery::tests::big", self.SOLO),
            "manyhands::cli repository::discovery::tests",
        )

    def test_the_kind_of_a_group(self):
        solo = self.SOLO
        table = [
            ("manyhands", "a::b::c", "module"),
            ("manyhands", "repository::discovery::tests::big", "solo"),
            ("manyhands::mutation_remote", "c5_resume_complete", "words"),
            ("manyhands::mutation_remote", "c5_resume_complete_more", "words"),
            ("manyhands::mutation_remote", "c5_resume", "short"),
            ("manyhands::cli", "index_lists_more", "words"),
            ("manyhands::cli", "index_lists", "words"),
            ("manyhands::cli", "index", "short"),
        ]
        for binary, name, kind in table:
            with self.subTest(binary=binary, name=name):
                self.assertEqual(group.group_kind(binary, name, solo), kind)

    def test_ssh_targets_are_the_harness_false_targets_of_cargo_toml(self):
        cargo = tomllib.loads((REPOSITORY / "Cargo.toml").read_text(encoding="utf-8"))
        names = {
            f"manyhands::{target['name']}"
            for target in cargo["test"]
            if target.get("harness") is False
        }
        self.assertEqual(set(group.SSH_TARGETS), names)
        self.assertEqual(len(group.SSH_TARGETS), 11)

    def test_key_round_trip(self):
        for key, parts in [
            ("manyhands repository::x", ("manyhands", "group", "repository::x")),
            ("manyhands::mutation_remote c5_resume_x", ("manyhands::mutation_remote", "group", "c5_resume_x")),
            ("manyhands solo a::b::c", ("manyhands", "solo", "a::b::c")),
            ("manyhands::bin/manyhands-cli *small", ("manyhands::bin/manyhands-cli", "small", "*small")),
        ]:
            self.assertEqual(group.split_key(key), parts)


class DirectoryNameTests(unittest.TestCase):
    def test_names_are_filename_safe_stable_and_distinct(self):
        keys = [
            "manyhands repository::promotion::run_tests",
            "manyhands::bin/manyhands desktop::model::relationships::tests",
            "manyhands solo repository::promotion::run_tests",
            "manyhands repository::promotion::run-tests",
            "manyhands::cli index_lists",
            "manyhands::bin/manyhands-cli *small",
        ]
        names = [group.directory_name(key) for key in keys]
        self.assertEqual(len(set(names)), len(keys))
        for key, name in zip(keys, names):
            with self.subTest(key=key):
                self.assertRegex(name, r"^[A-Za-z0-9][A-Za-z0-9_.+-]*$")
                self.assertEqual(name, group.directory_name(key))
                self.assertLessEqual(len(name), 133)

    def test_a_very_long_key_is_shortened_and_stays_distinct(self):
        long_one = "manyhands " + "::".join(["module_with_a_long_name"] * 30) + "::a"
        long_two = "manyhands " + "::".join(["module_with_a_long_name"] * 30) + "::b"
        first, second = group.directory_name(long_one), group.directory_name(long_two)
        self.assertNotEqual(first, second)
        self.assertLessEqual(len(first), 133)
        self.assertLessEqual(len(second), 133)


class GroupCommandTests(TempDirTestCase):
    def run_group(self, *args, solo=None):
        env = {key: value for key, value in os.environ.items() if key != "MANYHANDS_COVERAGE_SOLO"}
        if solo is not None:
            env["MANYHANDS_COVERAGE_SOLO"] = str(solo)
        return subprocess.run(
            [sys.executable, "-B", str(COVERAGE / "group.py"), *args],
            capture_output=True,
            text=True,
            env=env,
        )

    def test_prints_the_directory_name_and_the_key(self):
        done = self.run_group("manyhands", "repository::x::tests::a")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(
            done.stdout.strip(), group.directory_name("manyhands repository::x::tests")
        )
        done = self.run_group("--key", "manyhands", "repository::x::tests::a")
        self.assertEqual(done.stdout.strip(), "manyhands repository::x::tests")

    def test_reads_the_solo_list_from_the_variable(self):
        solo = self.write("solo.txt", "manyhands repository::x::tests::a\n\n")
        done = self.run_group("--key", "manyhands", "repository::x::tests::a", solo=solo)
        self.assertEqual(done.stdout.strip(), "manyhands solo repository::x::tests::a")
        done = self.run_group("--key", "manyhands", "repository::x::tests::b", solo=solo)
        self.assertEqual(done.stdout.strip(), "manyhands repository::x::tests")

    def test_load_solo_reads_binary_and_name(self):
        path = self.write("solo.txt", "a b\nmanyhands::bin/manyhands c::d\n")
        self.assertEqual(
            group.load_solo(path), {("a", "b"), ("manyhands::bin/manyhands", "c::d")}
        )

    def test_a_bad_solo_line_is_an_error(self):
        path = self.write("solo.txt", "just-one-word\n")
        with self.assertRaises(group.SoloError):
            group.load_solo(path)

    def test_usage_error(self):
        self.assertEqual(self.run_group("only-one").returncode, 2)


class RunnerTests(TempDirTestCase):
    """runner.sh with `env` as the stand-in command (design Part C)."""

    RUNNER = COVERAGE / "runner.sh"

    def setUp(self):
        super().setUp()
        self.env_tool = shutil.which("env")
        self.groups = self.dir / "run" / "groups"

    def run_runner(self, *command, environment=None, groups=True):
        env = {"PATH": os.environ["PATH"], "MANYHANDS_COVERAGE_PYTHON": sys.executable}
        if groups:
            env["MANYHANDS_COVERAGE_GROUPS"] = str(self.groups)
        env.update(environment or {})
        return subprocess.run(
            ["sh", str(self.RUNNER), *command], capture_output=True, text=True, env=env
        )

    @staticmethod
    def variables(done):
        return dict(line.split("=", 1) for line in done.stdout.splitlines() if "=" in line)

    def test_the_runner_is_executable_posix_shell(self):
        self.assertTrue(os.access(self.RUNNER, os.X_OK))
        self.assertTrue(self.RUNNER.read_text(encoding="utf-8").startswith("#!/bin/sh"))

    def test_a_test_process_is_filed_under_its_group(self):
        done = self.run_runner(
            self.env_tool,
            environment={
                "NEXTEST_BINARY_ID": "manyhands",
                "NEXTEST_TEST_NAME": "repository::x::tests::one",
            },
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        key = "manyhands repository::x::tests"
        directory = self.groups / group.directory_name(key)
        self.assertEqual(
            self.variables(done)["LLVM_PROFILE_FILE"], str(directory / "%1m.profraw")
        )
        self.assertTrue(directory.is_dir())
        self.assertEqual((directory / "binary").read_text().strip(), self.env_tool)
        self.assertEqual((directory / "key").read_text().strip(), key)

    def test_a_second_test_of_the_group_shares_the_directory(self):
        for name in ("repository::x::tests::one", "repository::x::tests::two"):
            done = self.run_runner(
                self.env_tool,
                environment={"NEXTEST_BINARY_ID": "manyhands", "NEXTEST_TEST_NAME": name},
            )
            self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(len(list(self.groups.iterdir())), 1)

    def test_a_solo_test_has_its_own_directory(self):
        solo = self.write("solo.txt", "manyhands repository::x::tests::one\n")
        environment = {
            "NEXTEST_BINARY_ID": "manyhands",
            "MANYHANDS_COVERAGE_SOLO": str(solo),
        }
        done = self.run_runner(
            self.env_tool,
            environment={**environment, "NEXTEST_TEST_NAME": "repository::x::tests::one"},
        )
        own = self.groups / group.directory_name("manyhands solo repository::x::tests::one")
        self.assertEqual(self.variables(done)["LLVM_PROFILE_FILE"], str(own / "%1m.profraw"))
        self.assertEqual(
            (own / "key").read_text().strip(), "manyhands solo repository::x::tests::one"
        )
        done = self.run_runner(
            self.env_tool,
            environment={**environment, "NEXTEST_TEST_NAME": "repository::x::tests::two"},
        )
        shared = self.groups / group.directory_name("manyhands repository::x::tests")
        self.assertEqual(
            self.variables(done)["LLVM_PROFILE_FILE"], str(shared / "%1m.profraw")
        )
        self.assertNotEqual(own, shared)

    def test_the_list_phase_writes_beside_the_groups(self):
        done = self.run_runner(self.env_tool, environment={"NEXTEST_BINARY_ID": "manyhands"})
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(
            self.variables(done)["LLVM_PROFILE_FILE"],
            str(self.groups.parent / "list" / "%1m.profraw"),
        )
        self.assertFalse(self.groups.exists())

    def test_without_the_variable_the_command_runs_unchanged(self):
        done = self.run_runner(
            self.env_tool,
            environment={
                "LLVM_PROFILE_FILE": "unchanged.profraw",
                "NEXTEST_BINARY_ID": "manyhands",
                "NEXTEST_TEST_NAME": "a::b",
            },
            groups=False,
        )
        self.assertEqual(self.variables(done)["LLVM_PROFILE_FILE"], "unchanged.profraw")
        self.assertFalse(self.groups.exists())

    def test_arguments_and_exit_status_pass_through(self):
        done = self.run_runner(
            "sh", "-c", 'printf "%s|" "$@"; exit 7', "sh", "a", "b c", groups=False
        )
        self.assertEqual(done.returncode, 7)
        self.assertEqual(done.stdout, "a|b c|")
        done = self.run_runner(
            "sh",
            "-c",
            'printf "%s|" "$@"; exit 3',
            "sh",
            "x y",
            environment={"NEXTEST_BINARY_ID": "manyhands", "NEXTEST_TEST_NAME": "m::t"},
        )
        self.assertEqual(done.returncode, 3)
        self.assertEqual(done.stdout, "x y|")


class ProductPathTests(unittest.TestCase):
    def test_table(self):
        table = [
            ("src/lib.rs", True),
            ("src/main.rs", True),
            ("src/bin/manyhands-cli.rs", True),
            ("src/repository/discovery.rs", True),
            ("src/repository/tests_helper.rs", True),
            ("src/repository/contests.rs", True),
            ("src/repository/tests.rs", False),
            ("src/repository/read/tests.rs", False),
            ("src/repository/foo_tests.rs", False),
            ("src/repository/foo_tests/bar.rs", False),
            ("src/desktop/model/activity_tests/state.rs", False),
            ("src/desktop/test_support/mod.rs", False),
            ("src/repository/closure/test_support.rs", False),
            ("src/a/tests/x.rs", False),
            ("tests/e2e.rs", False),
            ("tests/support/cli.rs", False),
            ("build.rs", False),
        ]
        for path, expected in table:
            with self.subTest(path=path):
                self.assertEqual(product.is_product_path(path), expected)


class TestFunctionTests(unittest.TestCase):
    """The rule over a table of each name form (design U-6)."""

    @staticmethod
    def legacy(*identifiers):
        escaped = [
            identifier.replace("{", "$u7b$").replace("}", "$u7d$").replace("<", "$LT$")
            .replace(">", "$GT$").replace(" ", "$u20$").replace("::", "..")
            for identifier in identifiers
        ]
        escaped = ["_" + one if one.startswith("$") else one for one in escaped]
        return (
            "_ZN"
            + "".join(f"{len(identifier)}{identifier}" for identifier in escaped)
            + "17h0123456789abcdefE"
        )

    def check(self, table):
        for name, expected in table:
            with self.subTest(name=name):
                self.assertEqual(product.is_test_function(name), expected)

    def test_demangled_names(self):
        self.check(
            [
                ("manyhands::repository::tests::a_case", True),
                ("manyhands::repository::foo::run_tests::case", True),
                ("manyhands::a::test_support::helper", True),
                ("manyhands::repository::foo", False),
                # The function's own name does not count.
                ("manyhands::repository::run_tests", False),
                ("manyhands::repository::tests", False),
                ("manyhands::a::tests::foo::{{closure}}", True),
                ("manyhands::a::foo::{{closure}}", False),
                ("manyhands::a::run_tests::{{closure}}", False),
                # An associated function: the type is not a module.
                ("<manyhands::a::tests::Fixture as core::default::Default>::default", True),
                ("<manyhands::a::Foo as core::fmt::Debug>::fmt", False),
                ("<alloc::vec::Vec<manyhands::tests::X> as core::ops::Drop>::drop", False),
                ("<manyhands::a::tests::Fixture>::new", True),
                # Generic arguments are not the path.
                ("manyhands::a::generic::<manyhands::tests::T>", False),
                ("manyhands::a::tests::generic::<u32>", True),
                ("core::ptr::drop_in_place::<manyhands::tests::X>", False),
                # A static function's name carries its file.
                ("src/repository/foo.rs:manyhands::a::tests::f", True),
                ("src/repository/foo.rs:manyhands::a::f", False),
            ]
        )

    def test_legacy_mangled_names(self):
        legacy = self.legacy
        self.check(
            [
                (legacy("manyhands", "repository", "tests", "foo"), True),
                (legacy("manyhands", "repository", "foo"), False),
                (legacy("manyhands", "a", "run_tests"), False),
                (legacy("manyhands", "a", "run_tests", "{{closure}}"), False),
                (legacy("manyhands", "a", "tests", "foo", "{{closure}}"), True),
                (legacy("manyhands", "a", "test_support", "foo"), True),
                (legacy("manyhands", "a", "foo_tests", "case"), True),
                # An impl's self type, as `<impl Trait for Type>` in the
                # impl's own module path.
                (
                    legacy("manyhands", "a", "tests", "<impl core::fmt::Debug for manyhands::a::tests::F>", "fmt"),
                    True,
                ),
                (
                    legacy("manyhands", "a", "<impl core::fmt::Debug for manyhands::a::Foo>", "fmt"),
                    False,
                ),
                (
                    legacy("<manyhands::a::tests::Fixture as core::default::Default>", "default"),
                    True,
                ),
                (
                    legacy("<manyhands::a::Foo as core::default::Default>", "default"),
                    False,
                ),
                # With the file prefix of a static function.
                ("src/a.rs:" + legacy("manyhands", "a", "tests", "f"), True),
                # Without the hash.
                ("_ZN9manyhands5tests3fooE", True),
            ]
        )

    def test_v0_mangled_names(self):
        self.check(
            [
                ("_RNvNtNtC9manyhands10repository5tests3foo", True),
                ("_RNvNtNtCs8aB_9manyhands10repository5tests3foo", True),
                ("_RNvNtCs8aB_9manyhands10repository3foo", False),
                ("_RNvNtC9manyhands10repository9run_tests", False),
                # A closure: the parent function is the path's last name.
                ("_RNCNvNtNtC9manyhands1a5tests3foo0", True),
                ("_RNCNvNtC9manyhands1a9run_tests0", False),
                # An instantiation: the generic arguments are not the path.
                ("_RINvNtC9manyhands10repository3fooNtNtC9manyhands5tests1TE", False),
                ("_RINvNtNtC9manyhands10repository5tests3foomE", True),
                # An inherent method: the impl's module path is the path.
                ("_RNvMs_NtNtC9manyhands1a5testsNtC9manyhands1a3Foo3bar", True),
                ("_RNvMs_NtC9manyhands1aNtC9manyhands1a3Foo3bar", False),
                # A trailing instantiating-crate backreference.
                ("_RNvNtNtCs8aB_9manyhands10repository5tests3fooB3_", True),
                # As rustc 1.98.1 writes them (Devenv's toolchain, U-6): a
                # module's disambiguator `s_` comes before the next name.
                ("_RNvNtCsl5MbHe3qObT_9manyhands5testss_6a_case", True),
                ("_RNvCsl5MbHe3qObT_9manyhands7product", False),
                (
                    "_RINvCsl5MbHe3qObT_9manyhands7genericNtNtB2_5tests7FixtureEB2_",
                    False,
                ),
                (
                    "_RNvXNtCsl5MbHe3qObT_9manyhands5testsNtB2_7FixtureNtNtCs6Xa2QwhY5JM_4core7default7Default7default",
                    True,
                ),
                (
                    "_RNvXCsl5MbHe3qObT_9manyhandsNtB2_3FooNtNtCs6Xa2QwhY5JM_4core7default7Default7default",
                    False,
                ),
            ]
        )

    def test_unrecognized_names_are_not_test_functions(self):
        self.check([("", False), ("main", False), ("_ZN", False), ("_R", False)])


def tree(root, files):
    """Writes `files` (relative path to text) under `root`."""
    for path, text in files.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")


class AnalysisTests(TempDirTestCase):
    def test_a_cfg_test_module_declaration_brings_its_file_in(self):
        tree(
            self.dir,
            {
                "src/lib.rs": """
mod real;
#[cfg(test)]
mod git_fixtures;
#[cfg(all(test, unix))]
pub(crate) mod second;
#[cfg(test)]
#[path = "other/helper.rs"]
mod helper;
#[cfg(not(test))]
mod not_test;
#[cfg(any(test, feature = "x"))]
mod either;
// #[cfg(test)] mod in_a_comment;
mod in_a_comment;
""",
                "src/real.rs": "pub fn real() {}\n",
                "src/git_fixtures.rs": "mod inner;\npub fn fixture() {}\n",
                "src/git_fixtures/inner.rs": "pub fn inner() {}\n",
                "src/second.rs": "",
                "src/other/helper.rs": "",
                "src/not_test.rs": "",
                "src/either.rs": "",
                "src/in_a_comment.rs": "",
                "src/repository/tests.rs": "",
                "src/repository/mod.rs": "",
            },
        )
        analysis = product.analyse(self.dir)
        self.assertEqual(
            analysis.product_files,
            [
                "src/either.rs",
                "src/in_a_comment.rs",
                "src/lib.rs",
                "src/not_test.rs",
                "src/real.rs",
                "src/repository/mod.rs",
            ],
        )

    def test_a_cfg_test_item_is_a_test_span(self):
        tree(
            self.dir,
            {
                "src/lib.rs": """pub fn a() {}
#[cfg(test)]
fn helper() {
    let x = "}";
}
pub fn b() {}
#[cfg(test)]
mod arbitrary {
    fn c() {}
}
pub fn d() {}
""",
            },
        )
        analysis = product.analyse(self.dir)
        self.assertEqual(analysis.test_spans["src/lib.rs"], [(2, 5), (7, 10)])


class DoubleDeclarationTests(TempDirTestCase):
    def test_a_file_also_declared_outside_test_code_is_product_code(self):
        # C-6: windows_path.rs is declared under cfg(test) by native.rs and
        # plainly by the Windows-only windows.rs.
        tree(
            self.dir,
            {
                "src/lib.rs": "mod native;\n",
                "src/native.rs": "#[cfg(test)]\nmod windows_path;\n#[cfg(windows)]\nmod windows;\n",
                "src/native/windows.rs": '#[path = "windows_path.rs"]\nmod windows_path;\n',
                "src/native/windows_path.rs": "mod below;\n",
                "src/native/windows_path/below.rs": "",
                "src/native/only_test.rs": "",
            },
        )
        # The declarations that only a test brings in stay test-only.
        (self.dir / "src/native.rs").write_text(
            "#[cfg(test)]\nmod windows_path;\n#[cfg(test)]\nmod only_test;\n#[cfg(windows)]\nmod windows;\n"
        )
        analysis = product.analyse(self.dir)
        self.assertIn("src/native/windows_path.rs", analysis.product_files)
        self.assertIn("src/native/windows_path/below.rs", analysis.product_files)
        self.assertNotIn("src/native/only_test.rs", analysis.product_files)
        self.assertIn("src/native/windows_path.rs", analysis.platform_files)


class PlatformFileTests(TempDirTestCase):
    def platform(self, files):
        tree(self.dir, files)
        return product.analyse(self.dir).platform_files

    def test_a_gate_in_product_code_makes_a_platform_file(self):
        found = self.platform(
            {
                "src/lib.rs": "mod a; mod b; mod c; mod d; mod e; mod f; mod g; mod h;\n",
                "src/a.rs": '#[cfg(windows)]\nfn f() {}\n',
                "src/b.rs": "#[cfg(unix)]\nfn f() {}\n",
                "src/c.rs": '#[cfg(target_os = "macos")]\nfn f() {}\n',
                "src/d.rs": '#[cfg(target_family = "unix")]\nfn f() {}\n',
                "src/e.rs": "fn f() { if cfg!(windows) {} }\n",
                "src/f.rs": '#[cfg(any(not(windows), all(unix, target_os = "linux")))]\nfn f() {}\n',
                "src/g.rs": "#![cfg(unix)]\nfn f() {}\n",
                "src/h.rs": "#[cfg_attr(windows, allow(dead_code))]\nfn f() {}\n",
            }
        )
        self.assertEqual(
            found, {f"src/{name}.rs" for name in "abcdefgh"}
        )

    def test_files_without_a_platform_gate_are_not_platform_files(self):
        found = self.platform(
            {
                "src/lib.rs": "mod a; mod b; mod c;\n",
                "src/a.rs": '#[cfg(feature = "windows")]\nfn f() {}\n',
                "src/b.rs": '#[cfg(test)]\nfn f() {}\n// #[cfg(unix)] in a comment\nconst S: &str = "cfg!(unix)";\n',
                "src/c.rs": '#[cfg(target_os_like = "x")] fn f() {}\n',
            }
        )
        self.assertEqual(found, set())

    def test_a_gate_only_in_test_code_does_not_count(self):
        found = self.platform(
            {
                "src/lib.rs": "mod only_tests; mod arbitrary; mod combined; mod product_and_testing;\n",
                "src/only_tests.rs": "pub fn f() {}\n#[cfg(test)]\nmod tests {\n    #[cfg(windows)]\n    fn g() {}\n    #[cfg(unix)]\n    fn h() {}\n}\n",
                "src/arbitrary.rs": "#[cfg(test)]\nmod anything {\n    #[cfg(unix)]\n    fn g() {}\n}\n",
                "src/combined.rs": "#[cfg(all(test, unix))]\nfn g() {}\n",
                "src/product_and_testing.rs": "#[cfg(unix)]\nfn p() {}\n#[cfg(test)]\nmod tests { #[cfg(windows)] fn g() {} }\n",
            }
        )
        self.assertEqual(found, {"src/product_and_testing.rs"})

    def test_a_platform_mod_declaration_brings_its_file_in(self):
        found = self.platform(
            {
                "src/lib.rs": "mod terminal;\n",
                "src/terminal.rs": "#[cfg(unix)]\nmod unix;\npub fn t() {}\n",
                "src/terminal/unix.rs": "mod below;\npub fn u() {}\n",
                "src/terminal/unix/below.rs": "",
            }
        )
        self.assertEqual(
            found,
            {"src/terminal.rs", "src/terminal/unix.rs", "src/terminal/unix/below.rs"},
        )

    def test_a_platform_declaration_with_visibility_and_path(self):
        found = self.platform(
            {
                "src/lib.rs": '#[cfg(windows)]\n#[path = "elsewhere/win.rs"]\npub(crate) mod win;\n',
                "src/elsewhere/win.rs": "",
            }
        )
        self.assertEqual(found, {"src/lib.rs", "src/elsewhere/win.rs"})

    def test_test_only_files_are_never_platform_files(self):
        found = self.platform(
            {
                "src/lib.rs": "#[cfg(test)]\nmod fixtures;\n",
                "src/fixtures.rs": "#[cfg(unix)]\nfn f() {}\n",
                "src/foo_tests.rs": "#[cfg(unix)]\nfn f() {}\n",
            }
        )
        self.assertEqual(found, set())


class ProductCodeOfTheRepositoryTests(unittest.TestCase):
    """The rules over this repository's src/ (a read, not a build)."""

    def test_known_files_are_classified_as_the_design_says(self):
        analysis = product.analyse(REPOSITORY)
        product_files = set(analysis.product_files)
        for excluded in [
            "src/repository/git_fixtures.rs",
            "src/factory/sandbox_support.rs",
            "src/repository/transport/local_remote.rs",
            "src/repository/setup/test_world.rs",
            "src/repository/closure/test_support.rs",
        ]:
            with self.subTest(excluded=excluded):
                self.assertNotIn(excluded, product_files)
        for included in [
            "src/lib.rs",
            "src/repository/discovery.rs",
            "src/bin/manyhands-cli/terminal/unix.rs",
        ]:
            with self.subTest(included=included):
                self.assertIn(included, product_files)
        # F-17: platform gates only in test code, so not by their own gates.
        self.assertNotIn("src/repository/discovery.rs", analysis.platform_files)
        self.assertNotIn("src/repository/bridges/folder.rs", analysis.platform_files)
        # ... and a file that its parent declares under `cfg(unix)`.
        self.assertIn("src/bin/manyhands-cli/terminal/unix.rs", analysis.platform_files)


def junit(cases, wall=100.0):
    """JUnit text for cases of (binary, name, seconds[, child, attributes])."""
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        f'<testsuites name="nextest-run" tests="{len(cases)}" time="{wall}">',
    ]
    for case in cases:
        binary, name, seconds = case[:3]
        child = case[3] if len(case) > 3 else None
        head = f'<testcase name="{name}" classname="{binary}" time="{seconds}"'
        lines.append(head + (f">{child}</testcase>" if child else "/>"))
    lines.append("</testsuites>")
    return "\n".join(lines) + "\n"


class RangeTests(unittest.TestCase):
    def test_ranges_round_trip(self):
        lines = {1, 2, 3, 7, 9, 10, 40}
        ranges = measure.to_ranges(lines)
        self.assertEqual(ranges, [[1, 3], [7, 7], [9, 10], [40, 40]])
        self.assertEqual(measure.from_ranges(ranges), lines)
        self.assertEqual(measure.to_ranges(set()), [])


class LcovTests(unittest.TestCase):
    def test_parse_lcov(self):
        text = (
            "SF:/repo/src/a.rs\nDA:1,0\nDA:2,5\nDA:3,1,abc\nend_of_record\n"
            "SF:/repo/src/b.rs\nFN:1,f\nDA:7,2\nend_of_record\n"
        )
        self.assertEqual(
            measure.parse_lcov(text),
            {"/repo/src/a.rs": {1: 0, 2: 5, 3: 1}, "/repo/src/b.rs": {7: 2}},
        )

    def test_a_line_seen_twice_keeps_the_larger_count(self):
        text = "SF:/x.rs\nDA:1,0\nDA:1,3\nend_of_record\n"
        self.assertEqual(measure.parse_lcov(text), {"/x.rs": {1: 3}})


def function(name, filenames, regions, count=1):
    return {"name": name, "count": count, "filenames": filenames, "regions": regions}


class ExportTests(unittest.TestCase):
    ROOT = "/repo"

    def export(self, functions):
        return {"data": [{"functions": functions, "files": []}], "type": "llvm.coverage.json.export"}

    def test_regions_functions_and_test_code(self):
        legacy = TestFunctionTests.legacy
        export = self.export(
            [
                function(
                    legacy("manyhands", "a", "run"),
                    ["/repo/src/a.rs"],
                    [
                        [10, 1, 14, 2, 3, 0, 0, 0],
                        [11, 5, 11, 9, 0, 0, 0, 0],
                        # An expansion region and a gap region are not code.
                        [12, 1, 12, 4, 3, 0, 0, 1],
                        [13, 1, 13, 4, 3, 0, 0, 3],
                    ],
                ),
                # A test function: its lines are test code, its regions drop.
                function(
                    legacy("manyhands", "a", "tests", "case"),
                    ["/repo/src/a.rs"],
                    [[30, 1, 35, 2, 1, 0, 0, 0]],
                ),
                # A function of a test file: not product code at all.
                function(
                    legacy("manyhands", "a_tests", "other"),
                    ["/repo/src/a_tests.rs"],
                    [[1, 1, 2, 2, 1, 0, 0, 0]],
                ),
                # A region of another file (a macro's), counted in its file.
                function(
                    legacy("manyhands", "b", "uses_macro"),
                    ["/repo/src/b.rs", "/repo/src/c.rs"],
                    [[5, 1, 6, 2, 0, 0, 0, 0], [2, 1, 2, 9, 4, 1, 0, 0]],
                    count=0,
                ),
                # A file outside src/.
                function("build::main", ["/repo/build.rs"], [[1, 1, 2, 2, 1, 0, 0, 0]]),
            ]
        )
        raw = measure.parse_export(export, self.ROOT)
        self.assertEqual(
            raw["regions"],
            {
                "src/a.rs": [[10, 1, 14, 2, 1], [11, 5, 11, 9, 0]],
                "src/b.rs": [[5, 1, 6, 2, 0]],
                "src/c.rs": [[2, 1, 2, 9, 1]],
            },
        )
        self.assertEqual(raw["test_lines"], {"src/a.rs": [[30, 35]]})
        functions = {tuple(entry[:3]): entry[3] for entry in raw["functions"]}
        self.assertEqual(functions, {("src/a.rs", 10, 1): 1, ("src/b.rs", 5, 1): 0})

    def test_instantiations_of_a_generic_function_are_one_function(self):
        # F-5: keyed by file and first region, as llvm-cov groups them; the
        # names differ by their generic arguments and backreferences.
        regions = [[4, 1, 4, 34, 1, 0, 0, 0]]
        raw = measure.parse_export(
            self.export(
                [
                    function("_RINvCs1_9manyhands7genericNtB2_3FooEB2_", ["/repo/src/a.rs"], regions),
                    function("_RINvCs2_9manyhands7genericNtB4_3BarEB4_", ["/repo/src/a.rs"], regions, count=0),
                ]
            ),
            self.ROOT,
        )
        self.assertEqual(len(raw["functions"]), 2)
        self.assertEqual({tuple(entry[:3]) for entry in raw["functions"]}, {("src/a.rs", 4, 1)})
        totals = measure.assemble(
            {"one": {**raw, "lines": {}}, "two": {**raw, "lines": {}, "functions": [raw["functions"][1]]}}, {}
        )
        self.assertEqual(totals["suite"]["functions"], {"covered": 1, "instrumented": 1})

    def test_paths_are_relative_to_the_root(self):
        self.assertEqual(measure.relative_path("/repo/src/a.rs", "/repo"), "src/a.rs")
        self.assertEqual(measure.relative_path("/elsewhere/src/a.rs", "/repo"), None)
        self.assertEqual(measure.relative_path("/repo-two/src/a.rs", "/repo"), None)

    def test_paths_are_normalized_before_they_are_read(self):
        # T-1: the SSH targets include src/ as `#[path = "../src/lib.rs"]`,
        # so their coverage names `<root>/tests/../src/...`.
        self.assertEqual(
            measure.relative_path("/repo/tests/../src/a.rs", "/repo"), "src/a.rs"
        )
        self.assertEqual(measure.relative_path("/repo/./src/b/../a.rs", "/repo"), "src/a.rs")
        self.assertEqual(measure.relative_path("/repo/../elsewhere/src/a.rs", "/repo"), None)
        self.assertEqual(measure.relative_path("/repo/src/a.rs", "/repo/"), "src/a.rs")
        # U-2: `/`-separated whatever the host (a backslash is a file name's).
        self.assertEqual(measure.relative_path("/repo/src/a\\b.rs", "/repo"), "src/a\\b.rs")
        self.assertTrue("posixpath" in open(COVERAGE / "measure.py", encoding="utf-8").read())
        self.assertNotIn("os.path.normpath", open(COVERAGE / "measure.py", encoding="utf-8").read())

    def test_the_ignore_regexes_leave_tests_dotdot_src_alone(self):
        import re

        regexes = [re.compile(regex) for regex in measure.ignore_regexes("/repo")]

        def ignored(path):
            return any(regex.search(path) for regex in regexes)

        for path in [
            "/repo/tests/e2e.rs",
            "/repo/tests/support/cli.rs",
            "/repo/tests/.hidden/x.rs",
            "/repo/src/repository/tests.rs",
            "/repo/src/a_tests/b.rs",
            "/repo/src/test_support/mod.rs",
        ]:
            with self.subTest(path=path):
                self.assertTrue(ignored(path))
        for path in [
            "/repo/tests/../src/repository/discovery.rs",
            "/repo/tests/../src/lib.rs",
            "/repo/src/lib.rs",
        ]:
            with self.subTest(path=path):
                self.assertFalse(ignored(path))

    def test_lcov_and_export_read_tests_dotdot_src_paths_as_product(self):
        lcov = "SF:/repo/tests/../src/a.rs\nDA:1,2\nDA:2,0\nend_of_record\n"
        lines = measure.lcov_lines(measure.parse_lcov(lcov), "/repo", product.is_product_path)
        self.assertEqual(
            lines, {"src/a.rs": {"instrumented": [[1, 2]], "covered": [[1, 1]]}}
        )
        raw = measure.parse_export(
            self.export(
                [
                    function(
                        "_RNvCs1_9manyhands3run",
                        ["/repo/tests/../src/a.rs"],
                        [[10, 1, 12, 2, 3, 0, 0, 0]],
                    ),
                    function(
                        TestFunctionTests.legacy("manyhands", "a", "tests", "case"),
                        ["/repo/tests/../src/a.rs"],
                        [[30, 1, 31, 2, 1, 0, 0, 0]],
                    ),
                    # The target's own file stays out.
                    function("own", ["/repo/tests/mutation_remote.rs"], [[1, 1, 2, 2, 1, 0, 0, 0]]),
                ]
            ),
            "/repo",
        )
        self.assertEqual(raw["regions"], {"src/a.rs": [[10, 1, 12, 2, 1]]})
        self.assertEqual(raw["test_lines"], {"src/a.rs": [[30, 31]]})
        self.assertEqual([entry[:3] for entry in raw["functions"]], [["src/a.rs", 10, 1]])

    def test_two_spellings_of_one_file_are_unioned(self):
        # U-1: the CLI's mapping names `<root>/src/a.rs`, the SSH target's
        # `<root>/tests/../src/a.rs`; one export holds both records.
        lcov = (
            "SF:/repo/src/a.rs\nDA:1,5\nDA:2,0\nend_of_record\n"
            "SF:/repo/tests/../src/a.rs\nDA:1,0\nDA:2,3\nDA:3,0\nend_of_record\n"
        )
        parsed = measure.parse_lcov(lcov)
        lines = measure.lcov_lines(parsed, "/repo", product.is_product_path)
        self.assertEqual(
            lines, {"src/a.rs": {"instrumented": [[1, 3]], "covered": [[1, 2]]}}
        )
        # And in the other order.
        reversed_lcov = (
            "SF:/repo/tests/../src/a.rs\nDA:1,0\nDA:2,3\nDA:3,0\nend_of_record\n"
            "SF:/repo/src/a.rs\nDA:1,5\nDA:2,0\nend_of_record\n"
        )
        self.assertEqual(
            measure.lcov_lines(measure.parse_lcov(reversed_lcov), "/repo", product.is_product_path),
            lines,
        )
        self.assertEqual(
            measure.covered_line_ranges(parsed, "/repo", product.is_product_path),
            {"src/a.rs": [[1, 2]]},
        )

    def test_the_ignore_regexes_escape_the_root(self):
        regexes = measure.ignore_regexes("/home/a.b/repo")
        self.assertTrue(all("/home/a\\.b/repo" in regex for regex in regexes))


class AssembleTests(unittest.TestCase):
    def raw(self, instrumented, covered, regions, functions=(), test_lines=None):
        return {
            "lines": {
                file: {
                    "instrumented": measure.to_ranges(instrumented[file]),
                    "covered": measure.to_ranges(covered.get(file, set())),
                }
                for file in instrumented
            },
            "regions": regions,
            "functions": [list(entry) for entry in functions],
            "test_lines": test_lines or {},
        }

    def test_counts_per_binary_and_for_the_suite(self):
        one = self.raw(
            {"src/a.rs": {1, 2, 3, 4}, "src/b.rs": {1, 2}},
            {"src/a.rs": {1, 2}},
            {"src/a.rs": [[1, 1, 2, 2, 1], [3, 1, 4, 2, 0]]},
            [("src/a.rs", 1, 1, 1), ("src/a.rs", 3, 1, 0)],
        )
        two = self.raw(
            {"src/a.rs": {1, 2, 3, 4}, "src/b.rs": {1, 2, 9}},
            {"src/a.rs": {3}, "src/b.rs": {9}},
            # The same region as in `one`, covered here: counts once.
            {"src/a.rs": [[3, 1, 4, 2, 1]], "src/b.rs": [[9, 1, 9, 5, 1]]},
            [("src/a.rs", 3, 1, 1), ("src/b.rs", 9, 1, 1)],
        )
        totals = measure.assemble({"one": one, "two": two}, {})
        self.assertEqual(
            totals["binaries"]["one"],
            {
                "lines": {"covered": 2, "instrumented": 6},
                "regions": {"covered": 1, "instrumented": 2},
                "functions": {"covered": 1, "instrumented": 2},
            },
        )
        self.assertEqual(
            totals["suite"],
            {
                "lines": {"covered": 4, "instrumented": 7},
                "regions": {"covered": 3, "instrumented": 3},
                "functions": {"covered": 3, "instrumented": 3},
            },
        )

    def test_test_code_lines_and_spans_are_not_product(self):
        one = self.raw(
            {"src/a.rs": {1, 2, 3, 20, 21, 30}},
            {"src/a.rs": {1, 20, 30}},
            {"src/a.rs": [[1, 1, 2, 2, 1], [20, 1, 21, 2, 1], [30, 1, 30, 4, 1]]},
            [("src/a.rs", 1, 1, 1), ("src/a.rs", 20, 1, 1)],
            test_lines={"src/a.rs": [[20, 21]]},
        )
        totals = measure.assemble({"one": one}, {"src/a.rs": [(30, 31)]})
        self.assertEqual(
            totals["suite"],
            {
                "lines": {"covered": 1, "instrumented": 3},
                "regions": {"covered": 1, "instrumented": 1},
                "functions": {"covered": 1, "instrumented": 1},
            },
        )

    def test_product_lines_of_a_group(self):
        covered = {"src/a.rs": {1, 2, 20, 30}, "src/gone.rs": {1}}
        lines = measure.product_lines(
            covered,
            test_lines={"src/a.rs": {20}},
            product_files={"src/a.rs"},
        )
        self.assertEqual(lines, {"src/a.rs": [[1, 2], [30, 30]]})


class JunitTests(TempDirTestCase):
    def test_outcomes(self):
        path = self.write(
            "junit.xml",
            junit(
                [
                    ("manyhands", "a::ok", 1.5),
                    ("manyhands", "a::bad", 2.0, '<failure message="boom" type="test failure"/>'),
                    ("manyhands", "a::err", 2.0, '<error message="x" type="test error"/>'),
                    ("manyhands", "a::slow", 600, '<failure message="Test failed due to timeout" type="test failure (timeout)"/>'),
                    ("manyhands", "a::slow_two", 600, '<failure type="test failure">test timed out after 600s</failure>'),
                    ("manyhands", "a::ign", 0, "<skipped/>"),
                    ("manyhands", "a::flaky", 3, '<flakyFailure message="x" type="y"/>'),
                ]
            ),
        )
        cases = {(case["binary"], case["name"]): case for case in measure.read_junit(path)}
        statuses = {name: case["status"] for (_, name), case in cases.items()}
        self.assertEqual(
            statuses,
            {
                "a::ok": "passed",
                "a::bad": "failed",
                "a::err": "failed",
                "a::slow": "stopped",
                "a::slow_two": "stopped",
                "a::flaky": "passed",
            },
        )
        self.assertEqual(cases[("manyhands", "a::ok")]["seconds"], 1.5)

    def test_a_file_that_is_not_junit_is_an_input_error(self):
        path = self.write("junit.xml", "<html/>")
        with self.assertRaises(measure.InputError):
            measure.read_junit(path)
        with self.assertRaises(measure.InputError):
            measure.read_junit(self.dir / "missing.xml")


class CostTests(TempDirTestCase):
    def test_cost_is_windows_plus_macos_seconds(self):
        reference = self.dir / "reference"
        for artifact, cases in {
            "junit-x86_64-unknown-linux-gnu": [("m", "a::x", 100.0)],
            "junit-x86_64-pc-windows-msvc-1of2": [("m", "a::x", 30.0), ("m", "a::y", 5.0)],
            "junit-x86_64-pc-windows-msvc-2of2": [("m", "a::z", 7.0)],
            "junit-aarch64-apple-darwin-1of1": [("m", "a::x", 10.0), ("m", "a::z", 1.0)],
        }.items():
            (reference / artifact).mkdir(parents=True)
            (reference / artifact / "junit.xml").write_text(junit(cases), encoding="utf-8")
        costs = measure.read_costs(reference)
        self.assertEqual(costs, {("m", "a::x"): 40.0, ("m", "a::y"): 5.0, ("m", "a::z"): 8.0})

    def test_no_reference_files_is_an_input_error(self):
        (self.dir / "reference").mkdir()
        with self.assertRaises(measure.InputError):
            measure.read_costs(self.dir / "reference")


class LinuxReferenceTests(TempDirTestCase):
    def reference_of(self, artifacts):
        reference = self.dir / "reference"
        for artifact, cases in artifacts.items():
            (reference / artifact).mkdir(parents=True)
            (reference / artifact / "junit.xml").write_text(junit(cases), encoding="utf-8")
        return reference

    def test_linux_x86_64_partitions_are_read_together_and_aarch64_is_skipped(self):
        reference = self.reference_of(
            {
                "junit-aarch64-unknown-linux-gnu": [("m", "a::arm", 1.0)],
                "junit-x86_64-unknown-linux-gnu-1of2": [("m", "a::one", 2.0)],
                "junit-x86_64-unknown-linux-gnu-2of2": [("m", "a::two", 3.0)],
                "junit-x86_64-pc-windows-msvc-1of1": [("m", "a::one", 4.0)],
                "junit-aarch64-apple-darwin-1of1": [("m", "a::two", 5.0)],
            }
        )
        names = sorted(case["name"] for case in measure.read_reference_linux(reference))
        self.assertEqual(names, ["a::one", "a::two"])
        _, linux, _ = measure.read_reference(reference)
        self.assertEqual(linux, {("m", "a::one"), ("m", "a::two")})

    def test_an_unsplit_linux_x86_64_artifact_is_read(self):
        reference = self.reference_of(
            {
                "junit-aarch64-unknown-linux-gnu": [("m", "a::arm", 1.0)],
                "junit-x86_64-unknown-linux-gnu": [("m", "a::x", 2.0)],
            }
        )
        names = [case["name"] for case in measure.read_reference_linux(reference)]
        self.assertEqual(names, ["a::x"])

    def test_aarch64_alone_is_an_input_error(self):
        reference = self.reference_of(
            {"junit-aarch64-unknown-linux-gnu": [("m", "a::arm", 1.0)]}
        )
        with self.assertRaises(measure.InputError):
            measure.read_reference_linux(reference)


class BuildGroupsTests(unittest.TestCase):
    def test_candidates_small_groups_and_solo_tests(self):
        tests = [
            ("manyhands", "m::big::one"),
            ("manyhands", "m::big::two"),
            ("manyhands", "m::edge::one"),
            ("manyhands", "m::under::one"),
            ("manyhands", "m::tiny::one"),
            ("manyhands", "m::huge::one"),
            ("manyhands", "m::huge::two"),
            ("manyhands::cli", "index_lists_one"),
        ]
        costs = {
            ("manyhands", "m::big::one"): 20.0,
            ("manyhands", "m::big::two"): 15.0,
            ("manyhands", "m::edge::one"): 30.0,
            ("manyhands", "m::under::one"): 29.99,
            ("manyhands", "m::huge::one"): 400.0,
            ("manyhands", "m::huge::two"): 1.0,
        }
        solo = {("manyhands", "m::huge::one")}
        groups = {entry["key"]: entry for entry in measure.build_groups(tests, solo, costs)}
        self.assertEqual(
            sorted(groups),
            [
                "manyhands *small",
                "manyhands m::big",
                "manyhands m::edge",
                "manyhands solo m::huge::one",
                "manyhands::cli *small",
            ],
        )
        big = groups["manyhands m::big"]
        self.assertEqual(big["tests"], ["m::big::one", "m::big::two"])
        self.assertEqual(big["cost"], 35.0)
        self.assertTrue(big["candidate"])
        self.assertEqual(big["kind"], "module")
        self.assertTrue(groups["manyhands m::edge"]["candidate"])
        self.assertTrue(groups["manyhands solo m::huge::one"]["candidate"])
        self.assertEqual(groups["manyhands solo m::huge::one"]["kind"], "solo")
        small = groups["manyhands *small"]
        self.assertFalse(small["candidate"])
        self.assertEqual(small["kind"], "small")
        self.assertEqual(small["binary"], "manyhands")
        self.assertEqual(
            small["tests"], ["m::huge::two", "m::tiny::one", "m::under::one"]
        )
        self.assertEqual(
            small["members"],
            ["manyhands m::huge", "manyhands m::tiny", "manyhands m::under"],
        )
        self.assertAlmostEqual(small["cost"], 29.99 + 1.0)
        self.assertEqual(groups["manyhands::cli *small"]["tests"], ["index_lists_one"])

    def test_every_group_is_partitioned_before_the_small_ones_are_pooled(self):
        everything = measure.partition_groups(
            [("manyhands", "m::a::one"), ("manyhands", "m::b::one")],
            set(),
            {("manyhands", "m::a::one"): 50.0},
        )
        self.assertEqual(
            [(entry["key"], entry["candidate"]) for entry in everything],
            [("manyhands m::a", True), ("manyhands m::b", False)],
        )

    def test_a_binary_without_small_groups_has_no_small_group(self):
        groups = measure.build_groups(
            [("manyhands", "a::b::c")], set(), {("manyhands", "a::b::c"): 99.0}
        )
        self.assertEqual([entry["key"] for entry in groups], ["manyhands a::b"])


class GroupDirectoryTests(TempDirTestCase):
    def test_directories_with_and_without_profiles(self):
        groups = self.dir / "groups"
        for key, files in {
            "m a": ["x.profraw", "binary", "key"],
            "m b": ["binary", "key"],
        }.items():
            directory = groups / group.directory_name(key)
            directory.mkdir(parents=True)
            for name in files:
                text = key if name == "key" else "/bin/m"
                (directory / name).write_text(text + "\n", encoding="utf-8")
        (groups / "no-key").mkdir()
        found = measure.scan_group_directories(groups)
        self.assertEqual(sorted(found), ["m a", "m b"])
        self.assertEqual(len(found["m a"]["profiles"]), 1)
        self.assertEqual(found["m a"]["executable"], "/bin/m")
        self.assertEqual(found["m b"]["profiles"], [])
        self.assertEqual(
            found["m a"]["directory"], groups / group.directory_name("m a")
        )

    def test_a_missing_groups_directory_is_empty(self):
        self.assertEqual(measure.scan_group_directories(self.dir / "none"), {})


class SummaryTests(unittest.TestCase):
    def test_the_groups_that_left_no_profile(self):
        groups = [
            {"key": "m a", "binary": "m", "tests": ["t1"]},
            {"key": "m b", "binary": "m", "tests": ["t2", "t3"]},
            {"key": "m c", "binary": "m", "tests": ["t4"]},
        ]
        found = {
            "m a": {"profiles": ["x"]},
            "m b": {"profiles": []},
        }
        self.assertEqual(
            measure.groups_without_profile(groups, found),
            [
                {"key": "m b", "binary": "m", "tests": 2, "directory": True},
                {"key": "m c", "binary": "m", "tests": 1, "directory": False},
            ],
        )

    def test_the_markdown_summary_names_each_part(self):
        count = {"covered": 1, "instrumented": 2}
        tally = {"lines": count, "regions": count, "functions": count}
        text = measure.render_summary(
            {
                "generated": "now",
                "suite": tally,
                "binaries": {"manyhands": tally},
                "tests": {
                    "total": 3,
                    "source": "junit",
                    "failed": [{"binary": "manyhands", "name": "a::b", "message": ""}],
                    "stopped": [],
                },
                "groups": {
                    "total": 2,
                    "candidates": 1,
                    "small_binaries": 1,
                    "no_profile": [{"key": "m a", "binary": "m", "tests": 2, "directory": False}],
                    "unfiled_profiles": 3,
                    "zero_lines": [],
                    "zero_lines_review": [],
                    "keyless_directories": [{"directory": "groups/x", "profiles": 2}],
                },
                "zero_line_binaries": [],
                "test_code_only_binaries": [],
                "stray_profiles": 2,
                "unmeasured_binaries": {"manyhands::cli": "merge failed"},
                "errors": [],
                "warnings": [],
            }
        )
        for part in ["50.0%", "manyhands a::b", "Stopped tests (0)", "m a (2 tests, no directory)"]:
            self.assertIn(part, text)
        # F-3: the classes of loss that the design knows (F-4 and F-6, R-7),
        # F-4 (round 1): unfiled profiles, and a binary left out.
        for part in [
            "doctests and branch coverage",
            "`_exit` or `abort`",
            "cleared environment",
            "relative profile path",
            "R-7",
            "includes the CLI's lines",
            "3 profile files are in `unfiled/`",
            "manyhands::cli: merge failed",
            "2 stray `default_*.profraw`",
            "groups/x (2 profile files, no `key` file)",
        ]:
            self.assertIn(part, text)

    def test_percent(self):
        self.assertEqual(measure.percent({"covered": 1, "instrumented": 8}), "12.5%")
        self.assertEqual(measure.percent({"covered": 0, "instrumented": 0}), "n/a")


class RunPlanTests(TempDirTestCase):
    def test_host_triple(self):
        text = "rustc 1.98.1\nbinary: rustc\nhost: x86_64-unknown-linux-gnu\nrelease: 1.98.1\n"
        self.assertEqual(measure.parse_host_triple(text), "x86_64-unknown-linux-gnu")
        self.assertEqual(
            measure.runner_variable("x86_64-unknown-linux-gnu"),
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
        )
        with self.assertRaises(measure.InputError):
            measure.parse_host_triple("no host here")

    def test_the_command_and_environment_of_a_run(self):
        plan = measure.plan_run(
            out=Path("relative/out"),
            inputs=self.dir / "inputs",
            filterset="binary_id(=manyhands) & test(/^a::/)",
            host_triple="x86_64-unknown-linux-gnu",
            cwd=self.dir,
            environ={"PATH": "/bin"},
        )
        self.assertEqual(plan["out"], self.dir / "relative" / "out")
        self.assertEqual(
            plan["argv"],
            [
                "cargo", "llvm-cov", "nextest", "--profile", "regression",
                "--all-features", "--locked", "--no-fail-fast", "--no-report",
                "-E", "binary_id(=manyhands) & test(/^a::/)",
            ],
        )
        environment = plan["env"]
        self.assertEqual(environment["PATH"], "/bin")
        self.assertEqual(
            environment["CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER"],
            str(COVERAGE / "runner.sh"),
        )
        self.assertEqual(
            environment["MANYHANDS_COVERAGE_GROUPS"],
            str(self.dir / "relative" / "out" / "groups"),
        )
        self.assertEqual(
            environment["MANYHANDS_COVERAGE_SOLO"], str(self.dir / "inputs" / "solo.txt")
        )

    def test_without_a_filterset_there_is_no_dash_e(self):
        plan = measure.plan_run(
            out=self.dir / "out",
            inputs=self.dir / "inputs",
            filterset=None,
            host_triple="aarch64-apple-darwin",
            cwd=self.dir,
            environ={},
        )
        self.assertNotIn("-E", plan["argv"])
        self.assertIn("CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER", plan["env"])


class ArgumentTests(unittest.TestCase):
    def run_measure(self, *args):
        return subprocess.run(
            [sys.executable, "-B", str(COVERAGE / "measure.py"), *args],
            capture_output=True,
            text=True,
        )

    def test_help_of_each_command(self):
        for command, option in [("run", "--out"), ("report", "--jobs")]:
            with self.subTest(command=command):
                done = self.run_measure(command, "--help")
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertIn(option, done.stdout)
        done = self.run_measure("--help")
        self.assertEqual(done.returncode, 0)
        self.assertIn("run", done.stdout)
        self.assertIn("report", done.stdout)

    def test_usage_errors_exit_2(self):
        self.assertEqual(self.run_measure().returncode, 2)
        self.assertEqual(self.run_measure("report").returncode, 2)

    def test_the_tool_commands_name_the_llvm_tools(self):
        merge = measure.merge_argv("/llvm/profdata", "/list.txt", "/out.profdata")
        self.assertEqual(
            merge,
            ["/llvm/profdata", "merge", "-sparse",
             "-input-files=/list.txt", "-o", "/out.profdata"],
        )
        export = measure.export_argv(
            "/llvm/cov", "/p.profdata", ["/bin/one", "/bin/two"], "lcov", ["^/r/tests/"]
        )
        self.assertEqual(
            export,
            ["/llvm/cov", "export", "-instr-profile=/p.profdata", "-format=lcov",
             "-skip-functions", "-ignore-filename-regex=^/r/tests/",
             "/bin/one", "-object", "/bin/two"],
        )
        text = measure.export_argv("/llvm/cov", "/p.profdata", ["/bin/one"], "text", [])
        self.assertIn("-format=text", text)
        self.assertNotIn("-skip-functions", text)


class StubTools(TempDirTestCase):
    """build_report with stand-ins for llvm-profdata and llvm-cov (F-1): the
    profdata stand-in fails when a listed input is named `bad...`."""

    def setUp(self):
        super().setUp()
        self.repository = self.dir / "repo"
        tree(self.repository, {"src/lib.rs": "pub fn a() {}\n"})
        self.out = self.dir / "out"
        self.inputs = self.dir / "inputs"
        self.executable = self.write("bin/m", "")
        for artifact, cases in {
            "junit-x86_64-pc-windows-msvc-1of1": [
                ("m", "good::one", 40.0),
                ("m", "bad::one", 40.0),
                ("m", "ugly::one", 40.0),
            ]
        }.items():
            self.write(f"inputs/reference/{artifact}/junit.xml", junit(cases))
        self.write("inputs/solo.txt", "")
        self.write(
            "out/junit.xml",
            junit([("m", "good::one", 1), ("m", "bad::one", 1), ("m", "ugly::one", 1)]),
        )
        for name in ("good", "bad", "ugly"):
            key = f"m {name}"
            directory = self.out / "groups" / group.directory_name(key)
            directory.mkdir(parents=True)
            (directory / "key").write_text(key + "\n")
            (directory / "binary").write_text(f"{self.executable}\n")
            (directory / f"{name}.profraw").write_text("x")
        self.profdata = self.stub(
            "profdata",
            """
import sys
arguments = sys.argv[1:]
listing = [a for a in arguments if a.startswith("-input-files=")][0].split("=", 1)[1]
output = arguments[arguments.index("-o") + 1]
names = open(listing).read().split()
if any("bad" in name for name in names):
    sys.stderr.write("error: bad profile\\n")
    sys.exit(1)
open(output, "w").write("profdata")
""",
        )
        self.cov = self.stub(
            "cov",
            f"""
import sys
if "-format=text" in sys.argv:
    print('{{"data": [{{"functions": []}}]}}')
else:
    print("SF:{self.repository}/src/lib.rs\\nDA:1,1\\nend_of_record")
""",
        )

    def stub(self, name, body):
        path = self.write(f"stubs/{name}", f"#!{sys.executable}\n{body}")
        path.chmod(0o755)
        return str(path)

    def report(self, fresh=False):
        tools = measure.Tools(self.cov, self.profdata, self.out / "logs")
        with mock.patch.object(measure, "REPOSITORY", self.repository), mock.patch.dict(
            os.environ, {"CARGO_TARGET_DIR": str(self.dir / "target")}
        ):
            return measure.build_report(self.out, self.inputs, 2, fresh, tools)

    def entries(self, groups):
        return {entry["key"]: entry for entry in groups["groups"]}

    def test_a_failed_merge_is_recorded_on_the_group(self):
        summary, groups = self.report()
        entries = self.entries(groups)
        self.assertEqual(entries["m good"]["lines"], {"src/lib.rs": [[1, 1]]})
        self.assertNotIn("error", entries["m good"])
        for key in ("m bad",):
            self.assertIn("merge failed", entries[key]["error"])
            self.assertEqual(entries[key]["lines"], {})
        self.assertTrue(any(error["what"] == "merge m bad" for error in summary["errors"]))
        # The other groups, and the binary without the failed one, are counted.
        self.assertEqual(summary["suite"]["lines"], {"covered": 1, "instrumented": 1})
        # No partial or half-made profile is left to be reused.
        merged = sorted(path.name for path in (self.out / "merged").iterdir())
        self.assertFalse([name for name in merged if name.endswith(".partial")])
        self.assertFalse([name for name in merged if group.directory_name("m bad") in name and name.endswith(".profdata")])

    def test_fresh_does_not_keep_an_old_profile_of_a_failed_merge(self):
        stale = self.out / "merged" / f"{group.directory_name('m bad')}.profdata"
        stale.parent.mkdir(parents=True)
        stale.write_text("stale")
        summary, groups = self.report(fresh=True)
        self.assertFalse(stale.exists())
        self.assertIn("merge failed", self.entries(groups)["m bad"]["error"])
        self.assertEqual(self.entries(groups)["m bad"]["lines"], {})

    def test_a_failed_binary_merge_is_listed_as_unmeasured(self):
        # Every group of the binary merges, but the binary's merge fails.
        (self.out / "groups" / group.directory_name("m bad") / "bad.profraw").rename(
            self.out / "groups" / group.directory_name("m bad") / "fine.profraw"
        )
        self.profdata = self.stub(
            "profdata2",
            """
import sys
arguments = sys.argv[1:]
output = arguments[arguments.index("-o") + 1]
names = open([a for a in arguments if a.startswith("-input-files=")][0].split("=", 1)[1]).read().split()
if any(name.endswith(".profdata") for name in names):
    sys.exit(1)
open(output, "w").write("p")
""",
        )
        summary, _ = self.report()
        self.assertIn("m", summary["unmeasured_binaries"])
        self.assertEqual(summary["suite"]["lines"], {"covered": 0, "instrumented": 0})

    def test_a_mismatch_warning_is_an_error_on_the_group(self):
        # C-7: profiles of other binaries than the exported ones.
        self.profdata = self.stub(
            "profdata-mismatch",
            """
import sys
arguments = sys.argv[1:]
output = arguments[arguments.index("-o") + 1]
sys.stderr.write("warning: 3 functions have mismatched data\\n")
open(output, "w").write("p")
""",
        )
        summary, groups = self.report()
        for key in ("m good", "m bad", "m ugly"):
            self.assertIn("mismatch", self.entries(groups)[key]["error"])
            self.assertEqual(self.entries(groups)[key]["lines"], {})
        self.assertFalse(list((self.out / "merged").glob("*.profdata")))

    def test_a_group_directory_without_a_key_is_listed(self):
        # C-13.
        orphan = self.out / "groups" / "orphan-dir"
        orphan.mkdir()
        (orphan / "a.profraw").write_text("x")
        (orphan / "b.profraw").write_text("x")
        summary, _ = self.report()
        self.assertEqual(
            summary["groups"]["keyless_directories"],
            [{"directory": str(orphan), "profiles": 2}],
        )
        self.assertTrue(any("no `key` file" in warning for warning in summary["warnings"]))
        self.assertEqual(measure.keyless_directories(self.out / "groups")[0]["profiles"], 2)

    def test_stray_profiles_of_the_run_are_in_the_summary(self):
        self.write("out/run.json", json.dumps({"stray_profiles": 3}))
        summary, _ = self.report()
        self.assertEqual(summary["stray_profiles"], 3)

    def test_unfiled_profiles_are_a_warning(self):
        summary, _ = self.report()
        self.assertEqual(summary["groups"]["unfiled_profiles"], 0)
        (self.out / "unfiled").mkdir()
        (self.out / "unfiled" / "1.profraw").write_text("x")
        summary, _ = self.report()
        self.assertEqual(summary["groups"]["unfiled_profiles"], 1)
        self.assertTrue(any("unfiled" in warning for warning in summary["warnings"]))


def git(repository, *arguments):
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
         "-c", "commit.gpgsign=false", "-C", str(repository), *arguments],
        check=True, capture_output=True,
    )


def head(repository):
    return subprocess.run(
        ["git", "-C", str(repository), "rev-parse", "HEAD"], check=True, capture_output=True, text=True
    ).stdout.strip()


class ZeroCoverageTests(StubTools):
    """T-1: a group whose profiles exist but cover no product line is
    reported, so a filtering defect cannot pass silently."""

    def stub_cov(self, source):
        return self.stub(
            "cov-other",
            f"""
import sys
if "-format=text" in sys.argv:
    print('{{"data": [{{"functions": []}}]}}')
else:
    print("SF:{source}\\nDA:1,1\\nend_of_record")
""",
        )

    def only_good(self):
        for name in ("bad", "ugly"):
            (self.out / "groups" / group.directory_name(f"m {name}") / f"{name}.profraw").rename(
                self.out / "groups" / group.directory_name(f"m {name}") / "ok.profraw"
            )

    def test_tests_dotdot_src_paths_are_counted(self):
        self.only_good()
        self.cov = self.stub_cov(f"{self.repository}/tests/../src/lib.rs")
        summary, groups = self.report()
        self.assertEqual(self.entries(groups)["m good"]["lines"], {"src/lib.rs": [[1, 1]]})
        self.assertEqual(summary["suite"]["lines"], {"covered": 1, "instrumented": 1})
        self.assertEqual(summary["groups"]["zero_lines"], [])
        self.assertEqual(summary["zero_line_binaries"], [])

    def test_a_group_that_covers_nothing_of_code_that_is_instrumented_is_flagged(self):
        self.only_good()
        self.cov = self.stub(
            "cov-uncovered",
            f"""
import sys
if "-format=text" in sys.argv:
    print('{{"data": [{{"functions": []}}]}}')
else:
    print("SF:{self.repository}/src/lib.rs\\nDA:1,0\\nend_of_record")
""",
        )
        summary, groups = self.report()
        # (The stand-in profdata fails for any path that names `bad`, whose
        # group therefore has a merge error, not zero lines.)
        self.assertEqual(summary["groups"]["zero_lines"], ["m good", "m ugly"])
        self.assertEqual(summary["groups"]["zero_lines_review"], ["m good", "m ugly"])
        self.assertEqual(summary["zero_line_binaries"], ["m"])
        self.assertEqual(summary["test_code_only_binaries"], [])
        self.assertTrue(any("cover no product line" in warning for warning in summary["warnings"]))
        text = measure.render_summary(summary)
        self.assertIn("m good", text)
        self.assertIn("free to exclude", text)

    def test_a_binary_whose_code_is_all_test_code_is_expected_not_a_defect(self):
        # C-3: editor_feasibility's instrumented code is its own tests.
        self.only_good()
        self.cov = self.stub_cov(f"{self.repository}/tests/support/other.rs")
        summary, groups = self.report()
        self.assertEqual(summary["test_code_only_binaries"], ["m"])
        self.assertEqual(summary["zero_line_binaries"], [])
        self.assertEqual(summary["groups"]["zero_lines_review"], [])
        self.assertFalse(any("cover no product line" in warning for warning in summary["warnings"]))
        text = measure.render_summary(summary)
        self.assertIn("all test code", text)


class StrayProfileTests(TempDirTestCase):
    def test_default_profiles_in_the_repository_root_move_into_the_run(self):
        # C-2: children with a cleared environment write default_*.profraw
        # into their working directory.
        repository = self.dir / "repo"
        for name in ("default_123_0.profraw", "default_456_1.profraw", "other.profraw", "x.txt"):
            self.write(f"repo/{name}", "x")
        out = self.dir / "out"
        self.assertEqual(measure.collect_stray(repository, out), 2)
        self.assertEqual(
            sorted(path.name for path in (out / "stray").iterdir()),
            ["default_123_0.profraw", "default_456_1.profraw"],
        )
        self.assertEqual(sorted(path.name for path in repository.iterdir()), ["other.profraw", "x.txt"])
        self.assertEqual(measure.collect_stray(repository, out), 0)


class ExecutableRecordTests(TempDirTestCase):
    def test_snapshot_and_changes(self):
        # C-7.
        one = self.write("bin/one", "aaaa")
        two = self.write("bin/two", "bb")
        recorded = measure.snapshot_executables([str(one), str(two)])
        self.assertEqual(set(recorded), {str(one), str(two)})
        self.assertEqual(recorded[str(one)]["size"], 4)
        self.assertEqual(measure.changed_executables(recorded), [])
        one.write_text("aaaaa")
        os.utime(two, ns=(1, 1))
        two.write_text("bb")
        os.utime(two, ns=(5, 5))
        self.assertEqual(
            sorted(path for path, _ in measure.changed_executables(recorded)),
            [str(one), str(two)],
        )
        two.unlink()
        reasons = dict(measure.changed_executables({str(two): recorded[str(two)]}))
        self.assertIn("missing", reasons[str(two)])


class CheckRunTests(TempDirTestCase):
    """report refuses sources and inputs other than the run's (F-2)."""

    def setUp(self):
        super().setUp()
        self.repository = self.dir / "repo"
        tree(self.repository, {
            "src/a.rs": "fn a() {}\n", "docs/x.md": "x\n", "tests/t.rs": "fn t() {}\n",
            "Cargo.toml": "[package]\n", "Cargo.lock": "# lock\n",
            ".config/nextest.toml": "[profile.regression]\n",
        })
        git(self.repository, "init", "-q")
        git(self.repository, "add", "-A")
        git(self.repository, "commit", "-q", "-m", "one")
        self.out = self.dir / "out"
        self.inputs = self.dir / "inputs"
        self.write("inputs/solo.txt", "m a::b::c\n")
        self.write_run()

    def write_run(self, **changes):
        self.run_commit = head(self.repository)
        record = {
            "commit": head(self.repository),
            "inputs": str(self.inputs),
            "solo_sha256": measure.solo_checksum(self.inputs / "solo.txt"),
        }
        record.update(changes)
        self.write("out/run.json", json.dumps(record))

    def check(self, requested=None):
        return measure.check_run(self.out, requested, self.repository)

    def refused(self, requested=None):
        with self.assertRaises(measure.InputError) as caught:
            self.check(requested)
        return str(caught.exception)

    def test_the_same_sources_and_inputs_pass_and_give_the_run_inputs(self):
        self.assertEqual(self.check(), self.inputs)
        self.assertEqual(self.check(self.inputs), self.inputs)

    def test_changes_outside_src_do_not_matter(self):
        (self.repository / "docs" / "x.md").write_text("changed\n")
        git(self.repository, "commit", "-q", "-am", "docs")
        (self.repository / "docs" / "y.md").write_text("untracked\n")
        self.assertEqual(self.check(), self.inputs)

    def test_a_dirty_src_is_refused(self):
        (self.repository / "src" / "a.rs").write_text("fn a() { 1; }\n")
        self.assertIn("uncommitted", self.refused())

    def test_an_untracked_file_in_src_is_refused(self):
        (self.repository / "src" / "new.rs").write_text("")
        self.assertIn("uncommitted", self.refused())

    def test_a_commit_that_changes_src_is_refused(self):
        (self.repository / "src" / "a.rs").write_text("fn a() { 1; }\n")
        git(self.repository, "commit", "-q", "-am", "two")
        self.assertIn("differs from the run's commit", self.refused())

    def test_every_path_the_run_measured_is_covered(self):
        # The tests, the manifest, the lock file and the nextest profile are
        # measured too (fix wave, finding 11).
        for path in ("tests/t.rs", "Cargo.toml", "Cargo.lock", ".config/nextest.toml"):
            with self.subTest(path=path, state="uncommitted"):
                (self.repository / path).write_text("changed\n")
                self.assertIn("uncommitted", self.refused())
                self.assertIn(path, self.refused())
                git(self.repository, "commit", "-q", "-am", f"change {path}")
                self.assertIn("differs from the run's commit", self.refused())
                self.assertIn(path, self.refused())
                git(self.repository, "reset", "-q", "--hard", self.run_commit)
        (self.repository / "tests" / "new.rs").write_text("")
        self.assertIn("uncommitted", self.refused())

    def test_the_block_a_check_appends_to_the_nextest_profile_does_not_matter(self):
        # The committed default-filter block is the measurement's own output;
        # the run's commit has no block and HEAD has one.
        profile = self.repository / ".config" / "nextest.toml"
        profile.write_text(
            profile.read_text()
            + "\n# The smaller Windows and macOS set (Wave 08 Cycle 05, decisions 2 to 4):\n"
            "[[profile.regression.overrides]]\nplatform = 'cfg(windows)'\n"
        )
        git(self.repository, "commit", "-q", "-am", "block")
        self.assertEqual(self.check(), self.inputs)
        # A change before the block still counts.
        profile.write_text("[profile.other]\n" + profile.read_text())
        git(self.repository, "commit", "-q", "-am", "profile")
        self.assertIn(".config/nextest.toml", self.refused())

    def test_other_inputs_are_refused(self):
        self.assertIn("not", self.refused(self.dir / "elsewhere"))

    def test_a_changed_solo_list_is_refused(self):
        (self.inputs / "solo.txt").write_text("m other::name\n")
        self.assertIn("solo list", self.refused())

    def test_no_run_json_or_an_unknown_commit_is_refused(self):
        self.write_run(commit="0" * 40)
        self.assertIn("not in", self.refused())
        (self.out / "run.json").unlink()
        self.assertIn("run.json", self.refused())


class ReferenceRunTests(TempDirTestCase):
    """The reference run's id is recorded with the inputs (finding 7)."""

    def inputs_with(self, text):
        if text is not None:
            self.write("inputs/reference/RUN", text)
        return self.dir / "inputs"

    def test_run_json_names_it_or_the_inputs_file_does(self):
        inputs = self.inputs_with("4242\n")
        self.assertEqual(measure.reference_run_id({"reference_run": "77"}, inputs), "77")
        # A run.json that predates the field.
        self.assertEqual(measure.reference_run_id({}, inputs), "4242")
        self.assertEqual(measure.read_reference_run(inputs), "4242")

    def test_a_missing_or_blank_id_is_refused(self):
        for text in (None, "", "  \n", "not-a-number\n", "1\n2\n"):
            with self.subTest(text=text):
                with self.assertRaises(measure.InputError) as caught:
                    measure.reference_run_id({}, self.inputs_with(text))
                self.assertIn("reference/RUN", str(caught.exception))
                (self.dir / "inputs" / "reference" / "RUN").unlink(missing_ok=True)


class CheckRunExecutableTests(CheckRunTests):
    def record(self, executables):
        self.write_run(executables=executables)

    def test_unchanged_executables_pass(self):
        binary = self.write("bin/m", "x")
        self.record(measure.snapshot_executables([str(binary)]))
        warnings = []
        self.assertEqual(measure.check_run(self.out, None, self.repository, warnings), self.inputs)
        self.assertEqual(warnings, [])

    def test_a_rebuilt_executable_is_refused(self):
        binary = self.write("bin/m", "x")
        self.record(measure.snapshot_executables([str(binary)]))
        binary.write_text("xy")
        self.assertIn("changed since the run", self.refused())

    def test_a_run_without_the_record_warns(self):
        warnings = []
        self.assertEqual(measure.check_run(self.out, None, self.repository, warnings), self.inputs)
        self.assertTrue(any("executables" in warning for warning in warnings))


class SoloCheckTests(TempDirTestCase):
    """run validates solo.txt before cargo starts (F-4)."""

    def test_check_solo(self):
        good = self.write("good.txt", "m a::b\n")
        self.assertEqual(measure.check_solo(good), {("m", "a::b")})
        with self.assertRaises(measure.InputError):
            measure.check_solo(self.write("bad.txt", "one-word\n"))
        with self.assertRaises(measure.InputError):
            measure.check_solo(self.dir / "missing.txt")

    def test_run_stops_before_cargo_on_a_bad_solo_list_or_a_dirty_src(self):
        inputs = self.dir / "inputs"
        self.write("inputs/solo.txt", "one-word\n")
        calls = []

        def fake_run(argv, **keywords):
            calls.append(argv[0])
            if argv[0] == "rustc":
                return subprocess.CompletedProcess(argv, 0, "host: x86_64-unknown-linux-gnu\n", "")
            raise AssertionError(f"{argv[0]} must not run")

        args = measure.build_parser().parse_args(
            ["run", "--out", str(self.dir / "out"), "--inputs", str(inputs)]
        )
        with mock.patch.object(measure.subprocess, "run", fake_run):
            with self.assertRaises(measure.InputError):
                measure.command_run(args)
        self.assertEqual(calls, ["rustc"])
        # A good list, but uncommitted changes in src/.
        self.write("inputs/solo.txt", "m a::b\n")
        self.write("inputs/reference/RUN", "1\n")
        with mock.patch.object(measure.subprocess, "run", fake_run), mock.patch.object(
            measure, "source_changes", lambda repository: ["src/a.rs"]
        ):
            with self.assertRaises(measure.InputError) as caught:
                measure.command_run(args)
        self.assertIn("uncommitted", str(caught.exception))
        self.assertEqual(calls, ["rustc", "rustc"])


    def run_args(self):
        return measure.build_parser().parse_args(
            ["run", "--out", str(self.dir / "out"), "--inputs", str(self.dir / "inputs")]
        )

    def fake_cargo(self, calls):
        real = subprocess.run

        def fake_run(argv, **keywords):
            if argv[0] == "git":
                return real(argv, **keywords)
            calls.append(argv[0])
            if argv[0] == "rustc":
                return subprocess.CompletedProcess(argv, 0, "host: x86_64-unknown-linux-gnu\n", "")
            return subprocess.CompletedProcess(argv, 0)

        return fake_run

    def test_run_refuses_inputs_without_a_reference_run_id_and_records_it_otherwise(self):
        repository = self.dir / "repo"
        tree(repository, {"src/a.rs": "fn a() {}\n"})
        git(repository, "init", "-q")
        git(repository, "add", "-A")
        git(repository, "commit", "-q", "-m", "one")
        self.write("inputs/solo.txt", "m a::b\n")
        calls = []
        with mock.patch.object(measure, "REPOSITORY", repository), mock.patch.object(
            measure.subprocess, "run", self.fake_cargo(calls)
        ), mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(self.dir / "target")}):
            with self.assertRaises(measure.InputError) as caught:
                measure.command_run(self.run_args())
            self.assertIn("reference/RUN", str(caught.exception))
            self.assertEqual(calls, ["rustc"])
            self.write("inputs/reference/RUN", "50615081947\n")
            self.assertEqual(measure.command_run(self.run_args()), 0)
        record = json.loads((self.dir / "out" / "run.json").read_text())
        self.assertEqual(record["reference_run"], "50615081947")

    def test_run_refuses_uncommitted_changes_in_every_measured_path(self):
        repository = self.dir / "repo"
        tree(repository, {
            "src/a.rs": "fn a() {}\n", "tests/t.rs": "fn t() {}\n", "Cargo.toml": "[package]\n",
            "Cargo.lock": "# lock\n", ".config/nextest.toml": "[profile.regression]\n",
        })
        git(repository, "init", "-q")
        git(repository, "add", "-A")
        git(repository, "commit", "-q", "-m", "one")
        self.write("inputs/solo.txt", "m a::b\n")
        self.write("inputs/reference/RUN", "1\n")
        for path in ("tests/t.rs", "Cargo.toml", "Cargo.lock", ".config/nextest.toml"):
            with self.subTest(path=path):
                (repository / path).write_text("changed\n")
                calls = []
                with mock.patch.object(measure, "REPOSITORY", repository), mock.patch.object(
                    measure.subprocess, "run", self.fake_cargo(calls)
                ):
                    with self.assertRaises(measure.InputError) as caught:
                        measure.command_run(self.run_args())
                self.assertIn(path, str(caught.exception))
                self.assertEqual(calls, ["rustc"])
                git(repository, "checkout", "-q", "--", path)


# ---------------------------------------------------------------------------
# The selection, the filterset and the check (design Part D, Part E)


def spec(key_text, tests, windows=0.0, macos=0.0, lines=None, kind="module", binary="m", **extra):
    """One group of a synthetic measurement; `lines` is `{file: [[a, b]]}`."""
    return dict(
        key_text=key_text, tests=tests, windows=windows, macos=macos, lines=lines or {},
        kind=kind, binary=binary, **extra,
    )


LIB = "src/lib.rs"
WIN = "src/win.rs"


class SelectionBase(unittest.TestCase):
    """Synthetic groups.json, summary.json, reference sets and cause table."""

    def build(self, specs, table=None, platform_files=(), windows_only=(), failed=(), stopped=(),
              aim=95, floor=90, solo=frozenset(), unlisted=()):
        groups, seconds, tests = [], {}, set()
        covered = set()
        for item in specs:
            binary = item["binary"]
            key = (
                f"{binary} solo {item['tests'][0]}" if item["kind"] == "solo"
                else f"{binary} {item['key_text']}"
            )
            small = item["kind"] == "small"
            entry = {
                "key": key, "binary": binary, "kind": item["kind"],
                "candidate": item.get("candidate", not small),
                "tests": item["tests"], "cost": item["windows"] + item["macos"],
                "has_profile": item.get("has_profile", True),
                "lines": item["lines"],
            }
            if "error" in item:
                entry["error"] = item["error"]
            groups.append(entry)
            for name in item["tests"]:
                tests.add((binary, name))
                seconds[(binary, name)] = {
                    "windows": item["windows"] / len(item["tests"]),
                    "macos": item["macos"] / len(item["tests"]),
                }
            for file, ranges in item["lines"].items():
                for first, last in ranges:
                    covered.update((file, line) for line in range(first, last + 1))
        summary = {
            "suite": {"lines": {"covered": len(covered), "instrumented": len(covered)}},
            "tests": {
                "total": len(tests), "source": "junit",
                "failed": [{"binary": b, "name": n, "message": ""} for b, n in failed],
                "stopped": [{"binary": b, "name": n, "message": ""} for b, n in stopped],
            },
            "groups": {"no_profile": [], "zero_lines_review": []},
        }
        extra = set(windows_only)
        present = {"windows": tests | extra, "macos": set(tests)}
        linux = set(tests) - set(unlisted)
        present = {name: found - set(unlisted) for name, found in present.items()}
        self.groups_doc = {"version": 1, "groups": sorted(groups, key=lambda e: e["key"])}
        self.summary, self.seconds, self.linux, self.present = summary, seconds, linux, present
        self.args = dict(
            table=table or {"causes": []}, solo=solo, aim=aim, floor=floor,
            platform_files=set(platform_files),
        )
        return self

    def select(self, **overrides):
        arguments = dict(self.args, **overrides)
        return selection.select(
            self.groups_doc, self.summary, self.seconds, self.linux, self.present,
            arguments["platform_files"], arguments["table"], arguments["solo"],
            arguments["aim"], arguments["floor"], commit="c0ffee", sites=arguments.get("sites", ()),
            require_sites=arguments.get("require_sites", False),
        )

    def excluded(self, result, name):
        return [entry["key"] for entry in result["lists"][name]["excluded"]]


def cause(identifier, platform, tests, title="a cause"):
    return {
        "id": identifier, "platform": platform, "title": title, "evidence": "Cycle 04 F-1",
        "tests": [dict(binary="m", name=name) if isinstance(name, str) else name for name in tests],
    }


class GreedySelectionTests(SelectionBase):
    def core_and_three(self):
        return [
            spec("*small", ["core::t"], 5, 5, {LIB: [[1, 60]]}, kind="small", candidate=False),
            spec("a", ["a::t1"], 300, 200, {LIB: [[1, 60]]}),
            spec("b", ["b::t1"], 250, 150, {LIB: [[61, 70]]}),
            spec("c", ["c::t1"], 200, 100, {LIB: [[71, 100]]}),
        ]

    def test_the_aim_and_the_floor_continue_from_one_another(self):
        result = self.build(self.core_and_three()).select()
        # Free groups go first; at the aim (95 of 100 lines) b and c cost too much.
        self.assertEqual(self.excluded(result, "aim"), ["m a"])
        # The floor continues from the aim's list and takes b (90 of 100 lines), not c.
        self.assertEqual(self.excluded(result, "floor"), ["m a", "m b"])
        aim, floor = result["lists"]["aim"], result["lists"]["floor"]
        self.assertEqual((aim["kept_lines"], aim["kept_percent"]), (100, 100.0))
        self.assertEqual((floor["kept_lines"], floor["kept_percent"]), (90, 90.0))
        self.assertEqual(aim["saved_seconds"], {"windows": 300.0, "macos": 200.0, "total": 500.0})
        self.assertEqual(floor["saved_seconds"], {"windows": 550.0, "macos": 350.0, "total": 900.0})
        a, b = floor["excluded"]
        self.assertEqual((a["only_lines"], a["platform_lines"], a["order"]), (0, 0, 1))
        self.assertEqual((b["only_lines"], b["windows_seconds"], b["macos_seconds"]), (10, 250.0, 150.0))
        self.assertEqual(aim["retained"], {"protected": 0, "platform-lines": 0, "target": 2, "cause": 0})
        # A small group is never a candidate.
        self.assertNotIn("m *small", self.excluded(result, "floor"))
        self.assertEqual(result["commit"], "c0ffee")

    def test_candidates_go_by_cost_and_ties_by_key(self):
        specs = [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 100]]}, kind="small", candidate=False),
            spec("zz", ["a_first::t"], 100, 100, {LIB: [[1, 3]]}),
            spec("aa", ["z_last::t"], 100, 100, {LIB: [[1, 3]]}),
            spec("mm", ["mm::t"], 150, 100, {LIB: [[1, 3]]}),
        ]
        result = self.build(specs).select()
        # Dearest first, then the equally dear by key.
        self.assertEqual(self.excluded(result, "aim"), ["m mm", "m aa", "m zz"])

    def test_a_tie_at_the_target_is_taken_by_the_first_key(self):
        # Each of the two covers 3 lines alone: only one may go at 95% of 100 lines.
        specs = [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 94]]}, kind="small", candidate=False),
            spec("bb", ["a_first::t"], 100, 100, {LIB: [[95, 97]]}),
            spec("aa", ["z_last::t"], 100, 100, {LIB: [[98, 100]]}),
        ]
        result = self.build(specs).select()
        self.assertEqual(self.excluded(result, "aim"), ["m aa"])

    def test_the_union_of_the_groups_must_equal_the_suite(self):
        self.build(self.core_and_three())
        self.summary["suite"]["lines"]["covered"] = 101
        with self.assertRaises(selection.SelectionError) as caught:
            self.select()
        self.assertIn("101", str(caught.exception))
        self.assertIn("union", str(caught.exception))

    def test_the_aim_and_the_floor_are_checked(self):
        self.build(self.core_and_three())
        for aim, floor in [(90, 95), (100.5, 90), (95, 0)]:
            with self.subTest(aim=aim, floor=floor), self.assertRaises(selection.SelectionError):
                self.select(aim=aim, floor=floor)

    def test_the_output_is_json(self):
        result = self.build(self.core_and_three()).select()
        self.assertEqual(json.loads(json.dumps(result)), result)

    def test_the_run_is_compared_with_the_reference_linux_names(self):
        self.build(self.core_and_three(), unlisted=[("m", "c::t1")])
        self.linux.add(("m", "old::gone"))
        compared = self.select()["tests_compared"]
        self.assertEqual(compared["only_in_run"], ["m c::t1"])
        self.assertEqual(compared["only_in_reference"], ["m old::gone"])
        self.assertEqual((compared["only_in_run_count"], compared["only_in_reference_count"]), (1, 1))


class ProtectionTests(SelectionBase):
    def free_groups(self, **overrides):
        """Core covers everything; the candidates are free to exclude."""
        specs = [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 10]]}, kind="small", candidate=False),
            spec("target", ["target::t1", "target::t2"], 500, 500, {LIB: [[1, 10]]}, **overrides),
            spec("other", ["other::t1"], 400, 400, {LIB: [[1, 10]]}),
        ]
        return specs

    def test_nothing_is_protected_by_default(self):
        result = self.build(self.free_groups()).select()
        self.assertEqual(self.excluded(result, "aim"), ["m target", "m other"])
        self.assertEqual(result["protected"], [])

    def test_a_test_of_windows_or_macos_only_protects_its_group(self):
        self.build(self.free_groups(), windows_only=[("m", "target::windows_only")])
        result = self.select()
        self.assertEqual(self.excluded(result, "floor"), ["m other"])
        [entry] = result["protected"]
        self.assertEqual(entry["key"], "m target")
        [reason] = entry["reasons"]
        self.assertEqual((reason["rule"], reason["kind"]), ("a", "windows-or-macos-only-test"))
        self.assertEqual(reason["examples"], ["target::windows_only"])

    def test_a_failed_or_stopped_test_protects_its_group(self):
        for kind, arguments in [("failed", {"failed": [("m", "target::t2")]}),
                                ("stopped", {"stopped": [("m", "target::t2")]})]:
            with self.subTest(kind=kind):
                result = self.build(self.free_groups(), **arguments).select()
                self.assertEqual(self.excluded(result, "floor"), ["m other"])
                [entry] = result["protected"]
                self.assertEqual(entry["reasons"][0]["kind"], f"{kind}-under-coverage")
                self.assertEqual(entry["reasons"][0]["rule"], "b")

    def test_a_group_without_a_profile_or_with_an_error_is_protected_and_listed(self):
        for name, overrides, kind in [
            ("no profile", {"has_profile": False}, "no-profile"),
            ("error", {"error": "merge failed: x"}, "error"),
        ]:
            with self.subTest(name):
                result = self.build(self.free_groups(**overrides)).select()
                self.assertEqual(self.excluded(result, "floor"), ["m other"])
                [entry] = result["protected"]
                self.assertEqual(entry["key"], "m target")
                self.assertIn(kind, [reason["kind"] for reason in entry["reasons"]])

    def test_the_summarys_list_of_groups_without_a_profile_counts_too(self):
        self.build(self.free_groups())
        self.summary["groups"]["no_profile"] = [{"key": "m other", "binary": "m", "tests": 1, "directory": False}]
        result = self.select()
        self.assertEqual(self.excluded(result, "floor"), ["m target"])
        self.assertEqual([entry["key"] for entry in result["protected"]], ["m other"])

    def test_a_test_that_runs_nowhere_but_the_run_is_not_protected_by_rule_a(self):
        # In the run, not in the reference's Linux file: a new test (cost 0).
        result = self.build(self.free_groups(), unlisted=[("m", "target::t2")]).select()
        self.assertEqual(self.excluded(result, "floor"), ["m target", "m other"])

    def test_zero_lines_candidates_are_listed_for_the_review_not_protected(self):
        self.build(self.free_groups())
        self.summary["groups"]["zero_lines_review"] = ["m other"]
        result = self.select()
        self.assertEqual(result["zero_lines_review"], ["m other"])
        self.assertIn("m other", self.excluded(result, "aim"))

    def test_a_run_without_junit_is_noted(self):
        self.build(self.free_groups())
        self.summary["tests"]["source"] = "reference-linux"
        self.assertTrue(self.select()["notes"])


class PlatformLineTests(SelectionBase):
    def specs(self):
        return [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 10]]}, kind="small", candidate=False),
            spec("x", ["x::t"], 500, 500, {WIN: [[1, 5]], LIB: [[1, 10]]}),
            spec("y", ["y::t"], 400, 400, {WIN: [[1, 5]], LIB: [[1, 10]]}),
            spec("z", ["z::t"], 300, 300, {LIB: [[1, 10]]}),
        ]

    def test_a_group_alone_on_a_platform_file_line_is_kept(self):
        # y goes first? No: x is dearer; x leaves y the only cover of WIN.
        result = self.build(self.specs(), platform_files={WIN}, aim=50, floor=40).select()
        self.assertEqual(self.excluded(result, "floor"), ["m x", "m z"])
        x = result["lists"]["floor"]["excluded"][0]
        self.assertEqual((x["platform_lines"], x["platform_lines_shared"]), (0, 5))
        self.assertEqual(result["lists"]["floor"]["retained"]["platform-lines"], 1)

    def test_without_platform_files_both_go(self):
        result = self.build(self.specs(), platform_files=set(), aim=50, floor=40).select()
        self.assertEqual(self.excluded(result, "floor"), ["m x", "m y", "m z"])

    def test_lines_in_an_ordinary_file_do_not_count(self):
        # LIB lines only one group covers are not platform lines.
        specs = [
            spec("*small", ["core::t"], 1, 1, {WIN: [[1, 5]]}, kind="small", candidate=False),
            spec("only", ["only::t"], 500, 500, {LIB: [[1, 3]]}),
        ]
        result = self.build(specs, platform_files={WIN}, aim=1, floor=1).select()
        self.assertEqual(self.excluded(result, "floor"), ["m only"])


class CauseSelectionTests(SelectionBase):
    def specs(self):
        return [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 10]]}, kind="small", candidate=False),
            spec("g1", ["g1::a"], 500, 500, {LIB: [[1, 10]]}),
            spec("g2", ["g2::b"], 400, 400, {LIB: [[1, 10]]}),
            spec("g3", ["g3::c"], 300, 300, {LIB: [[1, 10]]}),
        ]

    def test_every_cause_keeps_a_failing_test(self):
        table = {"causes": [
            cause("two", "windows", ["g1::a", "g2::b"]),
            cause("one", "macos", ["g3::c"]),
        ]}
        result = self.build(self.specs(), table=table).select()
        # g1 may go (g2 still holds `two`), g2 may not, g3 holds all of `one`.
        self.assertEqual(self.excluded(result, "floor"), ["m g1"])
        chosen = result["lists"]["floor"]
        self.assertEqual(chosen["retained"]["cause"], 2)
        by_id = {entry["id"]: entry for entry in chosen["causes"]}
        self.assertEqual([t["name"] for t in by_id["two"]["kept_tests"]], ["g2::b"])
        self.assertEqual([t["group"] for t in by_id["one"]["kept_tests"]], ["m g3"])
        self.assertEqual(result["causes"]["count"], 2)
        self.assertEqual(result["causes"]["single"], 1)

    def test_a_cause_whose_tests_are_all_gated_off_is_listed_not_an_error(self):
        # R-E5.
        table = {"causes": [
            cause("gone", "windows", [dict(binary="m", name="gated::case", absent="cfg(not(windows))")]),
        ]}
        result = self.build(self.specs(), table=table).select()
        self.assertEqual(self.excluded(result, "floor"), ["m g1", "m g2", "m g3"])
        self.assertEqual([c["id"] for c in result["causes"]["unrepresentable"]], ["gone"])
        self.assertTrue(result["lists"]["floor"]["causes"][0]["unrepresentable"])
        self.assertIn("gone", selection.render_selection(result))

    def test_a_test_missing_for_another_reason_is_an_error(self):
        table = {"causes": [cause("lost", "windows", ["g1::a", "nowhere::case"])]}
        with self.assertRaises(selection.SelectionError) as caught:
            self.build(self.specs(), table=table).select()
        self.assertIn("nowhere::case", str(caught.exception))

    def test_a_test_is_present_on_its_own_platform_only(self):
        table = {"causes": [cause("mac", "macos", ["g1::a"])]}
        self.build(self.specs(), table=table)
        self.present["macos"].discard(("m", "g1::a"))
        with self.assertRaises(selection.SelectionError):
            self.select()

    def test_a_cause_test_in_no_group_is_always_kept(self):
        # `late::case` is in the reference run's Windows file and in no group.
        table = {"causes": [cause("late", "windows", ["g1::a", "late::case"])]}
        self.build(self.specs(), table=table, windows_only=[("m", "late::case")])
        result = self.select()
        self.assertIn("m g1", self.excluded(result, "floor"))
        kept = result["lists"]["floor"]["causes"][0]["kept_tests"]
        self.assertEqual([(t["name"], t["group"]) for t in kept], [("late::case", None)])

    def test_causes_in_a_protected_group_keep_it_whole(self):
        table = {"causes": [cause("c", "windows", ["g1::a"])]}
        result = self.build(self.specs(), table=table, failed=[("m", "g1::a")]).select()
        self.assertNotIn("m g1", self.excluded(result, "floor"))


class RestoredTests(unittest.TestCase):
    def test_a_valid_file(self):
        data = {"restored": [
            {"list": "aim", "key": "m a", "reason": "paths"},
            {"list": "floor", "key": "m a", "reason": "paths"},
        ]}
        loaded = selection.load_restored(data)
        self.assertEqual(loaded["aim"], [{"key": "m a", "reason": "paths"}])
        self.assertEqual(loaded["floor"], [{"key": "m a", "reason": "paths"}])
        self.assertEqual(selection.load_restored(None), {"aim": [], "floor": []})

    def test_a_malformed_file_is_refused(self):
        for data in [
            [],
            {"restored": {}},
            {"restored": [{"list": "both", "key": "m a", "reason": "x"}]},
            {"restored": [{"list": "aim", "key": "m a"}]},
            {"restored": [{"list": "aim", "key": "m a", "reason": " "}]},
            {"restored": [{"list": "aim", "key": "m a", "reason": "x"}] * 2},
            {"restored": [], "extra": 1},
        ]:
            with self.subTest(data=data), self.assertRaises(selection.SelectionError):
                selection.load_restored(data)

    def test_a_restoration_leaves_the_order_and_an_unknown_key_is_an_error(self):
        order = ["m a", "m b", "m c"]
        self.assertEqual(selection.apply_restored(order, [{"key": "m b", "reason": "x"}]), ["m a", "m c"])
        with self.assertRaises(selection.SelectionError) as caught:
            selection.apply_restored(order, [{"key": "m z", "reason": "x"}])
        self.assertIn("m z", str(caught.exception))


class FiltersetTests(unittest.TestCase):
    SSH = "manyhands::mutation_remote"
    SOLO = frozenset({
        ("m", "mod::tests::slow"),
        (SSH, "c5_resume_complete_slow"),
    })
    NAMES = [
        ("m", "mod::tests::a"), ("m", "mod::tests::b"), ("m", "mod::tests::slow"),
        ("m", "mod::tests::sub::deep"), ("m", "mod::other::z"), ("m", "top::case"),
        ("m", "alone"), ("m", "two_words"), ("m", "two_words_more"), ("m", "two_wordsx"),
        (SSH, "c5_resume_complete"), (SSH, "c5_resume_complete_extra"),
        (SSH, "c5_resume_complete_slow"), (SSH, "c5_resume_completeX"), (SSH, "c5_resume"),
        (SSH, "c5"), (SSH, "c5_resume_complete_more_words"),
        ("manyhands::bin/manyhands", "desktop::model::tests::x"),
        ("manyhands::bin/manyhands", "desktop::model::tests::y"),
    ]

    def groups(self):
        costs = {pair: 40.0 for pair in self.NAMES}
        return measure.partition_groups(self.NAMES, self.SOLO, costs)

    def clause_of(self, key):
        by_key = {entry["key"]: entry for entry in self.groups()}
        return selection.clause(by_key[key], selection.solo_tests_by_natural_key(self.SOLO))

    def test_the_clause_of_each_kind(self):
        table = [
            ("m solo mod::tests::slow", "binary_id(=m) & test(=mod::tests::slow)"),
            # A module's direct tests only, and not its solo test.
            ("m mod::tests",
             "binary_id(=m) & test(/^mod::tests::[^:]+$/) & not (test(=mod::tests::slow))"),
            ("m mod::tests::sub", "binary_id(=m) & test(/^mod::tests::sub::[^:]+$/)"),
            ("m mod::other", "binary_id(=m) & test(/^mod::other::[^:]+$/)"),
            ("m top", "binary_id(=m) & test(/^top::[^:]+$/)"),
            # A word key with its full number of words.
            ("m two_words", "binary_id(=m) & test(/^two_words(_[^:]*)?$/)"),
            (f"{self.SSH} c5_resume_complete",
             f"binary_id(=manyhands::mutation_remote) & test(/^c5_resume_complete(_[^:]*)?$/)"
             " & not (test(=c5_resume_complete_slow))"),
            # A whole short name.
            ("m alone", "binary_id(=m) & test(/^alone$/)"),
            (f"{self.SSH} c5_resume", "binary_id(=manyhands::mutation_remote) & test(/^c5_resume$/)"),
            ("manyhands::bin/manyhands desktop::model::tests",
             "binary_id(=manyhands::bin/manyhands) & test(/^desktop::model::tests::[^:]+$/)"),
        ]
        for key, expected in table:
            with self.subTest(key=key):
                self.assertEqual(self.clause_of(key), expected)

    def test_every_clause_matches_exactly_its_groups_tests(self):
        clauses = selection.verify_clauses(self.groups(), set(self.NAMES), self.SOLO)
        # One per group, none for a binary's small groups (there are none here).
        self.assertEqual(len(clauses), len(self.groups()))

    def test_a_new_test_of_a_group_is_matched_by_its_clause(self):
        known = set(self.NAMES) | {("m", "mod::tests::added_later"), (self.SSH, "c5_resume_complete_late")}
        selection.verify_clauses(self.groups(), known, self.SOLO)

    def test_a_wrong_clause_is_found(self):
        groups = self.groups()
        for entry in groups:
            if entry["key"] == "m two_words":
                entry["kind"] = "short"  # the clause would be `^two_words$`
        with self.assertRaises(selection.SelectionError) as caught:
            selection.verify_clauses(groups, set(self.NAMES), self.SOLO)
        self.assertIn("two_words_more", str(caught.exception))

    def test_a_module_clause_does_not_reach_a_submodule_or_a_sibling(self):
        parsed = selection.parse_clause(self.clause_of("m mod::tests"))
        self.assertTrue(selection.clause_matches(parsed, "m", "mod::tests::a"))
        self.assertFalse(selection.clause_matches(parsed, "m", "mod::tests::sub::deep"))
        self.assertFalse(selection.clause_matches(parsed, "m", "mod::testsx::a"))
        self.assertFalse(selection.clause_matches(parsed, "other", "mod::tests::a"))
        self.assertFalse(selection.clause_matches(parsed, "m", "mod::tests::slow"))

    def test_regex_characters_are_escaped(self):
        self.assertEqual(selection.regex_escape("a.b+c(d)"), "a\\.b\\+c\\(d\\)")
        entry = {"key": "m a.b", "binary": "m", "kind": "short", "tests": ["a.b"]}
        self.assertEqual(selection.clause(entry, {}), "binary_id(=m) & test(/^a\\.b$/)")
        parsed = selection.parse_clause(selection.clause(entry, {}))
        self.assertTrue(selection.clause_matches(parsed, "m", "a.b"))
        self.assertFalse(selection.clause_matches(parsed, "m", "axb"))

    def test_a_name_that_a_clause_cannot_carry_is_refused(self):
        entry = {"key": "m a)b", "binary": "m", "kind": "short", "tests": ["a)b"]}
        with self.assertRaises(selection.SelectionError):
            selection.clause(entry, {})
        with self.assertRaises(selection.SelectionError):
            selection.clause({"key": "m *small", "binary": "m", "kind": "small", "tests": []}, {})


class TomlBlockTests(unittest.TestCase):
    def test_the_block_parses_and_holds_the_filter(self):
        excluded = [
            {"key": "m a", "seconds": 1234.4},
            {"key": "m solo b::c", "seconds": 400.0},
        ]
        clauses = [
            "binary_id(=m) & test(/^a::[^:]+$/)",
            "binary_id(=m) & test(=b::c)",
        ]
        text = selection.toml_block("2026-12-20", "a0f5b1fa", 93.46, excluded, clauses, "4242")
        data = tomllib.loads(text)
        [override] = data["profile"]["regression"]["overrides"]
        self.assertEqual(override["platform"], 'cfg(any(windows, target_os = "macos"))')
        self.assertEqual(override["default-filter"], selection.default_filter(clauses))
        self.assertEqual(
            override["default-filter"],
            "not (\n  binary_id(=m) & test(/^a::[^:]+$/)\n  | binary_id(=m) & test(=b::c)\n)\n",
        )
        self.assertEqual(set(override), {"platform", "default-filter"})
        comments = [line for line in text.splitlines() if line.startswith("#")]
        self.assertIn("# measured 2026-12-20 at a0f5b1fa; kept product regions 93.46% of the whole", comments)
        self.assertEqual(comments[-2:], ["#   m a  1234", "#   m solo b::c  400"])
        self.assertIn("# 4242:", comments)

    def test_a_block_without_a_reference_run_is_refused(self):
        for missing in (None, "", "  "):
            with self.assertRaises(selection.SelectionError, msg=repr(missing)):
                selection.toml_block("d", "c", 90.0, [{"key": "m a", "seconds": 1.0}], ["binary_id(=m)"], missing)

    def test_a_filter_with_nothing_or_a_triple_quote_is_refused(self):
        with self.assertRaises(selection.SelectionError):
            selection.default_filter([])
        with self.assertRaises(selection.SelectionError):
            selection.toml_block("d", "c", 90.0, [{"key": "m a", "seconds": 1.0}], ["a ''' b"], "1")


class CheckLoopTests(unittest.TestCase):
    """selection.run_check with regions given per group."""

    def region(self, line, file=LIB):
        return (file, line, 1, line, 5)

    def setup(self, groups, order, suite, platform=(WIN,), floor=40, aim=95, exports=None):
        """`groups`: key -> (cost, lines, regions, only_lines). `exports`:
        key -> the platform-file regions of the group's own export (None: no
        export, the restoration goes by lines); the keys asked for are in
        `self.exported`."""
        self.exported = []
        entries = {
            key: {"cost": cost, "lines": lines, "only_lines": only}
            for key, (cost, lines, _, only) in groups.items()
        }
        regions = {key: set(found) for key, (_, _, found, _) in groups.items()}
        calls = []

        def measure(kept):
            calls.append(sorted(kept))
            found = set()
            for key in kept:
                found |= regions[key]
            return found

        def group_regions(keys):
            self.exported.extend(keys)
            return {key: set(exports[key]) for key in keys}

        result = selection.run_check(
            order, entries, suite, set(platform), measure, floor, aim,
            group_regions=None if exports is None else group_regions,
        )
        return result, calls

    def test_a_lost_platform_region_restores_the_cheapest_covering_group(self):
        region = self.region(5, WIN)
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m g1": (10, {WIN: [[1, 10]]}, {region}, 0),
            "m g2": (5, {WIN: [[1, 10]]}, {region}, 0),
            "m g3": (1, {LIB: [[2, 2]]}, {self.region(2)}, 0),
        }
        suite = {region, self.region(1), self.region(2)}
        result, calls = self.setup(groups, ["m g1", "m g2", "m g3"], suite)
        self.assertEqual(result["excluded"], ["m g1", "m g3"])
        [restoration] = result["restorations"]
        self.assertEqual((restoration["key"], restoration["kind"], restoration["pass"]), ("m g2", "platform-region", 1))
        self.assertIn("src/win.rs", restoration["reason"])
        self.assertEqual(len(calls), 2)
        self.assertEqual(result["passes"][0]["lost_platform_regions"], 1)
        self.assertEqual(result["passes"][1]["lost_platform_regions"], 0)
        self.assertEqual((result["kept_regions"], result["suite_regions"]), (2, 3))
        self.assertTrue(result["floor_reached"])
        self.assertFalse(result["aim_reached"])

    def test_equally_cheap_groups_are_taken_by_key(self):
        region = self.region(5, WIN)
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m b": (5, {WIN: [[1, 10]]}, {region}, 0),
            "m a": (5, {WIN: [[1, 10]]}, {region}, 0),
        }
        result, _ = self.setup(groups, ["m b", "m a"], {region, self.region(1)})
        self.assertEqual([r["key"] for r in result["restorations"]], ["m a"])

    def test_without_a_group_for_the_first_line_the_last_excluded_group_of_the_file_is_restored(self):
        region = self.region(50, WIN)
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m g1": (10, {WIN: [[1, 10]]}, {region}, 0),
            "m g2": (5, {WIN: [[1, 10]]}, {region}, 0),
            "m g3": (1, {LIB: [[2, 2]]}, set(), 0),
        }
        result, _ = self.setup(groups, ["m g1", "m g2", "m g3"], {region, self.region(1)})
        # Reverse order of exclusion: g2 before g1 (g3 covers nothing in the file).
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g2"])
        self.assertIn("last excluded group", result["restorations"][0]["reason"])

    def test_a_region_no_excluded_group_covers_stops_the_check(self):
        region = self.region(5, "src/other_win.rs")
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m g1": (10, {WIN: [[1, 10]]}, set(), 0),
        }
        with self.assertRaises(selection.SelectionError) as caught:
            self.setup(groups, ["m g1"], {region, self.region(1)}, platform={WIN, "src/other_win.rs"})
        self.assertIn("src/other_win.rs", str(caught.exception))

    def test_a_region_a_restored_group_covers_waits_for_the_next_pass(self):
        first, second = self.region(5, WIN), self.region(6, WIN)
        groups = {
            "m g1": (10, {WIN: [[1, 10]]}, {first, second}, 0),
            "m g2": (20, {WIN: [[1, 10]]}, {second}, 0),
        }
        result, calls = self.setup(groups, ["m g1", "m g2"], {first, second}, floor=1)
        # g1 (cheaper) is restored for the first region and covers the second line too.
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g1"])
        self.assertEqual(result["excluded"], ["m g2"])

    def test_below_the_floor_groups_come_back_in_the_reverse_order_of_exclusion(self):
        suite = {self.region(line) for line in range(1, 11)}
        groups = {
            f"m h{n}": (100 - n, {LIB: [[2 * n - 1, 2 * n]]}, {self.region(2 * n - 1), self.region(2 * n)}, 2)
            for n in range(1, 6)
        }
        order = [f"m h{n}" for n in range(1, 6)]
        result, calls = self.setup(groups, order, suite, floor=60)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m h5", "m h4", "m h3"])
        self.assertEqual({r["kind"] for r in result["restorations"]}, {"floor"})
        self.assertEqual(result["excluded"], ["m h1", "m h2"])
        self.assertEqual((result["kept_regions"], result["percent"]), (6, 60.0))

    def test_the_floor_pass_restores_the_shortest_reverse_suffix_that_reaches_the_floor(self):
        # I-1: ten excluded groups with the same lines; only the last two hold
        # many regions. The design's rule stops after those two, whatever the
        # lines say.
        core = {("src/lib.rs", n, 1, n, 2) for n in range(1, 881)}
        groups = {"m core": (1, {LIB: [[1, 880]]}, core, 0)}
        order, nxt = [], 1000
        for i in range(10):
            found = {(LIB, nxt + j, 1, nxt + j, 2) for j in range(56 if i >= 8 else 1)}
            nxt += 100
            groups[f"m g{i}"] = (50 - i, {LIB: [[nxt, nxt + 9]]}, found, 10)
            order.append(f"m g{i}")
        suite = set().union(*(found for _, _, found, _ in groups.values()))
        result, calls = self.setup(groups, order, suite, floor=99, aim=99.5)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g9", "m g8"])
        self.assertEqual(result["kept_regions"], 992)
        # About log2(10) probes besides the first measurement, none repeated.
        self.assertLessEqual(len(calls), 6)
        self.assertEqual(len(calls), len({tuple(call) for call in calls}))

    def test_the_floor_pass_equals_restoring_one_group_at_a_time(self):
        import random
        for seed in range(25):
            generator = random.Random(seed)
            everything = {self.region(line) for line in range(1, 41)}
            groups = {"m core": (1, {LIB: [[1, 1]]}, {self.region(line) for line in range(1, 21)}, 0)}
            order = []
            pool = sorted(everything - groups["m core"][2])
            generator.shuffle(pool)
            for n in range(10):
                found = set(pool[n * 2: n * 2 + 2]) | set(generator.sample(sorted(everything), 2))
                groups[f"m h{n}"] = (100 - n, {LIB: [[1, 1]]}, found, generator.randint(0, 5))
                order.append(f"m h{n}")
            suite = set().union(*(found for _, _, found, _ in groups.values()))
            floor = generator.choice([60, 75, 90, 99])
            result, _ = self.setup(groups, order, suite, floor=floor)
            # The design's rule, one group per measurement.
            gone, expected = list(order), []
            while True:
                kept = set(groups["m core"][2])
                for key in order:
                    if key not in gone:
                        kept |= groups[key][2]
                if len(kept) * 100 >= floor * len(suite):
                    break
                expected.append(gone.pop())
            self.assertEqual([r["key"] for r in result["restorations"]], expected, seed)

    def test_the_floor_pass_goes_on_one_group_at_a_time_when_nothing_is_estimated(self):
        suite = {self.region(line) for line in range(1, 11)}
        groups = {
            f"m h{n}": (100 - n, {LIB: [[2 * n - 1, 2 * n]]}, {self.region(2 * n - 1), self.region(2 * n)}, 0)
            for n in range(1, 6)
        }
        result, calls = self.setup(groups, [f"m h{n}" for n in range(1, 6)], suite, floor=60)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m h5", "m h4", "m h3"])

    def test_both_kinds_of_restoration_come_in_turn_and_never_undo_each_other(self):
        region = self.region(5, WIN)
        suite = {region} | {self.region(line) for line in range(1, 9)}
        groups = {
            "m g1": (10, {WIN: [[1, 10]]}, {region}, 0),
            **{
                f"m h{n}": (50 - n, {LIB: [[n, n]]}, {self.region(n)}, 1)
                for n in range(1, 9)
            },
        }
        order = ["m g1"] + [f"m h{n}" for n in range(1, 9)]
        result, _ = self.setup(groups, order, suite, floor=50)
        kinds = [r["kind"] for r in result["restorations"]]
        self.assertEqual(kinds[0], "platform-region")
        self.assertEqual(set(kinds[1:]), {"floor"})
        self.assertIn("m g1", set(groups) - set(result["excluded"]))
        self.assertTrue(result["floor_reached"])
        self.assertGreaterEqual(result["kept_regions"] * 100, 50 * result["suite_regions"])

    def test_the_aim_is_reported(self):
        suite = {self.region(line) for line in range(1, 21)}
        groups = {
            "m core": (1, {LIB: [[1, 19]]}, {self.region(line) for line in range(1, 20)}, 0),
            "m g": (10, {LIB: [[20, 20]]}, {self.region(20)}, 1),
        }
        result, _ = self.setup(groups, ["m g"], suite, floor=90, aim=95)
        self.assertEqual(result["percent"], 95.0)
        self.assertTrue(result["aim_reached"])
        result, _ = self.setup(groups, ["m g"], suite, floor=90, aim=96)
        self.assertFalse(result["aim_reached"])

    def test_nothing_to_restore_is_one_pass(self):
        suite = {self.region(1)}
        groups = {"m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0), "m g": (9, {LIB: [[1, 1]]}, set(), 0)}
        result, calls = self.setup(groups, ["m g"], suite)
        self.assertEqual(result["restorations"], [])
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0], ["m core"])


class CheckRoundOneTests(unittest.TestCase):
    """Fix round 1 of Task 7: passes, caching, partial results, percentages."""

    region = CheckLoopTests.region
    setup = CheckLoopTests.setup

    def test_a_long_chain_of_restorations_settles(self):
        # I-2: 45 excluded groups all cover a hot platform-file line; only
        # the dearest covers the lost region, so the cheaper ones come back
        # first, one per pass. 45 passes are fewer than the order allows.
        region = (WIN, 5, 10, 5, 20)
        groups = {"m core": (1, {WIN: [[5, 5]]}, {(WIN, 5, 1, 5, 9)}, 0)}
        order = []
        for n in range(45):
            key = f"m g{n:02d}"
            groups[key] = (100 - n, {WIN: [[5, 5]]}, {region} if n == 0 else set(), 0)
            order.append(key)
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90)
        self.assertEqual(len(result["restorations"]), 45)
        self.assertEqual(result["excluded"], [])
        self.assertLessEqual(len(result["passes"]), len(order) + 1)

    def test_the_result_counts_the_platform_regions(self):
        # M-3.
        platform = self.region(5, WIN)
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1), platform}, 0),
            "m g": (9, {LIB: [[2, 2]]}, {self.region(2)}, 1),
        }
        result, _ = self.setup(groups, ["m g"], {self.region(1), self.region(2), platform})
        self.assertEqual(result["platform_regions"], {"suite": 1, "kept": 1})

    def test_a_failure_carries_what_was_tried(self):
        # M-5.
        region = self.region(5, "src/other_win.rs")
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m g1": (10, {WIN: [[1, 10]]}, set(), 0),
        }
        with self.assertRaises(selection.CheckFailed) as caught:
            self.setup(groups, ["m g1"], {region, self.region(1)}, platform={WIN, "src/other_win.rs"})
        partial = caught.exception.partial
        self.assertEqual(partial["excluded"], ["m g1"])
        self.assertEqual(partial["restorations"], [])
        self.assertEqual(partial["passes"][0]["lost_platform_regions"], 1)
        text = selection.render_check_failure(
            "floor", caught.exception, [{"key": "m h", "reason": "paths"}], 40, 95, "abc", "2026-12-20"
        )
        self.assertIn("could not be settled", text)
        self.assertIn("src/other_win.rs", text)
        self.assertIn("m h: paths", text)

    def test_a_floor_that_cannot_be_reached_is_a_failure_with_a_partial_result(self):
        groups = {"m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0), "m g": (9, {LIB: [[2, 2]]}, set(), 0)}
        with self.assertRaises(selection.CheckFailed) as caught:
            self.setup(groups, ["m g"], {self.region(1), self.region(2)}, floor=99)
        self.assertIn("floor", str(caught.exception))
        self.assertEqual(caught.exception.partial["passes"][0]["pass"], 1)

    def test_percentages_never_round_up_across_a_limit(self):
        # M-5.
        self.assertEqual(selection.percent_down(94999, 100000), 94.999)
        self.assertEqual(selection.percent_down(1, 3), 33.333)
        self.assertEqual(selection.format_percent(94.999), "94.99")
        self.assertEqual(selection.format_percent(95.0), "95.00")
        self.assertEqual(selection.format_percent(93.46), "93.46")
        text = selection.toml_block("d", "c", 94.999, [{"key": "m a", "seconds": 1.0}], ["binary_id(=m)"], "1")
        self.assertIn("94.99%", text)
        self.assertNotIn("95.0", text)


class PlatformRegionPickTests(unittest.TestCase):
    """Fix round 3 (R-1): a lost platform region is restored from the
    excluded group whose own export holds it, not by the line."""

    region = CheckLoopTests.region
    setup = CheckLoopTests.setup

    def chain(self, count, holder, extra=None):
        """`count` excluded groups that all cover the region's line; only
        `holder` holds the region itself."""
        region = (WIN, 5, 10, 5, 20)
        groups = {"m core": (1, {WIN: [[5, 5]]}, {(WIN, 5, 1, 5, 9)}, 0)}
        exports = {}
        order = []
        for n in range(count):
            key = f"m g{n:02d}"
            holds = n in holder
            groups[key] = (100 - n, {WIN: [[5, 5]]}, {region} if holds else set(), 0)
            exports[key] = {region} if holds else set()
            order.append(key)
        return groups, order, exports, region

    def test_the_group_that_holds_the_region_is_the_only_one_restored(self):
        # The probe1 case of round 1: 45 groups cover the line; one holds the region.
        groups, order, exports, region = self.chain(45, {0})
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g00"])
        self.assertEqual(len(result["passes"]), 2)
        self.assertEqual(len(result["excluded"]), 44)
        self.assertIn("holds the region", result["restorations"][0]["reason"])

    def test_the_cheapest_of_the_groups_that_hold_it_is_taken_and_ties_go_by_key(self):
        groups, order, exports, region = self.chain(10, {2, 5, 9})
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g09"])
        groups, order, exports, region = self.chain(4, {1, 2})
        for key in ("m g01", "m g02"):
            groups[key] = (50, groups[key][1], groups[key][2], 0)
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g01"])

    def test_a_group_restored_for_one_region_serves_the_others_it_holds(self):
        first, second = (WIN, 5, 10, 5, 20), (WIN, 6, 1, 6, 2)
        groups = {
            "m core": (1, {LIB: [[1, 1]]}, {self.region(1)}, 0),
            "m a": (10, {WIN: [[5, 6]]}, {first, second}, 0),
            "m b": (20, {WIN: [[5, 6]]}, {first, second}, 0),
        }
        exports = {"m a": {first, second}, "m b": {first, second}}
        result, _ = self.setup(groups, ["m a", "m b"], {first, second, self.region(1)}, floor=1, exports=exports)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m a"])

    def test_only_excluded_groups_are_exported_each_once_and_cheapest_first(self):
        groups, order, exports, region = self.chain(30, {20})
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        self.assertEqual(len(self.exported), len(set(self.exported)))
        self.assertTrue(set(self.exported) <= set(order))
        self.assertNotIn("m core", self.exported)
        # The holder costs 80; the groups dearer than it are not exported.
        self.assertNotIn("m g00", self.exported)
        self.assertIn("m g20", self.exported)
        self.assertEqual([r["key"] for r in result["restorations"]], ["m g20"])

    def test_a_restoration_that_does_not_recover_its_region_is_a_failure(self):
        groups, order, exports, region = self.chain(3, {1})
        groups["m g01"] = (groups["m g01"][0], groups["m g01"][1], set(), 0)  # the export lies
        with self.assertRaises(selection.CheckFailed) as caught:
            self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        self.assertIn("m g01", str(caught.exception))
        self.assertIn("did not recover", str(caught.exception))

    def test_when_no_export_holds_the_region_the_line_rule_is_the_fallback_and_says_so(self):
        groups, order, exports, region = self.chain(3, set())
        groups["m g02"] = (groups["m g02"][0], groups["m g02"][1], {region}, 0)
        result, _ = self.setup(groups, order, {region, (WIN, 5, 1, 5, 9)}, floor=90, exports=exports)
        [restoration] = result["restorations"]
        self.assertEqual(restoration["key"], "m g02")  # the cheapest that covers the line
        self.assertIn("no excluded group's export holds", restoration["reason"])


class BinaryMeasurerTests(unittest.TestCase):
    """I-2: a pass re-measures only the binaries whose kept set changed."""

    def setUp(self):
        self.calls = []
        self.binary_of = {"a1": "a", "a2": "a", "b1": "b", "b2": "b"}
        self.with_profile = {"a": frozenset({"a1", "a2"}), "b": frozenset({"b1", "b2"})}
        self.found = {"a1": {1}, "a2": {2}, "b1": {3}, "b2": {4}}

    def compute_many(self, items):
        self.calls.append(items)
        return [set().union(*(self.found[key] for key in keys)) for _, keys in items]

    def measurer(self, whole=None):
        return selection.binary_measurer(
            self.binary_of, self.with_profile, self.compute_many, whole or {}
        )

    def test_a_binary_is_measured_once_per_kept_set(self):
        measure = self.measurer()
        self.assertEqual(measure(["a1", "b1", "b2"]), {1, 3, 4})
        self.assertEqual(measure(["a1", "b1", "b2"]), {1, 3, 4})
        self.assertEqual(len(self.calls), 1)
        # Only b changes: only b is measured again; a's result is reused.
        self.assertEqual(measure(["a1", "b1"]), {1, 3})
        self.assertEqual([[binary for binary, _ in call] for call in self.calls], [["a", "b"], ["b"]])

    def test_a_binary_with_all_its_groups_kept_reuses_the_whole_export(self):
        measure = self.measurer(whole={"a": {1, 2}, "b": {3, 4}})
        self.assertEqual(measure(["a1", "a2", "b1"]), {1, 2, 3})
        self.assertEqual([[binary for binary, _ in call] for call in self.calls], [["b"]])
        self.assertEqual(measure(["a1", "a2", "b1", "b2"]), {1, 2, 3, 4})
        self.assertEqual(len(self.calls), 1)

    def test_a_binary_with_nothing_kept_contributes_nothing(self):
        measure = self.measurer()
        self.assertEqual(measure(["a1"]), {1})
        self.assertEqual(self.calls, [[("a", ("a1",))]])


class UnderMeasuredTests(SelectionBase):
    SITES = {"sites": [
        {"site": "src/factory/host_tests.rs:172", "why": "abort", "binary": "m", "modules": ["fac::host_tests"]},
        {"site": "the crash tests", "why": "kills children", "test_pattern": "_crashes$|fault_matrix"},
    ]}

    def specs(self):
        return [
            spec("*small", ["core::t"], 1, 1, {LIB: [[1, 10]]}, kind="small", candidate=False),
            spec("fac::host_tests", ["fac::host_tests::one"], 500, 500, {LIB: [[1, 10]]}),
            spec("solo", ["x::context_cleanup_stops_and_crashes"], 400, 400, {LIB: [[1, 10]]}, kind="solo"),
            spec("plain", ["plain::t"], 300, 300, {LIB: [[1, 10]]}),
        ]

    def test_load_sites_validates_the_list(self):
        self.assertEqual(len(selection.load_sites(self.SITES)), 2)
        for bad in [[], {"sites": [{"site": "x"}]}, {"sites": [{"site": "x", "why": "y"}]},
                    {"sites": [{"site": "x", "why": "y", "modules": "a"}]},
                    {"sites": [{"site": "x", "why": "y", "test_pattern": "("}]}]:
            with self.subTest(bad=bad), self.assertRaises(selection.SelectionError):
                selection.load_sites(bad)

    def test_excluded_groups_that_hold_a_known_site_are_flagged_for_the_review(self):
        sites = selection.load_sites(self.SITES)
        result = self.build(self.specs()).select(sites=sites)
        flagged = {entry["key"]: [site["site"] for site in entry["sites"]]
                   for entry in result["lists"]["floor"]["under_measured"]}
        self.assertEqual(flagged, {
            "m fac::host_tests": ["src/factory/host_tests.rs:172"],
            "m solo x::context_cleanup_stops_and_crashes": ["the crash tests"],
        })
        text = selection.render_selection(result)
        self.assertIn("src/factory/host_tests.rs:172", text)
        self.assertIn("for the review by hand", text)
        # A site of another binary does not match.
        other = self.build(self.specs()).select(sites=selection.load_sites({"sites": [
            {"site": "s", "why": "w", "binary": "other", "modules": ["fac::host_tests"]}]}))
        self.assertEqual(other["lists"]["floor"]["under_measured"], [])

    def test_the_loss_counts_of_the_report_are_shown(self):
        self.build(self.specs())
        self.summary["stray_profiles"] = 27
        self.summary["groups"]["unfiled_profiles"] = 2
        self.summary["groups"]["keyless_directories"] = [{"directory": "d", "profiles": 1}]
        result = self.select()
        self.assertEqual(result["profile_losses"], {"stray": 27, "unfiled": 2, "keyless": 1})
        text = selection.render_selection(result)
        self.assertIn("27 stray", text)

    # Names as the library's tests have them (module paths of the test tree,
    # not file names: a `#[path]` mount or a renamed `mod` changes them).
    REAL_NAMES = [
        ("manyhands", "factory::stage_tests::worker_child"),
        ("manyhands", "factory::sandbox_tests::a_sandbox_runs"),
        ("manyhands", "factory::host_tests::parent_killed_child"),
        ("manyhands", "repository::local_sync::run_tests::checkout_write_tests::first_write_child"),
        ("manyhands", "repository::remote::sync::tests::a_crashed_sync_hand_off_blocks_no_other_item"),
        ("manyhands", "repository::closure::run_tests::context_cleanup_stops_and_crashes"),
    ]

    def test_every_site_of_the_committed_list_names_real_tests(self):
        # Round 2: a module named after a file, not a test path, never matches.
        data = json.loads((COVERAGE / "under-measured.json").read_text(encoding="utf-8"))
        sites = selection.load_sites(data)
        self.assertEqual(selection.unmatched_sites(sites, self.REAL_NAMES), [])
        stale = ["repository::local_sync::checkout_write_tests", "repository::remote::sync_tests"]
        for site in sites:
            self.assertFalse(set(site["modules"]) & set(stale), site["site"])

    def test_a_site_that_matches_no_test_is_found(self):
        sites = selection.load_sites({"sites": [
            {"site": "right", "why": "w", "modules": ["a::b"]},
            {"site": "wrong", "why": "w", "modules": ["a::bb"]},
            {"site": "other", "why": "w", "binary": "x", "modules": ["a::b"]},
            {"site": "pattern", "why": "w", "test_pattern": "_crashes$"},
        ]})
        names = [("m", "a::b::t"), ("m", "c::d_crashes")]
        self.assertEqual([site["site"] for site in selection.unmatched_sites(sites, names)], ["wrong", "other"])

    def test_select_can_require_every_site_to_match_a_test_of_the_run(self):
        sites = selection.load_sites({"sites": [
            {"site": "real", "why": "w", "modules": ["fac::host_tests"]},
            {"site": "gone", "why": "w", "modules": ["fac::missing_tests"]},
        ]})
        self.build(self.specs())
        # Opt-in: without it the list is only matched.
        self.select(sites=sites)
        with self.assertRaises(selection.SelectionError) as caught:
            self.select(sites=sites, require_sites=True)
        self.assertIn("gone", str(caught.exception))

    def test_the_committed_list_loads(self):
        data = json.loads((COVERAGE / "under-measured.json").read_text(encoding="utf-8"))
        sites = selection.load_sites(data)
        self.assertTrue(any("stage_tests" in site["site"] for site in sites))


class SelectAndCheckCommandTests(TempDirTestCase):
    """select and check end to end on a tiny repository, with stand-ins for
    llvm-profdata and llvm-cov."""

    def setUp(self):
        super().setUp()
        self.repository = self.dir / "repo"
        tree(self.repository, {
            "src/lib.rs": "pub fn a() {}\n",
            "src/win.rs": "#[cfg(windows)]\nfn w() {}\n",
        })
        git(self.repository, "init", "-q")
        git(self.repository, "add", "-A")
        git(self.repository, "commit", "-q", "-m", "one")
        self.out = self.dir / "out"
        self.inputs = self.dir / "inputs"
        reference = {
            "junit-x86_64-unknown-linux-gnu": "linux",
            "junit-x86_64-pc-windows-msvc-1of1": "windows",
            "junit-aarch64-apple-darwin-1of1": "macos",
        }
        tests = [("m", "core::t", 1.0), ("m", "a::t", 300.0), ("m", "b::t", 200.0)]
        for artifact, platform in reference.items():
            self.write(f"inputs/reference/{artifact}/junit.xml", junit(
                [(b, n, s if platform != "linux" else 1.0) for b, n, s in tests]
            ))
        self.write("inputs/solo.txt", "")
        self.write("inputs/reference/RUN", "50615081947\n")
        self.write("out/run.json", json.dumps({
            "commit": head(self.repository), "inputs": str(self.inputs),
            "solo_sha256": measure.solo_checksum(self.inputs / "solo.txt"),
            "start": "2026-12-20T10:00:00+00:00",
        }))
        executable = self.write("bin/m", "")
        self.cli = self.write("target/llvm-cov-target/debug/manyhands-cli", "")

        def region(line, file="lib.rs"):
            return [line, 1, line, 5, 1]

        lines = {
            "m *small": ({LIB: [[1, 2]], WIN: [[1, 1]]}, "core::t"),
            "m a": ({LIB: [[1, 2]]}, "a::t"),
            "m b": ({LIB: [[3, 4]], WIN: [[1, 1]]}, "b::t"),
        }
        groups = []
        for key, (covered, name) in lines.items():
            small = key.endswith("*small")
            groups.append({
                "key": key, "binary": "m", "kind": "small" if small else "module",
                "candidate": not small, "tests": [name], "cost": 0, "has_profile": True,
                "executable": str(executable), "lines": covered,
            })
            if small:
                groups[-1]["members"] = ["m core"]
        self.write("out/groups.json", json.dumps({"version": 1, "groups": groups}))
        self.write("out/summary.json", json.dumps({
            "version": 1,
            "suite": {"lines": {"covered": 5, "instrumented": 5}, "regions": {"covered": 5, "instrumented": 5}},
            "tests": {"total": 3, "source": "junit", "failed": [], "stopped": []},
            "groups": {"no_profile": [], "zero_lines_review": []},
            "binaries": {"m": {}},
        }))
        # The profiles `report` merged: the regions each group covers.
        for key, regions in {"m *small": "r1 r2", "m a": "r1 r2", "m b": "r3 r4 W"}.items():
            self.write(f"out/merged/{group.directory_name(key)}.profdata", regions)
        raw = {
            "lines": {}, "functions": [], "test_lines": {},
            "regions": {LIB: [region(n) for n in (1, 2, 3, 4)], WIN: [region(1)]},
        }
        self.write(
            f"out/export/{group.directory_name(group.binary_key('m'))}.raw.json", json.dumps(raw)
        )
        legacy = TestFunctionTests.legacy("manyhands", "a", "run")
        self.profdata = self.stub("profdata", """
import sys
arguments = sys.argv[1:]
listing = [a for a in arguments if a.startswith("-input-files=")][0].split("=", 1)[1]
output = arguments[arguments.index("-o") + 1]
tokens = set()
for name in open(listing).read().split():
    tokens.update(open(name).read().split())
open(output, "w").write(" ".join(sorted(tokens)))
""")
        self.cov = self.stub("cov", f"""
import json, sys
profile = [a for a in sys.argv if a.startswith("-instr-profile=")][0].split("=", 1)[1]
open("{self.dir}/cov-calls.log", "a").write(profile + "\\n")
tokens = open(profile).read().split()
places = {{"r1": ("lib.rs", 1), "r2": ("lib.rs", 2), "r3": ("lib.rs", 3), "r4": ("lib.rs", 4), "W": ("win.rs", 1)}}
functions = []
for token in tokens:
    file, line = places[token]
    functions.append({{"name": {legacy!r}, "count": 1,
                       "filenames": ["{self.repository}/src/" + file],
                       "regions": [[line, 1, line, 5, 1, 0, 0, 0]]}})
print(json.dumps({{"data": [{{"functions": functions}}]}}))
""")

    def stub(self, name, body):
        path = self.write(f"stubs/{name}", f"#!{sys.executable}\n{body}")
        path.chmod(0o755)
        return str(path)

    def run_command(self, *argv):
        args = measure.build_parser().parse_args(argv)
        environment = {
            "LLVM_COV": self.cov, "LLVM_PROFDATA": self.profdata,
            "CARGO_TARGET_DIR": str(self.dir / "target"),
        }
        with mock.patch.object(measure, "REPOSITORY", self.repository), mock.patch.dict(
            os.environ, environment
        ):
            with contextlib.redirect_stdout(io.StringIO()):
                return measure.COMMANDS[args.command][2](args)

    def table(self):
        return self.write("causes.json", json.dumps({"causes": [
            {"id": "c", "platform": "windows", "title": "t", "evidence": "e",
             "tests": [{"binary": "m", "name": "a::t"}, {"binary": "m", "name": "b::t"}]},
        ]}))

    def select(self, aim="95", floor="40"):
        return self.run_command(
            "select", "--out", str(self.out), "--aim", aim, "--floor", floor,
            "--causes", str(self.table()), "--sites", str(self.sites()),
        )

    def sites(self):
        return self.write("sites.json", json.dumps({"sites": [
            {"site": "src/a.rs:1", "why": "w", "binary": "m", "modules": ["a"]},
        ]}))

    def test_select_writes_its_files(self):
        self.assertEqual(self.select(), 0)
        selected = json.loads((self.out / "selection.json").read_text())
        self.assertEqual(selected["commit"], head(self.repository))
        self.assertEqual([e["key"] for e in selected["lists"]["aim"]["excluded"]], ["m a"])
        # b: its win.rs line is covered by the kept core, so the floor takes it too?
        # No: the cause `c` keeps a failing test only while a or b stays.
        self.assertEqual([e["key"] for e in selected["lists"]["floor"]["excluded"]], ["m a"])
        text = (self.out / "selection.md").read_text()
        self.assertIn("m a", text)
        self.assertIn("The aim list", text)

    def test_select_refuses_a_restoration_of_a_group_the_list_keeps(self):
        self.write("out/restored.json", json.dumps({"restored": [{"list": "aim", "key": "m b", "reason": "x"}]}))
        with self.assertRaises(measure.InputError) as caught:
            self.select()
        self.assertIn("m b", str(caught.exception))

    def test_select_refuses_a_site_that_matches_no_test_of_the_run(self):
        sites = self.write("stale-sites.json", json.dumps({"sites": [
            {"site": "src/x.rs:1", "why": "w", "modules": ["repository::remote::sync_tests"]},
        ]}))
        with self.assertRaises(measure.InputError) as caught:
            self.run_command(
                "select", "--out", str(self.out), "--causes", str(self.table()), "--sites", str(sites),
            )
        self.assertIn("src/x.rs:1", str(caught.exception))

    def test_select_refuses_other_sources(self):
        (self.repository / "src" / "lib.rs").write_text("pub fn a() { 1; }\n")
        with self.assertRaises(measure.InputError):
            self.select()

    def test_check_keeps_every_platform_region_and_writes_the_filter(self):
        # With no cause the floor takes b as well (core covers its win.rs line),
        # but b's profile holds the only covered win.rs region: the check
        # restores b, and writes the filter of a alone.
        self.write("causes.json", json.dumps({"causes": [
            {"id": "c", "platform": "windows", "title": "t", "evidence": "e",
             "tests": [{"binary": "m", "name": "core::t"}]},
        ]}))
        self.run_command(
            "select", "--out", str(self.out), "--aim", "95", "--floor", "40",
            "--causes", str(self.dir / "causes.json"), "--sites", str(self.sites()),
        )
        selected = json.loads((self.out / "selection.json").read_text())
        self.assertEqual([e["key"] for e in selected["lists"]["floor"]["excluded"]], ["m a", "m b"])
        status = self.run_command(
            "check", "--out", str(self.out), "--list", "floor", "--causes", str(self.dir / "causes.json"),
        )
        self.assertEqual(status, 0)
        result = json.loads((self.out / "check-floor.json").read_text())
        self.assertEqual(result["excluded"], ["m a"])
        self.assertEqual([r["key"] for r in result["restored_by_check"]], ["m b"])
        self.assertEqual((result["kept_regions"], result["suite_regions"]), (5, 5))
        self.assertTrue(result["aim_reached"])
        data = tomllib.loads((self.out / "default-filter-floor.toml").read_text())
        [override] = data["profile"]["regression"]["overrides"]
        self.assertEqual(override["platform"], 'cfg(any(windows, target_os = "macos"))')
        self.assertEqual(override["default-filter"], "not (\n  binary_id(=m) & test(/^a::[^:]+$/)\n)\n")
        self.assertIn("m b", (self.out / "check-floor.md").read_text())
        self.assertEqual(
            (self.out / "default-filter-floor.toml").read_text().count("#   m a  "), 1
        )
        # The header names the inputs' reference run (run.json predates the field).
        self.assertIn("\n# 50615081947:\n", (self.out / "default-filter-floor.toml").read_text())

    def test_check_names_the_run_json_reference_run_and_refuses_inputs_without_one(self):
        check = self.check_floor()
        run = json.loads((self.out / "run.json").read_text())
        run["reference_run"] = "777"
        (self.out / "run.json").write_text(json.dumps(run))
        check()
        self.assertIn("\n# 777:\n", (self.out / "default-filter-floor.toml").read_text())
        del run["reference_run"]
        (self.out / "run.json").write_text(json.dumps(run))
        (self.inputs / "reference" / "RUN").unlink()
        (self.out / "default-filter-floor.toml").unlink()
        with self.assertRaises(measure.InputError) as caught:
            check()
        self.assertIn("reference/RUN", str(caught.exception))
        self.assertFalse((self.out / "default-filter-floor.toml").exists())

    def check_floor(self):
        self.write("causes.json", json.dumps({"causes": [
            {"id": "c", "platform": "windows", "title": "t", "evidence": "e",
             "tests": [{"binary": "m", "name": "core::t"}]},
        ]}))
        self.run_command(
            "select", "--out", str(self.out), "--aim", "95", "--floor", "40",
            "--causes", str(self.dir / "causes.json"), "--sites", str(self.sites()),
        )
        return lambda: self.run_command(
            "check", "--out", str(self.out), "--list", "floor", "--causes", str(self.dir / "causes.json"),
        )

    def test_check_names_the_platform_regions_it_keeps(self):
        # M-3.
        check = self.check_floor()
        check()
        result = json.loads((self.out / "check-floor.json").read_text())
        self.assertEqual(result["platform_regions"], {"suite": 1, "kept": 1})
        self.assertIn("platform files: 1 of 1", (self.out / "check-floor.md").read_text())

    def group_export_calls(self, key):
        log = self.dir / "cov-calls.log"
        if not log.is_file():
            return 0
        wanted = str(self.out / "merged" / f"{group.directory_name(key)}.profdata")
        return log.read_text().splitlines().count(wanted)

    def test_a_groups_platform_regions_are_exported_once_and_cached(self):
        check = self.check_floor()
        check()
        self.assertEqual(self.group_export_calls("m b"), 1)
        cache = self.out / "export" / f"{group.directory_name('m b')}.platform-regions.json"
        self.assertEqual(json.loads(cache.read_text())["regions"], [[WIN, 1, 1, 1, 5]])
        check()
        self.assertEqual(self.group_export_calls("m b"), 1)
        # Only a group the list excludes and a lost region needs is exported.
        self.assertEqual(self.group_export_calls("m a"), 0)

    def test_a_cache_of_another_profile_is_exported_again(self):
        check = self.check_floor()
        check()
        profile = self.out / "merged" / f"{group.directory_name('m b')}.profdata"
        profile.write_text("r3 r4 W r1")
        check()
        self.assertEqual(self.group_export_calls("m b"), 2)

    def test_a_kept_group_with_a_profile_but_no_merged_profile_is_refused(self):
        # M-1.
        check = self.check_floor()
        (self.out / "merged" / f"{group.directory_name('m *small')}.profdata").unlink()
        with self.assertRaises(measure.InputError) as caught:
            check()
        self.assertIn("m *small", str(caught.exception))

    def test_a_missing_instrumented_cli_is_refused(self):
        # M-1.
        check = self.check_floor()
        self.cli.unlink()
        with self.assertRaises(measure.InputError) as caught:
            check()
        self.assertIn("manyhands-cli", str(caught.exception))

    def test_the_clauses_are_verified_before_any_measurement(self):
        # M-2.
        check = self.check_floor()
        with mock.patch.object(measure.Measurement, "clauses", side_effect=measure.InputError("bad clause")), \
                mock.patch.object(selection, "run_check", side_effect=AssertionError("measured first")):
            with self.assertRaises(measure.InputError) as caught:
                check()
        self.assertEqual(str(caught.exception), "bad clause")

    def test_a_suite_region_count_that_differs_from_the_summary_is_refused(self):
        # M-4.
        check = self.check_floor()
        summary = json.loads((self.out / "summary.json").read_text())
        summary["suite"]["regions"]["covered"] = 6
        self.write("out/summary.json", json.dumps(summary))
        with self.assertRaises(measure.InputError) as caught:
            check()
        self.assertIn("6", str(caught.exception))

    def test_a_region_that_cannot_be_kept_is_recorded_before_the_check_fails(self):
        # M-5: the whole suite has a platform region that no group's profile holds.
        check = self.check_floor()
        name = group.directory_name(group.binary_key("m"))
        raw = json.loads((self.out / "export" / f"{name}.raw.json").read_text())
        raw["regions"][WIN].append([99, 1, 99, 5, 1])
        self.write(f"out/export/{name}.raw.json", json.dumps(raw))
        summary = json.loads((self.out / "summary.json").read_text())
        summary["suite"]["regions"]["covered"] = 6
        self.write("out/summary.json", json.dumps(summary))
        with self.assertRaises(measure.InputError):
            check()
        text = (self.out / "check-floor.md").read_text()
        self.assertIn("could not be settled", text)
        self.assertIn("src/win.rs", text)
        self.assertFalse((self.out / "default-filter-floor.toml").exists())

    def test_check_applies_the_review_first_and_refuses_a_stale_selection(self):
        self.select()
        self.write("out/restored.json", json.dumps({"restored": [{"list": "aim", "key": "m a", "reason": "paths"}]}))
        with self.assertRaises(measure.InputError):
            # Nothing is left excluded: there is no filter to write.
            self.run_command("check", "--out", str(self.out), "--list", "aim", "--causes", str(self.table()))
        selected = json.loads((self.out / "selection.json").read_text())
        selected["commit"] = "0" * 40
        self.write("out/selection.json", json.dumps(selected))
        (self.out / "restored.json").unlink()
        with self.assertRaises(measure.InputError) as caught:
            self.run_command("check", "--out", str(self.out), "--list", "aim", "--causes", str(self.table()))
        self.assertIn("select again", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
