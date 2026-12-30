"""Product code, test code and platform files (Wave 08 Cycle 05, design
Conventions and R-6, R-20).

measure.py imports this module. Everything here is textual, as the scan at
src/repository/path_identity_tests.rs reads sources, and errs toward product
code and toward platform files:

- `is_product_path`: a path under src/ with no component `tests` or
  `test_support`, none ending `_tests` (a file's stem counts: `tests.rs`,
  `foo_tests.rs`, `test_support.rs`).
- `analyse(root)`: the product files of a repository (the path rule, minus the
  files that a `mod <name>;` declaration under a `cfg` predicate requiring
  `test` brings in, and the modules those declare), the line spans of the
  `#[cfg(test)]` items inside them (`test_spans`) and the platform files.
- A platform file is a product file whose product code (test items blanked)
  holds a `cfg(...)`, `cfg_attr(...)` or `cfg!(...)` that names `windows`,
  `unix`, `target_os` or `target_family`, or that a `mod` declaration under
  such a `cfg` brings in (with the modules that file declares). A gate in the
  file's test code does not count (R-20).
- `is_test_function(name)`: whether a function, as the coverage export names
  it, sits in a module `tests`, `test_support` or ending `_tests`. The name
  may be demangled, legacy-mangled (`_ZN...E`) or v0-mangled (`_R...`); only
  the function's path counts, not its generic arguments, and not the
  function's own name (U-6).
"""

import re
from bisect import bisect_right
from dataclasses import dataclass, field
from pathlib import Path

PLATFORM_WORDS = re.compile(r"\b(windows|unix|target_os|target_family)\b")


def is_test_component(component):
    return component in ("tests", "test_support") or component.endswith("_tests")


def is_product_path(path):
    """Whether a repository-relative, `/`-separated path passes the path rule
    of product code."""
    parts = path.split("/")
    if parts[0] != "src" or not path.endswith(".rs"):
        return False
    for index, part in enumerate(parts[1:], 1):
        if index == len(parts) - 1:
            part = part[: -len(".rs")]
        if is_test_component(part):
            return False
    return True


# ---------------------------------------------------------------------------
# Source text: blanking and `cfg` attributes (a port of the scan at
# src/repository/path_identity_tests.rs)


def blank_source(text, strings):
    """`text` with comments (and, with `strings`, string and character
    literals) replaced by spaces, keeping every newline and the length."""
    out = list(text)
    length = len(text)

    def blank_text(start, end):
        for index in range(start, end):
            if out[index] != "\n":
                out[index] = " "

    def blank(start, end):
        if strings:
            blank_text(start, end)

    def ident(character):
        return (character.isascii() and character.isalnum()) or character == "_"

    at = 0
    while at < length:
        character = text[at]
        if text.startswith("//", at):
            end = text.find("\n", at)
            end = length if end < 0 else end
            blank_text(at, end)
            at = end
        elif text.startswith("/*", at):
            depth = 0
            end = at
            while end < length:
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                    if depth == 0:
                        break
                else:
                    end += 1
            blank_text(at, end)
            at = end
        elif character == "r" and (at == 0 or not ident(text[at - 1]) or (
            text[at - 1] == "b" and (at == 1 or not ident(text[at - 2]))
        )) and _raw_string_hashes(text, at + 1) is not None:
            hashes = _raw_string_hashes(text, at + 1)
            closing = '"' + "#" * hashes
            start = at + 2 + hashes
            found = text.find(closing, start)
            end = length if found < 0 else found + len(closing)
            blank(at, end)
            at = end
        elif character == '"':
            end = at + 1
            while end < length and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            end = min(end + 1, length)
            blank(at, end)
            at = end
        elif character == "'":
            # A character literal, not a lifetime: `'\...'` or one character
            # and a closing quote.
            literal_end = None
            if at + 1 < length and text[at + 1] == "\\":
                found = text.find("'", at + 2)
                literal_end = None if found < 0 else found + 1
            elif at + 2 < length and text[at + 2] == "'" and text[at + 1] != "'":
                literal_end = at + 3
            if literal_end is None:
                at += 1
            else:
                blank(at, literal_end)
                at = literal_end
        else:
            at += 1
    return "".join(out)


def _raw_string_hashes(text, at):
    """The number of `#` after an `r` at `at - 1` when a raw string follows."""
    hashes = 0
    while at + hashes < len(text) and text[at + hashes] == "#":
        hashes += 1
    if at + hashes < len(text) and text[at + hashes] == '"':
        return hashes
    return None


