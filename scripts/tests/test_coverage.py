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

REPOSITORY = Path(__file__).resolve().parents[2]
COVERAGE = REPOSITORY / "scripts" / "coverage"
sys.path.insert(0, str(COVERAGE))

import group  # noqa: E402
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


if __name__ == "__main__":
    unittest.main()
