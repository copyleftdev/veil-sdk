"""Check the built Pages site's public URLs, structured data, and preview images."""
import gzip
import json
import struct
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit
from xml.etree import ElementTree

SITE = Path(__file__).resolve().parents[1] / "target/mkdocs"
BASE = "https://copyleftdev.github.io/veil-sdk/"


class Head(HTMLParser):
    def __init__(self, file):
        super().__init__()
        self.meta = {}
        self.links = {}
        self.structured = []
        self.in_json = False
        self.feed(file.read_text())

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "meta":
            self.meta[attrs.get("property") or attrs.get("name")] = attrs.get("content")
        elif tag == "link":
            self.links[attrs.get("rel")] = attrs.get("href")
        elif tag == "script":
            self.in_json = attrs.get("type") == "application/ld+json"

    def handle_endtag(self, tag):
        if tag == "script":
            self.in_json = False

    def handle_data(self, data):
        if self.in_json:
            self.structured.append(json.loads(data))


def main():
    sitemap = (SITE / "sitemap.xml").read_bytes()
    assert gzip.decompress((SITE / "sitemap.xml.gz").read_bytes()) == sitemap
    urls = [node.text for node in ElementTree.fromstring(sitemap).findall("{*}url/{*}loc")]
    titles, descriptions, sources = set(), set(), set()
    for file in SITE.rglob("index.html"):
        path = file.parent.relative_to(SITE).as_posix()
        url = BASE if path == "." else BASE + path + "/"
        head = Head(file)
        meta = head.meta
        assert head.links["canonical"] == meta["og:url"] == url, file
        assert url in urls and "noindex" not in meta["robots"], file
        assert meta["description"] == meta["og:description"] == meta["twitter:description"], file
        assert meta["og:title"] == meta["twitter:title"], file
        assert meta["twitter:card"] == "summary_large_image" and meta["og:image:alt"], file
        image = meta["og:image"]
        assert image == meta["twitter:image"] == head.structured[0]["image"] and image.startswith(BASE), file
        assert meta["og:image:alt"] == meta["twitter:image:alt"], file
        if path in {"capabilities", "private-outputs"}:
            assert image == BASE + "assets/social/capabilities.png", file
        data = (SITE / image[len(BASE):]).read_bytes()
        assert data[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack(">II", data[16:24]) == (1200, 630), file
        assert head.structured[0]["url"] == url, file
        alternate = urlsplit(head.links["alternate"])
        prefix = "/copyleftdev/veil-sdk/main/sdk/docs/"
        assert alternate.hostname == "raw.githubusercontent.com" and alternate.path.startswith(prefix), file
        source = Path(alternate.path.removeprefix(prefix))
        assert source not in sources, f"{file}: duplicate Markdown source {source}"
        expected_dir = source.parent if source.name == "index.md" else source.with_suffix("")
        assert expected_dir == file.parent.relative_to(SITE), f"{file}: wrong Markdown source {source}"
        sources.add(source)
        titles.add(meta["og:title"])
        descriptions.add(meta["description"])
    assert len(urls) == len(titles) == len(descriptions) == len(list(SITE.rglob("index.html")))
    docs = SITE.parents[1] / "docs"
    authored = {p.relative_to(docs) for p in docs.rglob("*.md")}
    assert authored == sources, f"Markdown/page inventory differs: {authored ^ sources}"
    for name in ("404.html", "search.html"):
        assert "noindex" in Head(SITE / name).meta["robots"], name
    assert (SITE / "llms.txt").is_file()
    print(f"Verified discovery metadata and cards for {len(urls)} public pages.")


if __name__ == "__main__":
    main()
