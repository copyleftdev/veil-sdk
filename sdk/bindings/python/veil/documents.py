"""Export an allowlisted document view. Run with python -m veil.documents --help."""
import argparse
import csv
import io
import json
import posixpath
import re
import sys
from pathlib import Path
from zipfile import ZipFile

WITHHELD = "[withheld]"
MAX_BYTES = 8 * 1024 * 1024
MAX_CELLS = 50000
WORD = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
SHEET = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
REL = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
PACKAGE = "{http://schemas.openxmlformats.org/package/2006/relationships}"


def _read(path):
    with Path(path).open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("file exceeds the supported size")
    return data


def _word_rows(xml):
    body = xml.find(WORD + "body")
    if xml.tag != WORD + "document" or body is None:
        raise ValueError("missing document body")

    def paragraph(p):
        # Ordinary runs and hyperlink display text only. Skip hidden runs, field
        # instructions, drawing text, and tracked changes.
        pieces = []
        for child in p:
            runs = child.findall(WORD + "r") if child.tag == WORD + "hyperlink" else [child]
            for run in runs:
                if run.tag != WORD + "r" or run.find(WORD + "rPr/" + WORD + "vanish") is not None:
                    continue
                for node in run:
                    if node.tag == WORD + "t":
                        pieces.append(node.text or "")
                    elif node.tag in {WORD + "tab", WORD + "br", WORD + "cr"}:
                        pieces.append(" ")
        return "".join(pieces)

    for block in body:
        if block.tag == WORD + "p":
            yield [paragraph(block)]
        elif block.tag == WORD + "tbl":
            for row in block.findall(WORD + "tr"):
                yield ["\n".join(paragraph(p) for p in cell.findall(WORD + "p"))
                       for cell in row.findall(WORD + "tc")]


def _cell_text(element):
    # Exclude phonetic annotations and other auxiliary XML text.
    nodes = element.findall(SHEET + "t") + element.findall(SHEET + "r/" + SHEET + "t")
    return "".join(node.text or "" for node in nodes)


def _sheet_rows(sheet, strings):
    if sheet.tag != SHEET + "worksheet":
        raise ValueError("invalid worksheet")
    hidden_columns = [(int(col.get("min")), int(col.get("max")))
                      for col in sheet.findall(SHEET + "cols/" + SHEET + "col")
                      if col.get("hidden") in {"1", "true"}]
    if len(hidden_columns) > 256:
        raise ValueError("too many hidden column ranges")
    for row in sheet.findall(SHEET + "sheetData/" + SHEET + "row"):
        if row.get("hidden") in {"1", "true"}:
            continue
        values = []
        for cell in row.findall(SHEET + "c"):
            ref = cell.get("r")
            column = len(values) + 1
            if ref is not None:
                match = re.fullmatch(r"([A-Z]{1,3})[1-9][0-9]{0,6}", ref)
                if not match:
                    raise ValueError("invalid cell address")
                column = 0
                for char in match[1]:
                    column = column * 26 + ord(char) - ord("A") + 1
            if not len(values) < column <= 16384:
                raise ValueError("invalid column order")
            values.extend([""] * (column - len(values) - 1))
            value = cell.findtext(SHEET + "v", "")
            kind = cell.get("t", "n")
            if cell.find(SHEET + "f") is not None or any(lo <= column <= hi for lo, hi in hidden_columns):
                value = None
            elif kind == "s":
                idx = int(value)
                if not 0 <= idx < len(strings):
                    raise ValueError("invalid shared string")
                value = strings[idx]
            elif kind == "inlineStr":
                value = _cell_text(cell.find(SHEET + "is"))
            elif kind not in {"n", "d", "b"}:
                value = None
            values.append(value)
        yield values


def _office_tables(data, extension):
    from defusedxml.ElementTree import fromstring

    with ZipFile(io.BytesIO(data)) as archive:
        entries = archive.infolist()
        if len(entries) > 2048 or sum(i.file_size for i in entries) > MAX_BYTES * 2:
            raise ValueError("archive exceeds the supported size")
        if len({i.filename for i in entries}) != len(entries):
            raise ValueError("ambiguous archive")

        def xml(name):
            return fromstring(archive.read(name), forbid_dtd=True)

        if extension == "docx":
            yield _word_rows(xml("word/document.xml"))
            return
        book = xml("xl/workbook.xml")
        if book.tag != SHEET + "workbook" or book.find(SHEET + "sheets") is None:
            raise ValueError("invalid workbook")
        links = {r.get("Id"): r for r in xml("xl/_rels/workbook.xml.rels").findall(PACKAGE + "Relationship")}
        strings = []
        if "xl/sharedStrings.xml" in archive.namelist():
            strings = [_cell_text(item) for item in xml("xl/sharedStrings.xml").findall(SHEET + "si")]
        seen = set()
        for sheet in book.findall(SHEET + "sheets/" + SHEET + "sheet"):
            if sheet.get("state", "visible") != "visible":
                continue
            target = links[sheet.attrib[REL + "id"]]
            if target.get("Type") != REL[1:-1] + "/worksheet" or target.get("TargetMode", "Internal") != "Internal":
                continue
            name = posixpath.normpath(posixpath.join("xl", target.attrib["Target"])).lstrip("/")
            if not name.startswith("xl/worksheets/") or name in seen:
                raise ValueError("invalid worksheet target")
            seen.add(name)
            yield _sheet_rows(xml(name), strings)


def _project(path, public_values):
    if not isinstance(public_values, (list, tuple)) or not all(isinstance(v, str) for v in public_values):
        raise ValueError("public_values must be a list of strings")
    allowed = frozenset(public_values)
    extension = Path(path).suffix.lower().lstrip(".")
    data = _read(path)
    if extension in {"txt", "csv"}:
        text = data.decode("utf-8-sig")
        rows = ([line] for line in text.splitlines()) if extension == "txt" else csv.reader(io.StringIO(text, newline=""), strict=True)
        tables = [rows]
    elif extension in {"docx", "xlsx"}:
        tables = _office_tables(data, extension)
    else:
        raise ValueError("unsupported document format")
    output = []
    count = 0
    characters = 0
    for rows in tables:
        table = []
        for row in rows:
            count += max(1, len(row))
            if count > MAX_CELLS:
                raise ValueError("document exceeds the supported cell count")
            projected = [value if value == "" or value in allowed else WITHHELD for value in row]
            characters += sum(map(len, projected))
            if characters > MAX_BYTES:
                raise ValueError("projected view exceeds the supported size")
            table.append(projected)
        output.append(table)
    return {"schema": 1, "format": extension, "tables": output}


def project_document(path, public_values):
    """Preserve exact approved lines or cell values and return unnamed JSON tables."""
    try:
        return _project(path, public_values)
    except ImportError:
        raise ValueError("Office input requires defusedxml") from None
    except Exception:
        # A parser exception may carry a private filename or source text.
        raise ValueError("Document projection failed. Check the input format, policy, and size limits.") from None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file")
    parser.add_argument("--public-values", required=True, help="trusted JSON array of exact public values")
    args = parser.parse_args()
    try:
        policy = json.loads(_read(args.public_values))
    except (OSError, ValueError, RecursionError):
        parser.exit(2, "Could not read public-values JSON.\n")
    try:
        result = project_document(args.file, policy)
    except ValueError as exc:
        parser.exit(2, str(exc) + "\n")
    json.dump(result, sys.stdout)
    print()


if __name__ == "__main__":
    main()
