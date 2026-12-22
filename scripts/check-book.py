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

Exit 0: no broken fragment link, and (with `--build`) no unclosed HTML tag. Exit 1: each broken one is printed as `<page>: <href>: <why>`, and the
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


def main(argv) -> int:
    built_first = 0
    if len(argv) == 3 and argv[1] == "--build":
        built_first = build(Path(argv[2]))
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
