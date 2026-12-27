#!/bin/sh
# nextest's target runner for the coverage measurement (Wave 08 Cycle 05,
# design Part C). measure.py run sets it as CARGO_TARGET_<TRIPLE>_RUNNER;
# nextest calls it with the test binary and its arguments in the list phase
# and for each test.
#
# With MANYHANDS_COVERAGE_GROUPS set:
#   in a test process (NEXTEST_TEST_NAME set), LLVM_PROFILE_FILE names one
#   pooled profile of the test's group, <groups>/<group directory>/%1m.profraw
#   (the group directory also gets `binary`, the test binary's path, and
#   `key`, the group's key); in the list phase it names <groups>/../list/,
#   so those profiles stay out of the report.
# Without it the command runs unchanged. Either way the command is exec'd, so
# its exit status is the runner's.
#
# MANYHANDS_COVERAGE_PYTHON names the interpreter (default python3).

if [ -n "${MANYHANDS_COVERAGE_GROUPS:-}" ]; then
    groups=$MANYHANDS_COVERAGE_GROUPS
    if [ -n "${NEXTEST_TEST_NAME:-}" ] && [ -n "${NEXTEST_BINARY_ID:-}" ]; then
        here=$(cd "$(dirname "$0")" && pwd)
        python=${MANYHANDS_COVERAGE_PYTHON:-python3}
        directory=$("$python" -B "$here/group.py" "$NEXTEST_BINARY_ID" "$NEXTEST_TEST_NAME" 2>/dev/null) || directory=
        if [ -n "$directory" ]; then
            target=$groups/$directory
            mkdir -p "$target"
            # Written whole and moved into place: tests of one group run side by
            # side and write the same text.
            if [ ! -f "$target/binary" ]; then
                printf '%s\n' "$1" >"$target/binary.$$" && mv -f "$target/binary.$$" "$target/binary"
            fi
            if [ ! -f "$target/key" ]; then
                "$python" -B "$here/group.py" --key "$NEXTEST_BINARY_ID" "$NEXTEST_TEST_NAME" >"$target/key.$$" 2>/dev/null &&
                    mv -f "$target/key.$$" "$target/key"
            fi
        else
            # No group could be named: keep the profile, away from the groups.
            target=$(dirname "$groups")/unfiled
        fi
        LLVM_PROFILE_FILE=$target/%1m.profraw
    else
        LLVM_PROFILE_FILE=$(dirname "$groups")/list/%1m.profraw
    fi
    export LLVM_PROFILE_FILE
fi

exec "$@"
