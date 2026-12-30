#!/usr/bin/env python3
"""Print the slowest tests of a nextest JUnit file.

usage: slowest-tests.py JUNIT_XML [N]

The regression profile writes target/nextest/regression/junit.xml, and the
Regression and Build workflows upload it as an artifact (AGENTS.md, "CI").
Prints the N slowest tests (default 25) as `seconds  binary  test`, then the
total time and the count.
"""

import sys
import xml.etree.ElementTree as ElementTree

USAGE = "usage: slowest-tests.py JUNIT_XML [N]"


def main(argv):
    if len(argv) not in (2, 3):
        print(USAGE, file=sys.stderr)
        return 2
    try:
        limit = int(argv[2]) if len(argv) == 3 else 25
    except ValueError:
        limit = 0
    if limit < 1:
        print(USAGE, file=sys.stderr)
        return 2
    cases = [
        (float(case.get("time") or 0), case.get("classname", ""), case.get("name", ""))
        for case in ElementTree.parse(argv[1]).getroot().iter("testcase")
    ]
    cases.sort(key=lambda case: case[0], reverse=True)
    for seconds, binary, name in cases[:limit]:
        print(f"{seconds:10.3f}  {binary}  {name}")
    total = sum(case[0] for case in cases)
    print(f"{total:10.3f}  in all, {len(cases)} tests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
