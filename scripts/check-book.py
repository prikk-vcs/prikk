#!/usr/bin/env python3
"""Check a built mdBook: every link with a `#fragment` must land on an id that the built target page has.

    scripts/check-book.py <built dir>        e.g. scripts/check-book.py docs/book
    scripts/check-book.py --build <docs dir> e.g. scripts/check-book.py --build docs

It reads the **built HTML** and derives no id itself (an id is what the page's own `id=` or
`<a name=...>` says), so it cannot disagree with mdBook about how a heading becomes an id. That is the
point of it: a script that derived the id from the heading text kept a dash that mdBook drops
(0.70.0 Series 5b-fix), and reported no broken link where there was one.

What it checks, for every built page except `print.html` (the whole book on one page, where ids repeat)
and the generated `404.html`:

- a link to `page.html#fragment`, or to `#fragment` in the same page: the target page exists and holds
  that id;
- nothing else. A link without a fragment, an address with a scheme (`https:`, `mailto:`) and a link
  into a directory are not its business.

`--build <docs dir>` first runs `mdbook build <docs dir>`, prints its output, and **fails on `unclosed HTML tag`** in it: a placeholder
such as `<id>` outside a code span is an HTML tag to mdBook, and the reader sees nothing where it stood. It then checks `<docs dir>/book`
as above. (CI runs this one form, `python3 scripts/check-book.py --build docs`: `release-policy`'s workflow scan accepts that exact command line and no other.)

`--build` also reads the **sources** (`<docs dir>/src`) and fails on what rules 2, 6 and 9 of the documentation refinement forbid (see
`check_sources`): an internal name in `guide/`, `reference/` or `index.md`; *scheduled*, *unscheduled*, *planned* or *ROADMAP* on any page;
a paragraph, a list item or a table cell of more than 150 words. A page or a line is excused only by an entry of `EXEMPT_PAGES` or
`EXEMPT_TEXT` below, each with its reason; there is no other way to pass.

Exit 0: no broken fragment link, and (with `--build`) no unclosed HTML tag and no source finding. Exit 1: each broken one (and each source finding) is printed as `<page>: <href>: <why>`, and the
count last. Exit 2: not a directory, or no page found (so an empty build cannot pass).
"""
import re
import subprocess
import sys
import urllib.parse
from html.parser import HTMLParser
from pathlib import Path

SKIPPED_AS_SOURCE_OR_TARGET = {"print.html", "404.html"}


class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.links = []

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if attributes.get("id"):
            self.ids.add(attributes["id"])
        if tag == "a" and attributes.get("name"):
            self.ids.add(attributes["name"])
        if tag == "a" and attributes.get("href"):
            self.links.append(attributes["href"])


def read(path: Path) -> Page:
    page = Page()
    page.feed(path.read_text(encoding="utf-8"))
    return page


def build(docs: Path) -> int:
    """Run `mdbook build`, print what it said, and return 1 if it said `unclosed HTML tag` (or failed)."""
    done = subprocess.run(
        ["mdbook", "build", str(docs)], capture_output=True, text=True, check=False
    )
    output = done.stdout + done.stderr
    print(output, end="" if output.endswith("\n") else "\n")
    if done.returncode != 0:
        print(f"check-book: mdbook build failed (exit {done.returncode})")
        return 1
    unclosed = [line for line in output.splitlines() if "unclosed HTML tag" in line]
    for line in unclosed:
        print(f"check-book: {line.strip()}")
    if unclosed:
        print(
            f"check-book: {len(unclosed)} unclosed HTML tag(s): a placeholder such as <id> outside a code span "
            "is a tag, and the reader sees nothing. Put it in a code span or write \\<id\\>."
        )
        return 1
    return 0


# ---------------------------------------------------------------------------------------------------------------------
# The source rules (documentation refinement, rules 2, 6 and 9)

MAX_WORDS = 150

