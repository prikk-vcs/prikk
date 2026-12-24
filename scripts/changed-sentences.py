#!/usr/bin/env python3
"""Print the sentences a person can read that differ between two release tags (0.71.0 Series 1b, item 6).

    python3 -I scripts/changed-sentences.py <old-tag> <new-tag> [--all]

Run at release preparation, so that every refusal, note and `doctor` finding whose words changed since the last release is named in the release's
`### Output changes` (the changelog rule) and is looked at once more, rather than found by a person who happens to remember it.

What it reads: the string literals of the **production** sources of every crate (`crates/*/src/**/*.rs`, not `tests/`, not `tests.rs`, nothing after a
inline `#[cfg(test)]` module), from `git show <tag>:<path>`, with comments left out. A literal is a *sentence* when it has at least five words and twenty characters
(`--all`: every literal). It prints, per file, a literal that is **new**, **gone**, or **changed** (a gone and a new literal of the same file that read alike,
the longer holds 0.6 or more of the shorter, `difflib`, are shown as one change, old words then new words). A sentence is labelled by what it looks like: `note` (starts `note:`),
`finding` (holds a `PRIKK-...` code, or is in `doctor` / `verify` / `way_out` / `trust` sources), `refusal` (anything else a person reads).

It is not a parser of Rust: a literal is cut at its quotes, a `\\`-newline continuation is joined as the compiler joins it, and `{name}` stays as written.
No dependency but the Python standard library and `git`. It writes nothing. Unpublished: it is not part of any crate, and no gate runs it.

Control (run at the 0.71.0 preparation, `.git-exclude/logs/0.71.0-series-1/changed-sentences-0.67.0-0.68.0.txt`): between 0.67.0 and 0.68.0 it finds the
history-judgement note, *note: judging the whole history this write builds on (...)*, whose second half changed.
"""

import difflib
import re
import subprocess
import sys

MIN_WORDS = 5
MIN_CHARS = 20
SIMILAR = 0.6


def git(*args):
    done = subprocess.run(["git", *args], capture_output=True, check=True)
    return done.stdout.decode("utf-8", errors="replace")


def production_files(tag):
    names = git("ls-tree", "-r", "--name-only", tag, "--", "crates").splitlines()
    keep = []
    for name in names:
        if not name.endswith(".rs") or "/src/" not in name:
            continue
        parts = name.split("/")
        if "tests" in parts or parts[-1] == "tests.rs" or parts[-1].endswith("_tests.rs"):
            continue
        keep.append(name)
    return keep


UNESCAPES = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", '"': '"', "'": "'", "0": "\0"}


def unescape(raw):
    out, i = [], 0
    while i < len(raw):
        ch = raw[i]
        if ch != "\\":
            out.append(ch)
            i += 1
            continue
        i += 1
        if i >= len(raw):
            break
        nxt = raw[i]
        if nxt == "\n" or nxt == "\r":
            # A `\` at the end of a line: the compiler drops the newline and the leading white space of the next line.
            while i < len(raw) and raw[i] in " \t\r\n":
                i += 1
            continue
        if nxt == "u" and i + 1 < len(raw) and raw[i + 1] == "{":
            end = raw.find("}", i)
            out.append("\\u" + raw[i + 1:end + 1] if end < 0 else "\\u{" + raw[i + 2:end] + "}")
            i = end + 1 if end >= 0 else len(raw)
            continue
        if nxt == "x" and i + 2 < len(raw):
            out.append("\\x" + raw[i + 1:i + 3])
            i += 3
            continue
        out.append(UNESCAPES.get(nxt, "\\" + nxt))
        i += 1
    return "".join(out)


CHAR_LITERAL = re.compile(r"'(?:\\.|\\u\{[0-9a-fA-F]+\}|[^\\'])'")


