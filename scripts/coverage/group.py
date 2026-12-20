#!/usr/bin/env python3
"""The group of a test: the one function every coverage tool uses.

usage:
  group.py [--key] BINARY_ID TEST_NAME

Prints the filename-safe name of the directory that holds the test's group
(with --key, the group's key). The solo list is read from the file that the
variable MANYHANDS_COVERAGE_SOLO names, one `<binary id> <test name>` per
line; without the variable it is empty. runner.sh calls this once per test
process, so it imports the standard library's smallest parts only.

A group is defined by `group_key` (Wave 08 Cycle 05 design, Conventions):
  1. a test in the solo list (a test whose cost is at least 300 seconds) is a
     group of its own;
  2. a name with `::` belongs to its binary id and its name without the last
     segment: its test module;
  3. a name without `::` in one of the 11 SSH-harness targets belongs to its
     binary id and the name's first three `_`-separated words, or the whole
     name if it has fewer;
  4. any other name without `::` belongs to its binary id and its first two
     words, or the whole name if it has fewer.

A key is `<binary id> <text>`, or `<binary id> solo <test name>` for a solo
test (a space cannot occur in a module path or a word key). The kept group
that `measure.py report` makes of a binary's small groups has the key
`<binary id> *small`; `*` cannot occur in a Rust name.
"""

import hashlib
import os
import re
import sys

# The harness = false targets of Cargo.toml: each case runs in its own child
# process (a unit test checks the list against Cargo.toml).
SSH_TARGETS = (
    "manyhands::cli_remote",
    "manyhands::comment_publication",
    "manyhands::document_promotion",
    "manyhands::mutation_remote",
    "manyhands::remote_merge_recovery",
    "manyhands::remote_observation",
    "manyhands::remote_polling",
    "manyhands::remote_synchronization",
    "manyhands::ssh_fixture",
    "manyhands::ssh_transport",
    "manyhands::ticket_closure",
)
SSH_WORDS = 3
OTHER_WORDS = 2
SOLO_VARIABLE = "MANYHANDS_COVERAGE_SOLO"
SMALL_TEXT = "*small"
# A directory name keeps at most this much of the key, then a hash.
READABLE_LENGTH = 120
HASH_LENGTH = 12


class SoloError(Exception):
    """A solo list that cannot be read."""


def load_solo(path):
    """The solo list: a set of `(binary id, test name)`."""
    solo = set()
    try:
        with open(path, encoding="utf-8") as lines:
            for number, line in enumerate(lines, 1):
                parts = line.split()
                if not parts:
                    continue
                if len(parts) != 2:
                    raise SoloError(
                        f"{path}:{number}: expected `<binary id> <test name>`, got {line.strip()!r}"
                    )
                solo.add((parts[0], parts[1]))
    except OSError as error:
        raise SoloError(f"{path}: {error}") from None
    return frozenset(solo)


def _words(binary_id):
    return SSH_WORDS if binary_id in SSH_TARGETS else OTHER_WORDS


def group_kind(binary_id, test_name, solo):
    """`solo`, `module`, `words` (the key is the first words of a name that
    has at least that many) or `short` (the key is the whole name)."""
    if (binary_id, test_name) in solo:
        return "solo"
    if "::" in test_name:
        return "module"
    if len(test_name.split("_")) >= _words(binary_id):
        return "words"
    return "short"


def group_key(binary_id, test_name, solo):
    """The key of the group the test belongs to."""
    kind = group_kind(binary_id, test_name, solo)
    if kind == "solo":
        return f"{binary_id} solo {test_name}"
    if kind == "module":
        return f"{binary_id} {test_name.rsplit('::', 1)[0]}"
    if kind == "words":
        return f"{binary_id} {'_'.join(test_name.split('_')[: _words(binary_id)])}"
    return f"{binary_id} {test_name}"


def small_key(binary_id):
    """The key of a binary's small groups, kept together."""
    return f"{binary_id} {SMALL_TEXT}"


def binary_key(binary_id):
    """The key that names a binary's merged profile in the report."""
    return f"{binary_id} *all"


def split_key(key):
    """`(binary id, kind, text)` of a key; kind is `solo`, `small` or `group`."""
    binary_id, rest = key.split(" ", 1)
    if rest == SMALL_TEXT:
        return binary_id, "small", rest
    if rest.startswith("solo "):
        return binary_id, "solo", rest[len("solo ") :]
    return binary_id, "group", rest


def directory_name(key):
    """A name for the group's directory: filename-safe on every platform, at
    most 133 characters, and distinct for distinct keys (a hash of the key
    ends it)."""
    readable = re.sub(r"[^A-Za-z0-9_.+-]+", "_", key).strip("._-+") or "group"
    digest = hashlib.sha256(key.encode("utf-8")).hexdigest()[:HASH_LENGTH]
    return f"{readable[:READABLE_LENGTH]}-{digest}"


def main(argv):
    arguments = list(argv)
    show_key = False
    if arguments and arguments[0] == "--key":
        show_key = True
        arguments.pop(0)
    if len(arguments) != 2:
        print("usage: group.py [--key] BINARY_ID TEST_NAME", file=sys.stderr)
        return 2
    binary_id, test_name = arguments
    solo = frozenset()
    path = os.environ.get(SOLO_VARIABLE)
    if path:
        try:
            solo = load_solo(path)
        except SoloError as error:
            print(f"group.py: {error}", file=sys.stderr)
            return 1
    key = group_key(binary_id, test_name, solo)
    print(key if show_key else directory_name(key))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
