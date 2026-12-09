#!/usr/bin/env python3
"""Turns the upstream version-constraint test data into JSON fixtures (E12-04).

Reads composer/semver's PHPUnit data providers and node-semver's test fixtures **as text**:
nothing from either project is run. Literal values only (strings, numbers, booleans, arrays,
and Composer's `new Constraint(...)` objects); a row that holds anything else is skipped and
counted.

    python3 extract.py <composer/semver checkout> <node-semver checkout>

Pinned: composer/semver 3.6.0 (MIT) and node-semver v7.8.6 (ISC). Writes composer.json and
npm.json next to this script.
"""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


class Opaque(Exception):
    """A value that isn't a plain literal."""


def tokens(text):
    i, n = 0, len(text)
    out = []
    while i < n:
        c = text[i]
        if c.isspace():
            i += 1
        elif text.startswith("//", i) or c == "#":
            i = text.find("\n", i)
            i = n if i < 0 else i
        elif text.startswith("/*", i):
            i = text.find("*/", i) + 2
        elif c in "'\"`":
            j, buf = i + 1, []
            while text[j] != c:
                if text[j] == "\\":
                    nxt = text[j + 1]
                    if nxt == "u":
                        buf.append(chr(int(text[j + 2 : j + 6], 16)))
                        j += 6
                        continue
                    buf.append({"n": "\n", "t": "\t", "r": "\r", "v": "\v", "f": "\f", "\\": "\\", "'": "'", '"': '"', "`": "`"}.get(nxt, "\\" + nxt))
                    j += 2
                else:
                    buf.append(text[j])
                    j += 1
            out.append(("str" if c != "`" else "tpl", "".join(buf)))
            i = j + 1
        elif c.isdigit() or (c == "-" and i + 1 < n and text[i + 1].isdigit()):
            m = re.match(r"-?[0-9][0-9_.eE+-]*", text[i:])
            out.append(("num", m.group(0)))
            i += len(m.group(0))
        elif c.isalpha() or c in "_$\\":
            m = re.match(r"[A-Za-z0-9_$\\]+", text[i:])
            out.append(("id", m.group(0)))
            i += len(m.group(0))
        elif text.startswith("=>", i) or text.startswith("::", i) or text.startswith("...", i):
            out.append(("p", text[i : i + (3 if text[i] == "." else 2)]))
            i += 3 if text[i] == "." else 2
        elif c == "/" and out and out[-1][1] in ("[", ",", "("):
            j = i + 1
            while text[j] != "/":
                j += 2 if text[j] == "\\" else 1
            m = re.match(r"[a-z]*", text[j + 1 :])
            out.append(("re", text[i : j + 1 + len(m.group(0))]))
            i = j + 1 + len(m.group(0))
        else:
            out.append(("p", c))
            i += 1
    return out


class Parser:
    def __init__(self, toks):
        self.t, self.i = toks, 0

    def peek(self, k=0):
        return self.t[self.i + k] if self.i + k < len(self.t) else ("eof", "")

    def eat(self, v=None):
        tok = self.peek()
        if v is not None and tok[1] != v:
            raise Opaque(f"expected {v}, got {tok}")
        self.i += 1
        return tok

    def items(self, close):
        out, opaque = [], False
        while self.peek()[1] != close:
            start = self.i
            try:
                v = self.value()
                if self.peek()[1] == "=>":
                    self.eat()
                    v = self.value()
                out.append(v)
            except Opaque:
                opaque = True
                self.skip_to(close, start)
                out.append(Opaque)
            if self.peek()[1] == ",":
                self.eat()
        self.eat(close)
        return out

    def skip_to(self, close, start):
        """Skips to the next top-level comma or `close`."""
        self.i, depth = start, 0
        while True:
            k, v = self.peek()
            if k == "eof":
                return
            if v in "([{":
                depth += 1
            elif v in ")]}":
                if depth == 0:
                    return
                depth -= 1
            elif v == "," and depth == 0:
                return
            self.i += 1

    def value(self):
        k, v = self.eat()
        if k == "str":
            return v
        if k == "num":
            return float(v) if "." in v else int(v.replace("_", ""))
        if v == "[":
            return self.items("]")
        if v == "{":
            obj = {}
            while self.peek()[1] != "}":
                key = self.eat()[1]
                self.eat(":")
                obj[key] = self.value()
                if self.peek()[1] == ",":
                    self.eat()
            self.eat("}")
            return obj
        if k == "id":
            low = v.lower()
            if low in ("true", "false"):
                return low == "true"
            if low in ("null", "undefined"):
                return None
            if low == "array":
                self.eat("(")
                return self.items(")")
            if low == "new":
                cls = self.eat()[1].rsplit("\\", 1)[-1]
                self.eat("(")
                args = self.items(")")
                if any(a is Opaque for a in args):
                    raise Opaque(cls)
                if cls == "Constraint":
                    return {"c": args}
                if cls == "MultiConstraint":
                    return {"multi": args[0], "and": args[1] if len(args) > 1 else True}
                if cls == "MatchAllConstraint":
                    return {"all": True}
                if cls == "MatchNoneConstraint":
                    return {"none": True}
                raise Opaque(cls)
        raise Opaque(f"{k} {v}")


