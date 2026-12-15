"""Refresh the current provider table and check references in the built Pages site."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from html.parser import HTMLParser
from pathlib import Path
import re
import time
from urllib.request import urlopen
from urllib.parse import unquote, urljoin, urlsplit

from check_discovery import BASE, SITE
from replay_report import results

ROOT = Path(__file__).resolve().parents[2]
REPORT = ROOT / "sdk/docs/replay-evidence.md"
START = "<!-- generated: provider contracts -->"
END = "<!-- end: provider contracts -->"
REPO = "https://github.com/copyleftdev/veil-sdk/"


def provider_table():
    inventory = json.loads((ROOT / "sdk/scripts/assurance-inventory.json").read_text())["providers"]
    rows = results("main", {}, {})
    if sorted(row["test"] for row in rows) != sorted(inventory):
        raise ValueError("provider gym and release assurance inventories differ")
    lines = ["| Adapter | Local fixture | Contract |", "| --- | --- | --- |"]
    for row in rows:
        lines.append(f"| {row['provider']} | {row['environment']} | "
                     f"[`{row['test']}`]({row.get('test_file', row['assertions'])}) |")
    return "\n".join(lines)


def sync_providers(write):
    source = REPORT.read_text()
    if source.count(START) != 1 or source.count(END) != 1 or source.index(START) >= source.index(END):
        raise ValueError(f"{REPORT.name}: missing or ambiguous generated table markers")
    before, _, rest = source.partition(START)
    _, _, after = rest.partition(END)
    updated = before + START + "\n\n" + provider_table() + "\n\n" + END + after
    if source != updated:
        if not write:
            raise ValueError("replay-evidence.md is stale. Run python3 sdk/scripts/docs_drift.py --write")
        REPORT.write_text(updated)


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.providers = []
        self.ids = set()
        self.links = []
        self.blocks = {}
        self.block = None
        self.in_pre = False
        self.feed(path.read_text())
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "data-provider" in attrs:
            self.providers.append(attrs["data-provider"])
        if "id" in attrs:
            self.ids.add(attrs["id"])
        for attr in ("href", "src", "poster", "action"):
            if attrs.get(attr):
                self.links.append(attrs[attr])
        if tag == "details" and "source-file" in attrs.get("class", "").split():
            self.block = {"symbols": attrs["data-symbols"].split("|"), "text": [], "sources": []}
            self.blocks[attrs["id"]] = self.block
        if self.block is not None:
            if tag == "pre":
                self.in_pre = True
            if tag == "a" and attrs.get("href", "").startswith(REPO + "blob/main/"):
                self.block["sources"].append(attrs["href"].removeprefix(REPO + "blob/main/"))

    def handle_data(self, data):
        if self.block is not None and self.in_pre:
            self.block["text"].append(data)

    def handle_endtag(self, tag):
        if tag == "pre":
            self.in_pre = False
        if tag == "details":
            self.block = None


def check_pages(site):
    pages = {path: Page(path) for path in site.rglob("*.html")}
    errors = set()
    architecture = site / "architecture/index.html"
    expected = sorted(row["provider"] for row in results("main", {}, {}))
    if architecture not in pages or sorted(pages[architecture].providers) != expected:
        errors.add("architecture/index.html: provider sections differ from the current adapter inventory")
    for path, page in pages.items():
        name = path.relative_to(site).as_posix()
        for key, block in page.blocks.items():
            code = "".join(block["text"]).rstrip("\n")
            sources = block["sources"]
            if len(sources) != 1 or not (ROOT / sources[0]).is_file():
                errors.add(f"{name}#{key}: expected one existing source file")
            elif code.expandtabs(4) != (ROOT / sources[0]).read_text().rstrip("\n").expandtabs(4):
                errors.add(f"{name}#{key}: displayed code differs from {sources[0]}")
            for symbol in block["symbols"]:
                if not any(symbol in line for line in code.splitlines()):
                    errors.add(f"{name}#{key}: missing jump target {symbol!r}")
        for link in page.links:
            check_link(site, pages, name, link, errors)
    # These entry points are consumed as Markdown outside the built site.
    for path in (ROOT / "README.md", site / "llms.txt"):
        for link in re.findall(r'\]\((https?://[^\s)]+)\)', path.read_text()):
            check_link(site, pages, path.name, link, errors)
    if errors:
        raise ValueError("\n".join(sorted(errors)))
    print(f"Checked local links, source listings and jump targets across {len(pages)} HTML files.")


def check_link(site, pages, name, link, errors):
    url = urlsplit(urljoin(BASE + name, link))
    path = unquote(url.path)
    if url.hostname == "github.com":
        for kind in ("blob", "tree"):
            prefix = f"/copyleftdev/veil-sdk/{kind}/main/"
            if path.startswith(prefix) and not (ROOT / path[len(prefix):]).exists():
                errors.add(f"{name}: missing repository target {link}")
        return
    if url.hostname != urlsplit(BASE).hostname:
        return
    base_path = urlsplit(BASE).path
    if not path.startswith(base_path):
        errors.add(f"{name}: link points outside the project site: {link}")
        return
    target = site / path[len(base_path):]
    if target.is_dir():
        target /= "index.html"
    if not target.is_file():
        errors.add(f"{name}: missing site target {link}")
    elif url.fragment and target in pages and unquote(url.fragment) not in pages[target].ids:
        errors.add(f"{name}: missing anchor {link}")


def live_difference(entry):
    url, expected = entry
    try:
        with urlopen(f"{url}?drift={time.time_ns()}", timeout=12) as response:
            actual = sha256(response.read()).hexdigest()
            if actual != expected:
                return f"{url}: expected {expected}, served {actual}"
    except OSError as error:
        return f"{url}: {error}"
    return None


def check_live(site):
    files = [*site.rglob("*.html"), site / "llms.txt", site / "search/search_index.json"]
    pending = {}
    for path in files:
        route = path.relative_to(site).as_posix()
        if path.name == "index.html":
            route = route.removesuffix("index.html")
        pending[BASE + route] = sha256(path.read_bytes()).hexdigest()
    for attempt in range(4):
        with ThreadPoolExecutor(max_workers=4) as pool:
            differences = dict(zip(pending, pool.map(live_difference, pending.items())))
        pending = {url: value for url, value in pending.items() if differences[url]}
        if not pending:
            print(f"Verified {len(files)} public Pages responses against this build.")
            return
        if attempt < 3:
            time.sleep(10 * (attempt + 1))
    raise ValueError("\n".join(differences[url] for url in pending))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--live", action="store_true", help="also compare public Pages responses with this build")
    mode.add_argument("--write", action="store_true", help="refresh the generated Markdown before building")
    args = parser.parse_args()
    try:
        sync_providers(args.write)
        if not args.write:
            if not (SITE / "index.html").is_file():
                parser.exit(1, "Build the MkDocs site before checking drift.\n")
            check_pages(SITE)
            if args.live:
                check_live(SITE)
    except ValueError as error:
        parser.exit(1, f"{error}\n")
