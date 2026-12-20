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