TEST_MODULE = re.compile(r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([a-z]+\))?\s+)?mod\s+\w+\s*\{")


def skip_lexeme(source, i):
    """The index after the comment, string or character literal that starts at `i`; `i + 1` for anything else."""
    n = len(source)
    two = source[i:i + 2]
    if two == "//":
        j = source.find("\n", i)
        return n if j < 0 else j
    if two == "/*":
        depth, i = 1, i + 2
        while i < n and depth:
            if source[i:i + 2] == "/*":
                depth, i = depth + 1, i + 2
            elif source[i:i + 2] == "*/":
                depth, i = depth - 1, i + 2
            else:
                i += 1
        return i
    if source[i] == "'":
        m = CHAR_LITERAL.match(source, i)
        return m.end() if m else i + 1
    if source[i] == "r" and re.match(r'r#*"', source[i:i + 8]) and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_")):
        hashes = len(re.match(r"r(#*)", source[i:]).group(1))
        end = source.find('"' + "#" * hashes, i + 2 + hashes)
        return n if end < 0 else end + 1 + hashes
    if source[i] == '"':
        j = i + 1
        while j < n and source[j] != '"':
            j += 2 if source[j] == "\\" else 1
        return j + 1
    return i + 1


def without_test_modules(source):
    """`source` without each inline `#[cfg(test)] mod name { ... }` (a `#[cfg(test)] mod name;` declaration holds nothing, and its file is skipped by name)."""
    while True:
        m = TEST_MODULE.search(source)
        if not m:
            return source
        i, depth = m.end(), 1
        while i < len(source) and depth:
            if source[i] == "{":
                depth += 1
            elif source[i] == "}":
                depth -= 1
            i = skip_lexeme(source, i) if source[i] in "/'\"r" else i + 1
        source = source[: m.start()] + source[i:]


def literals(source):
    """The string literals of `source`, comments left out, and no inline `#[cfg(test)]` module."""
    source = without_test_modules(source)
    found, i, n = [], 0, len(source)
    while i < n:
        ch = source[i]
        two = source[i:i + 2]
        if two == "//":
            j = source.find("\n", i)
            i = n if j < 0 else j
        elif two == "/*":
            depth, i = 1, i + 2
            while i < n and depth:
                if source[i:i + 2] == "/*":
                    depth, i = depth + 1, i + 2
                elif source[i:i + 2] == "*/":
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
        elif ch == "'":
            m = CHAR_LITERAL.match(source, i)
            i = m.end() if m else i + 1
        elif ch == "r" and re.match(r'r#*"', source[i:i + 8]) and (i == 0 or not (source[i - 1].isalnum() or source[i - 1] == "_")):
            hashes = len(re.match(r"r(#*)", source[i:]).group(1))
            start = i + 1 + hashes + 1
            end = source.find('"' + "#" * hashes, start)
            if end < 0:
                break
            found.append(source[start:end])
            i = end + 1 + hashes
        elif ch == '"':
            j = i + 1
            while j < n and source[j] != '"':
                j += 2 if source[j] == "\\" else 1
            found.append(unescape(source[i + 1:j]))
            i = j + 1
        else:
            i += 1
    return found


def is_sentence(text, everything):
    if everything:
        return bool(text.strip())
    return len(text) >= MIN_CHARS and len(text.split()) >= MIN_WORDS


def sentences_of(tag, everything):
    by_file = {}
    for name in production_files(tag):
        source = git("show", f"{tag}:{name}")
        kept = {text for text in literals(source) if is_sentence(text, everything)}
        if kept:
            by_file[name] = kept
    return by_file


def likeness(old_text, new_text):
    """How much of the shorter sentence the longer one still holds (0 to 1): a sentence that only grew, or only lost a clause, is the same sentence changed."""
    matcher = difflib.SequenceMatcher(None, old_text, new_text, autojunk=False)
    held = sum(block.size for block in matcher.get_matching_blocks())
    return held / max(1, min(len(old_text), len(new_text)))


def label(name, text):
    if text.lstrip().startswith("note:"):
        return "note"
    if re.search(r"PRIKK-[A-Z0-9-]+", text) or re.search(r"/(doctor|verify|way_out|trust)", name):
        return "finding"
    return "refusal"


def main(argv):
    everything = "--all" in argv
    args = [a for a in argv if not a.startswith("--")]
    if len(args) != 2:
        print(__doc__.split("\n\n")[0], file=sys.stderr)
        print("usage: changed-sentences.py <old-tag> <new-tag> [--all]", file=sys.stderr)
        return 2
    old_tag, new_tag = args
    old, new = sentences_of(old_tag, everything), sentences_of(new_tag, everything)
    changed = added = gone = 0
    for name in sorted(set(old) | set(new)):
        before, after = old.get(name, set()), new.get(name, set())
        removed, fresh = sorted(before - after), sorted(after - before)
        lines = []
        for text in list(removed):
            best = max(fresh, key=lambda other: likeness(text, other), default=None)
            if best is not None and likeness(text, best) >= SIMILAR:
                lines.append((label(name, best), "changed", f"  - {text}\n  + {best}"))
                removed.remove(text)
                fresh.remove(best)
                changed += 1
        for text in removed:
            lines.append((label(name, text), "gone", f"  - {text}"))
            gone += 1
        for text in fresh:
            lines.append((label(name, text), "new", f"  + {text}"))
            added += 1
        if lines:
            print(f"== {name}")
            for kind, how, body in sorted(lines):
                print(f"[{kind}, {how}]\n{body}")
    print(f"-- {old_tag} -> {new_tag}: {changed} changed, {added} new, {gone} gone", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
