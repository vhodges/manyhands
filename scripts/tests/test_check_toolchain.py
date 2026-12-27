"""scripts/check-toolchain.sh's coverage-tool check, with stand-ins for rustc
and llvm-cov on PATH. Run: python3 -B -m unittest discover -s scripts/tests"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "check-toolchain.sh"


def pinned_rust():
    for line in (ROOT / "packaging" / "tool-versions.env").read_text().splitlines():
        if line.startswith("RUST_VERSION="):
            return line.split("=", 1)[1].strip()
    raise AssertionError("no RUST_VERSION")


class CheckToolchainTests(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.dir = Path(holder.name)

    def executable(self, name, text):
        path = self.dir / name
        path.write_text("#!/bin/sh\n" + text, encoding="utf-8")
        path.chmod(0o755)
        return path

    def run_script(self, rustc_llvm="22.1.2", cov_output="Ubuntu LLVM version 22.1.2\n", cov=True):
        """The script's exit status and stderr, with a rustc that reports
        `rustc_llvm` (None: no LLVM line) and an llvm-cov printing `cov_output`."""
        llvm_line = f'echo "LLVM version: {rustc_llvm}"' if rustc_llvm else ""
        self.executable("rustc", f"""
if [ "$1" = "--version" ]; then echo "rustc {pinned_rust()} (abc 2026-01-01)"; exit 0; fi
if [ "$1" = "-vV" ]; then echo "rustc {pinned_rust()}"; {llvm_line}; exit 0; fi
exit 1
""")
        environment = {
            "PATH": f"{self.dir}:{os.environ['PATH']}", "HOME": str(self.dir),
        }
        if cov:
            environment["LLVM_COV"] = str(self.executable("llvm-cov", f"printf '%s' '{cov_output}'"))
        done = subprocess.run(
            ["sh", str(SCRIPT)], env=environment, capture_output=True, text=True
        )
        return done.returncode, done.stderr

    def test_matching_versions_pass(self):
        self.assertEqual(self.run_script(), (0, ""))

    def test_no_llvm_cov_checks_nothing_more(self):
        self.assertEqual(self.run_script(cov=False), (0, ""))

    def test_different_majors_fail(self):
        status, error = self.run_script(rustc_llvm="21.1.8")
        self.assertEqual(status, 1)
        self.assertIn("LLVM 22", error)
        self.assertIn("LLVM 21", error)

    def test_a_rustc_that_reports_no_llvm_version_fails_rather_than_matching_an_unreadable_llvm_cov(self):
        status, error = self.run_script(rustc_llvm=None, cov_output="not a version\n")
        self.assertEqual(status, 1)
        self.assertIn("rustc -vV", error)

    def test_an_unreadable_llvm_cov_version_fails(self):
        status, error = self.run_script(cov_output="not a version\n")
        self.assertEqual(status, 1)
        self.assertIn("unknown", error)


if __name__ == "__main__":
    unittest.main()