# Rule 2: an internal name. Outside code blocks, in `guide/`, `reference/` and `index.md` (`contributing/` may name them).
INTERNAL_NAMES = [
    (r"\bRFC ?\d+", "an RFC number"),
    (r"\bDC-\d+", "a DC number"),
    (r"\b[Ss]tage \d", "a stage"),
    (r"\b[Ss]eries \d", "a series"),
    (r"\b[Hh]andoffs?\b", "a handoff"),
    (r"\bcrates/", "a source path"),
    (r"\.rs\b", "a source file"),
    (r"\barchitect\b", "a role"),
    (r"\b20\d\d-\d\d-\d\d\b", "a date"),
    (r"\b(?:stikk|planeter|inklkunn|brygge|regn)\b", "a consumer project"),
    (r"\b[Ss]tep \d", "a step"),
    (r"\b[Rr]ound [A-C]\b", "a round"),
]
# Rule 6: a plan. On every page.
PLANS = [
    (r"\bscheduled\b", "scheduled"),
    (r"\bunscheduled\b", "unscheduled"),
    (r"\bplanned\b", "planned"),
    (r"ROADMAP", "the ROADMAP"),
]
# The one line a page may end with: `Design: RFC 155`, with the link. It is the only place an RFC number may stand.
DESIGN_LINE = re.compile(r"^Design: \[?RFC ?\d+\]?")

# A page excused from rules (a string of the rule numbers 2, 6, 9), and why. Every page not yet through its round is here; a page
# leaves this list when its round is done, and a page that is not in it is held to all three rules.
EXEMPT_PAGES = {
    "contributing/crash-tests.md": ("9", "round C3 has not been through this page"),
    "contributing/development.md": ("9", "round C3 has not been through this page"),
    "guide/backup-restore.md": ("29", "round C2 has not been through this page"),
    "guide/faq.md": ("9", "round C2 has not been through this page"),
    "guide/first-run.md": ("29", "round C2 has not been through this page"),
    "guide/ignore.md": ("2", "round C2 has not been through this page"),
    "guide/install.md": ("69", "round C2 has not been through this page"),
    "guide/merge.md": ("269", "round C2 has not been through this page"),
    "guide/more-than-one-machine.md": ("9", "round C2 has not been through this page"),
    "guide/propose-work.md": ("9", "round C2 has not been through this page"),
    "guide/recording.md": ("26", "round C2 has not been through this page"),
    "guide/security-setup.md": ("29", "round C2 has not been through this page"),
    "guide/shared-branch.md": ("269", "round C2 has not been through this page"),
    "guide/sync.md": ("29", "round C2 has not been through this page"),
    "guide/troubleshooting.md": ("9", "round C2 has not been through this page"),
    "guide/tutorial.md": ("2", "round C2 has not been through this page"),
    "guide/undoing.md": ("6", "round C2 has not been through this page"),
    "reference/architecture.md": ("26", "round C3 has not been through this page"),
    "reference/archive-format.md": ("29", "round C3 has not been through this page"),
    "reference/concurrency-locking.md": ("269", "round C3 has not been through this page"),
    "reference/current-state.md": ("2", "round C3 has not been through this page"),
    "reference/data-model-lifecycle.md": ("29", "round C3 has not been through this page"),
    "reference/data-model.md": ("2", "round C3 has not been through this page"),
    "reference/durability-recovery.md": ("269", "round C3 has not been through this page"),
    "reference/git-mapping.md": ("2", "round C3 has not been through this page"),
    "reference/integrity-recovery.md": ("29", "round C3 has not been through this page"),
    "reference/json.md": ("29", "round C3 has not been through this page"),
    "reference/non-goals.md": ("26", "round C3 has not been through this page"),
    "reference/patch-algebra.md": ("26", "round C3 has not been through this page"),
    "reference/patch-theory.md": ("29", "round C3 has not been through this page"),
    "reference/path-safety.md": ("29", "round C3 has not been through this page"),
    "reference/platform-support.md": ("269", "round C3 has not been through this page"),
    "reference/release-compatibility.md": ("269", "round C3 has not been through this page"),
    "reference/repository-layout.md": ("29", "round C3 has not been through this page"),
    "reference/trust-threat-model.md": ("29", "round C3 has not been through this page"),
}
# One line excused from one rule: (page, a piece of the text, rule number) -> reason. Nothing else passes.
EXEMPT_TEXT = {}


def _cells(line: str):
    """The cells of a table row; a `|` inside a code span, or written with a backslash before it, does not split."""
    cells, cur, tick = [], [], False
    i = 0
    while i < len(line):
        c = line[i]
        if c == "\\" and i + 1 < len(line):
            cur.append(line[i : i + 2])
            i += 2
            continue
        if c == "`":
            tick = not tick
        if c == "|" and not tick:
            cells.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
        i += 1
    cells.append("".join(cur).strip())
    if cells and cells[0] == "":
        cells = cells[1:]
    if cells and cells[-1] == "":
        cells = cells[:-1]
    return cells