def provider(src, name):
    """The rows returned by `public static function <name>()`, or None for opaque ones."""
    m = re.search(r"function\s+" + name + r"\s*\(\)\s*\{(.*?)\n    \}", src, re.S)
    body = m.group(1)
    toks = tokens(body)
    p = Parser(toks)
    while p.peek()[1] != "return":
        p.eat()
    p.eat("return")
    k, v = p.eat()
    rows = p.items(")" if v.lower() == "array" and p.eat("(") else "]")
    return rows


def composer(root):
    vp = (root / "tests/VersionParserTest.php").read_text()
    st = (root / "tests/SemverTest.php").read_text()
    cp = (root / "tests/ComparatorTest.php").read_text()
    skipped = 0

    def rows(src, name):
        nonlocal skipped
        out = []
        for r in provider(src, name):
            if r is Opaque or (isinstance(r, list) and Opaque in r):
                skipped += 1
            else:
                out.append(r)
        return out

    constraints = []
    for name in ["simpleConstraints", "constraintProvider"]:
        for r in rows(vp, name):
            constraints.append({"input": r[0], "expected": r[1], "from": name})
    # (input, min, max): the test expects MultiConstraint([min, max]), or max alone.
    for name in ["wildcardConstraints", "tildeConstraints", "caretConstraints", "hyphenConstraints"]:
        for r in rows(vp, name):
            expected = {"multi": [r[1], r[2]], "and": True} if r[1] else r[2]
            constraints.append({"input": r[0], "expected": expected, "from": name})
    data = {
        "source": "composer/semver 3.6.0 (MIT): tests/VersionParserTest.php, SemverTest.php, ComparatorTest.php, read as text by extract.py",
        "normalize": [{"input": r[0], "normalized": r[1]} for r in rows(vp, "successfulNormalizedVersions")],
        "invalid_versions": [r[0] for r in rows(vp, "failingNormalizedVersions")],
        "constraints": constraints,
        "same_as_first": [r[0] for r in rows(vp, "multiConstraintProvider")],
        "invalid_constraints": [r[0] for r in rows(vp, "failingConstraints")],
        "satisfies": [{"version": r[0], "constraint": r[1], "result": True} for r in rows(st, "satisfiesProviderPositive")]
        + [{"version": r[0], "constraint": r[1], "result": False} for r in rows(st, "satisfiesProviderNegative")],
        "compare": [],
    }
    for name, op in [("greaterThanProvider", ">"), ("greaterThanOrEqualToProvider", ">="), ("lessThanProvider", "<"), ("lessThanOrEqualToProvider", "<="), ("equalToProvider", "=="), ("notEqualToProvider", "!=")]:
        for r in rows(cp, name):
            data["compare"].append({"a": r[0], "op": op, "b": r[1], "result": r[2]})
    data["skipped_rows"] = skipped
    return data


def default_options(row, at):
    """Whether a node-semver row runs in the default mode (no loose, no includePrerelease)."""
    if len(row) <= at:
        return True
    o = row[at]
    if o is None or o == {}:
        return True
    if isinstance(o, dict):
        return not any(o.get(k) for k in ("loose", "includePrerelease", "rtl"))
    return False


def npm_rows(root, name, var="module.exports"):
    src = (root / "test/fixtures" / name).read_text()
    start = src.index(var)
    toks = tokens(src[start:])
    p = Parser(toks)
    while p.peek()[1] != "[":
        p.eat()
    p.eat("[")
    return p.items("]")


def npm(root):
    skipped = 0

    def keep(rows, options_at):
        nonlocal skipped
        out = []
        for r in rows:
            if r is Opaque or not isinstance(r, list) or Opaque in r or not default_options(r, options_at):
                skipped += 1
            else:
                out.append(r)
        return out

    data = {
        "source": "node-semver v7.8.6 (ISC): test/fixtures/*.js, read as text by extract.py; rows with loose or includePrerelease options are left out",
        "range_include": [{"range": r[0], "version": r[1]} for r in keep(npm_rows(root, "range-include.js"), 2)],
        "range_exclude": [{"range": r[0], "version": r[1]} for r in keep(npm_rows(root, "range-exclude.js"), 2)],
        "range_parse": [{"range": r[0], "canonical": r[1]} for r in keep(npm_rows(root, "range-parse.js", "const ranges"), 2)],
        "comparisons": [{"greater": r[0], "lesser": r[1]} for r in keep(npm_rows(root, "comparisons.js"), 2)],
        "equality": [{"a": r[0], "b": r[1]} for r in keep(npm_rows(root, "equality.js"), 2)],
        "range_intersection": [{"a": r[0], "b": r[1], "intersects": r[2]} for r in keep(npm_rows(root, "range-intersection.js"), 3)],
        "valid_versions": [r[0] for r in keep(npm_rows(root, "valid-versions.js"), 99) if isinstance(r[0], str)],
        "invalid_versions": [r[0] for r in keep(npm_rows(root, "invalid-versions.js"), 2) if isinstance(r[0], str)],
    }
    data["skipped_rows"] = skipped
    return data


if __name__ == "__main__":
    c = composer(Path(sys.argv[1]))
    n = npm(Path(sys.argv[2]))
    for name, d in (("composer.json", c), ("npm.json", n)):
        (HERE / name).write_text(json.dumps(d, indent=1, ensure_ascii=False) + "\n")
        print(name, {k: len(v) for k, v in d.items() if isinstance(v, list)}, "skipped", d["skipped_rows"])