def requires_test(predicate):
    """Whether a `cfg` predicate holds only in a test build: `test`,
    `all(..)` with such a part, `any(..)` of only such parts. `not(..)` and
    every other predicate do not."""

    def skip(at):
        while at < len(predicate) and predicate[at].isspace():
            at += 1
        return at

    def parse(at):
        at = skip(at)
        start = at
        while at < len(predicate) and (predicate[at].isalnum() or predicate[at] == "_"):
            at += 1
        name = predicate[start:at]
        at = skip(at)
        if at < len(predicate) and predicate[at] == "(":
            at += 1
            parts = []
            while True:
                at = skip(at)
                if at >= len(predicate):
                    break
                if predicate[at] == ")":
                    at += 1
                    break
                if predicate[at] == ",":
                    at += 1
                    continue
                before = at
                value, at = parse(at)
                parts.append(value)
                if at == before:
                    at += 1
            if name == "all":
                return any(parts), at
            if name == "any":
                return bool(parts) and all(parts), at
            return False, at
        if at < len(predicate) and predicate[at] == "=":
            at = skip(at + 1)
            if at < len(predicate) and predicate[at] == '"':
                at += 1
                while at < len(predicate) and predicate[at] != '"':
                    at += 2 if predicate[at] == "\\" else 1
                at += 1
            return False, at
        return name == "test", at

    return parse(0)[0]


_ATTRIBUTE = re.compile(r"#\s*(!?)\s*\[\s*(cfg_attr|cfg)\s*\(")
_CFG_MACRO = re.compile(r"\bcfg\s*!\s*\(")


def _balanced(text, start):
    """The end (just past the closing parenthesis) of the parentheses that
    open just before `start`, or None."""
    depth = 1
    at = start
    while at < len(text) and depth > 0:
        character = text[at]
        if character == '"':
            at += 1
            while at < len(text) and text[at] != '"':
                at += 2 if text[at] == "\\" else 1
        elif character == "(":
            depth += 1
        elif character == ")":
            depth -= 1
        at += 1
    return at if depth == 0 else None


def cfg_attributes(text):
    """Every `#[cfg(..)]`, `#[cfg_attr(..)]` and `#![..]` form in `text` as
    `(start, end, name, predicate, inner)`: the span of the attribute (with
    its closing `]`), `cfg` or `cfg_attr`, the text between the parentheses
    and whether it is an inner attribute."""
    found = []
    for match in _ATTRIBUTE.finditer(text):
        end = _balanced(text, match.end())
        if end is None:
            continue
        rest = text[end:]
        trimmed = rest.lstrip()
        if not trimmed.startswith("]"):
            continue
        close = end + (len(rest) - len(trimmed)) + 1
        found.append(
            (match.start(), close, match.group(2), text[match.end() : end - 1], bool(match.group(1)))
        )
    return found


def test_cfg_attributes(text):
    """The spans `(start, end)` of the outer `#[cfg(..)]` attributes whose
    predicate holds only in a test build."""
    return [
        (start, end)
        for start, end, name, predicate, inner in cfg_attributes(text)
        if name == "cfg" and not inner and requires_test(predicate)
    ]


_ITEM = re.compile(
    r"^\s*(?:pub\s*(?:\([^)]*\)\s*)?)?"
    r"(?:fn|mod|impl|struct|enum|trait|use|const|static|type|unsafe|async|extern|union|macro_rules|macro)\b"
)


def guarded_item_end(blanked, at):
    """Where the item or member a `#[cfg(test)]` guards ends, starting after
    its attributes. An item ends at its first top-level `;` or after its first
    `{..}`; anything else is a member of an enclosing container (a field, a
    variant, a statement) and ends after its top-level `,` or `;`, after a
    block that ends it, or where the container closes."""
    item = _ITEM.match(blanked[at:]) is not None
    nesting = 0
    end = at
    length = len(blanked)
    while end < length:
        character = blanked[end]
        if character in "([":
            nesting += 1
        elif character == "{" and item and nesting == 0:
            depth = 0
            while end < length:
                if blanked[end] == "{":
                    depth += 1
                elif blanked[end] == "}":
                    depth -= 1
                    if depth == 0:
                        return end + 1
                end += 1
            return length
        elif character == "{":
            nesting += 1
        elif character in ")]}":
            nesting -= 1
            if nesting < 0:
                return end
            if not item and nesting == 0 and character == "}":
                rest = blanked[end + 1 :].lstrip()
                if rest.startswith((",", ";")):
                    return end + 1 + (len(blanked) - end - 1 - len(rest)) + 1
                return end + 1
        elif character == ";" and nesting == 0:
            return end + 1
        elif character == "," and nesting == 0 and not item:
            return end + 1
        end += 1
    return length


