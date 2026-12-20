"""Unit tests of scripts/coverage/ (Wave 08 Cycle 05, design Parts B and C).

Run: python3 -B -m unittest discover -s scripts/tests

They write small fixtures of their own and never read target/coverage/inputs/
or run an LLVM tool. The parts of the tools that call llvm-cov and
llvm-profdata, and cargo, are exercised by the design checkpoint's trial.
"""

import hashlib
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
                self.assertLessEqual(len(name), 160)

    def test_a_very_long_key_is_shortened_and_stays_distinct(self):
        long_one = "manyhands " + "::".join(["module_with_a_long_name"] * 30) + "::a"
        long_two = "manyhands " + "::".join(["module_with_a_long_name"] * 30) + "::b"
        first, second = group.directory_name(long_one), group.directory_name(long_two)
        self.assertNotEqual(first, second)
        self.assertLessEqual(len(first), 160)
        self.assertLessEqual(len(second), 160)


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
        tree(self.repository, {"src/a.rs": "fn a() {}\n", "docs/x.md": "x\n"})
        git(self.repository, "init", "-q")
        git(self.repository, "add", "-A")
        git(self.repository, "commit", "-q", "-m", "one")
        self.out = self.dir / "out"
        self.inputs = self.dir / "inputs"
        self.write("inputs/solo.txt", "m a::b::c\n")
        self.write_run()

    def write_run(self, **changes):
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
        with mock.patch.object(measure.subprocess, "run", fake_run), mock.patch.object(
            measure, "source_changes", lambda repository: ["src/a.rs"]
        ):
            with self.assertRaises(measure.InputError) as caught:
                measure.command_run(args)
        self.assertIn("uncommitted", str(caught.exception))
        self.assertEqual(calls, ["rustc", "rustc"])


if __name__ == "__main__":
    unittest.main()