def _units(text: str):
    """(line, kind, text, in_prose): paragraphs, list items and table cells outside fenced code blocks."""
    out, para, start, fence = [], [], 0, False

    def flush():
        nonlocal para
        if para:
            out.append((start, "paragraph", " ".join(para)))
        para = []

    for number, line in enumerate(text.split("\n"), 1):
        if line.strip().startswith("```"):
            flush()
            fence = not fence
            continue
        if fence:
            continue
        if line.startswith("|"):
            flush()
            if re.match(r"^\|[\s:|-]+\|?\s*$", line):
                continue
            for cell in _cells(line):
                out.append((number, "table cell", cell))
            continue
        if not line.strip() or line.startswith("#") or line.startswith("<!--"):
            flush()
            continue
        if re.match(r"^\s*([-*+]|\d+\.)\s", line):
            flush()
            start = number
        elif not para:
            start = number
        para.append(line.strip())
    flush()
    return out


def _prose_lines(text: str):
    """(line number, line) outside fenced code blocks and HTML comments."""
    fence = False
    for number, line in enumerate(text.split("\n"), 1):
        if line.strip().startswith("```"):
            fence = not fence
            continue
        if not fence and not line.lstrip().startswith("<!--"):
            yield number, line


def _excused(page: str, rule: str, text: str):
    if rule in EXEMPT_PAGES.get(page, ("", ""))[0]:
        return True
    return any(p == page and r == rule and piece in text for (p, piece, r) in EXEMPT_TEXT)


def check_sources(src: Path):
    """Rules 2, 6 and 9 over the markdown sources. Returns the findings as printable lines."""
    findings = []
    for path in sorted(src.rglob("*.md")):
        page = path.relative_to(src).as_posix()
        if page == "SUMMARY.md":
            continue
        text = path.read_text(encoding="utf-8")
        in_user_pages = page == "index.md" or page.startswith(("guide/", "reference/"))
        for number, line in _prose_lines(text):
            if in_user_pages and not _excused(page, "2", line) and not DESIGN_LINE.match(line):
                for pattern, what in INTERNAL_NAMES:
                    m = re.search(pattern, line)
                    if m:
                        findings.append(f"{page}:{number}: rule 2, {what}: {m.group(0)!r}")
            if not _excused(page, "6", line):
                for pattern, what in PLANS:
                    m = re.search(pattern, line)
                    if m:
                        findings.append(f"{page}:{number}: rule 6, {what}: {m.group(0)!r}")
        for number, kind, unit in _units(text):
            words = len(unit.split())
            if words > MAX_WORDS and not _excused(page, "9", unit):
                findings.append(f"{page}:{number}: rule 9, a {kind} of {words} words (at most {MAX_WORDS}): {unit[:60]!r}")
    return findings


def main(argv) -> int:
    built_first = 0
    if len(argv) == 3 and argv[1] == "--build":
        built_first = build(Path(argv[2]))
        source_findings = check_sources(Path(argv[2]) / "src")
        for line in source_findings:
            print(f"check-book: {line}")
        if source_findings:
            print(f"check-book: {len(source_findings)} source finding(s): rules 2, 6 and 9 of the documentation refinement")
            built_first = 1
        argv = [argv[0], str(Path(argv[2]) / "book")]
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    root = Path(argv[1])
    if not root.is_dir():
        print(f"check-book: {root} is not a directory", file=sys.stderr)
        return 2
    paths = sorted(
        p for p in root.rglob("*.html") if p.name not in SKIPPED_AS_SOURCE_OR_TARGET
    )
    if not paths:
        print(f"check-book: no built page under {root}", file=sys.stderr)
        return 2
    pages = {p.resolve(): read(p) for p in paths}
    checked = 0
    broken = []
    for path in paths:
        for href in pages[path.resolve()].links:
            if re.match(r"^[A-Za-z][A-Za-z0-9+.-]*:", href) or href.startswith("//"):
                continue
            target, _, fragment = href.partition("#")
            if not fragment:
                continue
            fragment = urllib.parse.unquote(fragment)
            checked += 1
            target_path = path if target == "" else (path.parent / urllib.parse.unquote(target))
            target_path = target_path.resolve()
            if target_path.name in SKIPPED_AS_SOURCE_OR_TARGET:
                continue
            page = pages.get(target_path)
            if page is None:
                broken.append(f"{path.relative_to(root)}: {href}: no built page {target}")
            elif fragment not in page.ids:
                broken.append(
                    f"{path.relative_to(root)}: {href}: the page has no id `{fragment}`"
                )
    for line in broken:
        print(line)
    print(f"check-book: {checked} fragment links in {len(paths)} pages, {len(broken)} broken")
    return 1 if broken or built_first else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