def test_item_ranges(blanked):
    """The character ranges `(start, end)` of every item a `#[cfg(test)]`
    attribute guards, from the attribute to the item's end."""
    ranges = []
    for start, marker_end in test_cfg_attributes(blanked):
        at = marker_end
        # Further attributes on the same item.
        while True:
            rest = blanked[at:]
            trimmed = rest.lstrip()
            if not trimmed.startswith("#["):
                break
            begin = at + (len(rest) - len(trimmed))
            depth = 0
            end = begin
            while end < len(blanked):
                if blanked[end] == "[":
                    depth += 1
                elif blanked[end] == "]":
                    depth -= 1
                    if depth == 0:
                        end += 1
                        break
                end += 1
            at = end
        ranges.append((start, min(guarded_item_end(blanked, at), len(blanked))))
    return ranges


def blank_ranges(text, ranges):
    out = list(text)
    for start, end in ranges:
        for index in range(start, end):
            if out[index] != "\n":
                out[index] = " "
    return "".join(out)


_MODULE = re.compile(
    r"\A((?:\s*#\s*\[[^\]]*\])*)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"
)
_ANY_MODULE = re.compile(
    r"((?:#\s*\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"
)
_PATH_ATTRIBUTE = re.compile(r'path\s*=\s*"([^"]*)"')


@dataclass
class Analysis:
    """What `analyse` found, as repository-relative `/`-separated paths."""

    product_files: list = field(default_factory=list)
    platform_files: set = field(default_factory=set)
    test_only_files: set = field(default_factory=set)
    # Product file -> the 1-based, inclusive line spans of its `#[cfg(test)]`
    # items.
    test_spans: dict = field(default_factory=dict)


def analyse(root):
    """Reads every `.rs` file under `root`/src and classifies them."""
    root = Path(root)
    files = sorted(
        path.relative_to(root).as_posix() for path in (root / "src").rglob("*.rs")
    )
    existing = set(files)
    plain = {}
    literal = {}
    for file in files:
        text = (root / file).read_text(encoding="utf-8", errors="replace")
        plain[file] = blank_source(text, False)
        literal[file] = blank_source(text, True)

    def resolve(origin, attributes, name):
        directory = origin.rsplit("/", 1)[0] if "/" in origin else ""
        path = _PATH_ATTRIBUTE.search(attributes)
        if path:
            return _normalize(f"{directory}/{path.group(1)}" if directory else path.group(1))
        stem = origin.rsplit("/", 1)[-1][: -len(".rs")]
        base = directory if stem in ("mod", "lib", "main") else f"{directory}/{stem}"
        for candidate in (f"{base}/{name}.rs", f"{base}/{name}/mod.rs"):
            if candidate in existing:
                return candidate
        return None

    def declared_below(start_files, seen):
        """`start_files` and, through any `mod x;` declaration in them, the
        files those declare."""
        queue = list(start_files)
        while queue:
            file = queue.pop()
            for match in _ANY_MODULE.finditer(plain.get(file, "")):
                target = resolve(file, match.group(1), match.group(2))
                if target is not None and target not in seen:
                    seen.add(target)
                    queue.append(target)
        return seen

    # Files that `#[cfg(test)] mod x;` brings in, and what those declare.
    first = set()
    for file in files:
        for _, attribute_end in test_cfg_attributes(plain[file]):
            found = _MODULE.match(plain[file][attribute_end:])
            if found:
                target = resolve(file, found.group(1), found.group(2))
                if target is not None:
                    first.add(target)
    test_only = declared_below(first, set(first))

    # A file that code outside tests also declares is not test-only (a Windows
    # module declared under cfg(test) by its parent and plainly by a sibling):
    # un-exclude it, and what it declares, until nothing changes.
    def declared_outside_tests(file):
        ranges = test_item_ranges(literal[file])
        text = blank_ranges(plain[file], ranges)
        targets = set()
        for match in _ANY_MODULE.finditer(text):
            target = resolve(file, match.group(1), match.group(2))
            if target is not None:
                targets.add(target)
        return targets

    changed = True
    while changed:
        changed = False
        for file in files:
            if file in test_only or not is_product_path(file):
                continue
            for target in declared_outside_tests(file):
                if target in test_only:
                    test_only.discard(target)
                    changed = True

    analysis = Analysis(test_only_files=test_only)
    candidates = [
        file for file in files if is_product_path(file) and file not in test_only
    ]
    analysis.product_files = candidates
    product_set = set(candidates)

    platform_roots = set()
    for file in candidates:
        ranges = test_item_ranges(literal[file])
        if ranges:
            starts = _line_starts(plain[file])
            analysis.test_spans[file] = [
                (_line_of(starts, start), _line_of(starts, max(start, end - 1)))
                for start, end in ranges
            ]
        # Gates are read where string contents are blanked (a `"cfg!(unix)"`
        # literal is not one); declarations where `#[path = ".."]` is readable.
        gates = blank_ranges(literal[file], ranges)
        declarations = blank_ranges(plain[file], ranges)
        gated = False
        for start, end, name, predicate, _ in cfg_attributes(gates):
            if _is_platform(predicate):
                gated = True
                if name == "cfg":
                    found = _MODULE.match(declarations[end:])
                    if found:
                        target = resolve(file, found.group(1), found.group(2))
                        if target is not None:
                            platform_roots.add(target)
        if not gated:
            for macro in _CFG_MACRO.finditer(gates):
                close = _balanced(gates, macro.end())
                if close is not None and _is_platform(gates[macro.end() : close - 1]):
                    gated = True
                    break
        if gated:
            analysis.platform_files.add(file)
    below = declared_below(platform_roots, set(platform_roots))
    analysis.platform_files |= {file for file in below if file in product_set}
    return analysis


