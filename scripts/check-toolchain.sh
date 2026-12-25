#!/bin/sh
# Fails when the Rust on PATH is not the one packaging/tool-versions.env pins,
# which the CI, Regression and Build workflows install and Devenv's lock must
# match. To move Rust, change the pin, devenv.lock and flake.lock together.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
pinned=$(sed -n 's/^RUST_VERSION=//p' "$root/packaging/tool-versions.env" | tr -d '\r')
actual=$(rustc --version | cut -d ' ' -f 2 | tr -d '\r')
if [ "$actual" != "$pinned" ]; then
  echo "rustc $actual is not the pinned $pinned (packaging/tool-versions.env)." >&2
  exit 1
fi
# Devenv's coverage tools (LLVM_COV) must be of the LLVM that built the Rust on
# PATH; the workflows have none and check nothing more.
if [ -n "${LLVM_COV:-}" ]; then
  rust_llvm=$(rustc -vV | sed -n 's/^LLVM version: //p' | tr -d '\r' | cut -d . -f 1)
  cov_llvm=$("$LLVM_COV" --version | sed -n 's/.*LLVM version \([0-9][0-9]*\)\..*/\1/p' | head -n 1)
  if [ -z "$rust_llvm" ]; then
    echo "no LLVM version in the output of rustc -vV, so llvm-cov (LLVM_COV=$LLVM_COV) cannot be compared." >&2
    exit 1
  fi
  if [ "$cov_llvm" != "$rust_llvm" ]; then
    echo "llvm-cov is LLVM ${cov_llvm:-unknown} but rustc is built with LLVM $rust_llvm (LLVM_COV=$LLVM_COV)." >&2
    exit 1
  fi
fi