def _is_platform(predicate):
    return PLATFORM_WORDS.search(predicate) is not None


def _normalize(path):
    parts = []
    for part in path.split("/"):
        if part == "..":
            if parts:
                parts.pop()
        elif part not in ("", "."):
            parts.append(part)
    return "/".join(parts)


def _line_starts(text):
    starts = [0]
    for index, character in enumerate(text):
        if character == "\n":
            starts.append(index + 1)
    return starts


def _line_of(starts, offset):
    return bisect_right(starts, offset)


# ---------------------------------------------------------------------------
# Function names in the coverage export (design U-6)

_FILE_PREFIX = re.compile(r"^[^:]*\.rs:")
_CLOSURE = re.compile(r"^\{\{?[a-z_]+(#\d+|:.*)?\}\}?$")
_LEGACY_HASH = re.compile(r"^h[0-9a-f]{16}$")
_LEGACY_ESCAPE = re.compile(r"\$(SP|BP|RF|LT|GT|LP|RP|C|u[0-9a-f]+)\$")
_LEGACY_SIMPLE = {
    "SP": "@",
    "BP": "*",
    "RF": "&",
    "LT": "<",
    "GT": ">",
    "LP": "(",
    "RP": ")",
    "C": ",",
}


def is_test_function(name):
    """Whether the function sits in a test module (see the module docstring)."""
    return any(is_test_component(module) for module in function_modules(name))


def function_modules(name):
    """The module components of a function's path, from a demangled,
    legacy-mangled or v0-mangled name; none if it cannot be read."""
    name = _FILE_PREFIX.sub("", name, count=1)
    if name.startswith("_ZN"):
        components, named = _legacy_components(name), True
    elif name.startswith("_R"):
        components, named = _v0_components(name)
    else:
        components, named = _split_path(name), True
    return _modules_of(components, named)


def _modules_of(components, named):
    components = [component for component in components if component]
    # Closures and generic arguments follow the function's name.
    while components and (
        _CLOSURE.match(components[-1])
        or (components[-1].startswith("<") and len(components) > 1)
    ):
        components.pop()
    if named and components:
        components.pop()
    modules = []
    for component in components:
        if component.startswith("<"):
            modules.extend(_type_modules(component))
        else:
            modules.append(component)
    return modules


def _split_path(text):
    """The `::`-separated components of a demangled path, not splitting
    inside `<..>`."""
    components = []
    depth = 0
    start = 0
    at = 0
    while at < len(text):
        character = text[at]
        if character == "<":
            depth += 1
        elif character == ">" and (at == 0 or text[at - 1] != "-"):
            depth -= 1
        elif depth == 0 and text.startswith("::", at):
            components.append(text[start:at])
            at += 2
            start = at
            continue
        at += 1
    components.append(text[start:])
    return components


def _strip_generics(text):
    out = []
    depth = 0
    for index, character in enumerate(text):
        if character == "<":
            depth += 1
        elif character == ">" and (index == 0 or text[index - 1] != "-"):
            depth -= 1
        elif depth == 0:
            out.append(character)
    return "".join(out)


def _top_level_find(text, needle, last=False):
    depth = 0
    found = -1
    for index, character in enumerate(text):
        if character == "<":
            depth += 1
        elif character == ">" and (index == 0 or text[index - 1] != "-"):
            depth -= 1
        elif depth == 0 and text.startswith(needle, index):
            found = index
            if not last:
                return found
    return found


def _type_modules(component):
    """The module components of the self type of a `<A as B>`, `<impl B for
    A>` or `<A>` component."""
    inner = component[1:-1] if component.endswith(">") else component[1:]
    at = _top_level_find(inner, " as ")
    if at >= 0:
        inner = inner[:at]
    elif inner.startswith("impl "):
        at = _top_level_find(inner, " for ", last=True)
        inner = inner[at + len(" for ") :] if at >= 0 else inner[len("impl ") :]
    inner = inner.strip().lstrip("&").strip()
    for prefix in ("mut ", "dyn "):
        if inner.startswith(prefix):
            inner = inner[len(prefix) :]
    if inner.startswith("<"):
        return _type_modules(inner)
    parts = [part for part in _split_path(_strip_generics(inner)) if part]
    return parts[:-1]


def _unescape_legacy(identifier):
    if identifier.startswith("_$"):
        identifier = identifier[1:]
    identifier = identifier.replace("..", "::")

    def replace(match):
        code = match.group(1)
        if code in _LEGACY_SIMPLE:
            return _LEGACY_SIMPLE[code]
        return chr(int(code[1:], 16))

    return _LEGACY_ESCAPE.sub(replace, identifier)


def _legacy_components(name):
    """The path of a legacy-mangled name, `_ZN<len><ident>...E`, without its
    trailing hash."""
    at = len("_ZN")
    components = []
    while at < len(name) and name[at].isdigit():
        end = at
        while end < len(name) and name[end].isdigit():
            end += 1
        length = int(name[at:end])
        components.append(_unescape_legacy(name[end : end + length]))
        at = end + length
    if components and _LEGACY_HASH.match(components[-1]):
        components.pop()
    return components


def _v0_components(name):
    """`(components, named)` of a v0-mangled name's path: `named` says
    whether the last component is the function's own name (it is not for an
    inherent or trait method, where the path is the impl's module)."""
    text = name[len("_R") :]
    at = 0
    while at < len(text) and text[at].isdigit():
        at += 1
    components, named, _ = _v0_path(text, at)
    return components, named


def _v0_disambiguator(text, at):
    if at < len(text) and text[at] == "s":
        end = at + 1
        while end < len(text) and text[end].isalnum():
            end += 1
        if end < len(text) and text[end] == "_":
            return end + 1
    return at


def _v0_identifier(text, at):
    """`(identifier, next index)`, or `(None, at)`."""
    start = at
    if at < len(text) and text[at] == "u":
        at += 1
    end = at
    while end < len(text) and text[end].isdigit():
        end += 1
    if end == at:
        return None, start
    length = int(text[at:end])
    if end < len(text) and text[end] == "_":
        end += 1
    return text[end : end + length], end + length


def _v0_path(text, at):
    """`(components, named, next index)` of the path at `at`, stopping before
    any generic arguments."""
    if at >= len(text):
        return [], False, at
    tag = text[at]
    if tag == "C":
        identifier, end = _v0_identifier(text, _v0_disambiguator(text, at + 1))
        return ([identifier] if identifier is not None else []), identifier is not None, end
    if tag == "N":
        inner, named, end = _v0_path(text, at + 2)
        if not named:
            return inner, False, end
        identifier, end = _v0_identifier(text, _v0_disambiguator(text, end))
        if identifier is None:
            return inner, False, end
        return inner + [identifier], True, end
    if tag == "I":
        return _v0_path(text, at + 1)
    if tag in "MX":
        inner, _, end = _v0_path(text, _v0_disambiguator(text, at + 1))
        return inner, False, end
    return [], False, at
