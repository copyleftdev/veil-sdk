import json
import subprocess
import sys
from zipfile import ZipFile

import pytest

from veil.documents import project_document

PUBLIC = ["Status", "paid", "Harmless note"]
PRIVATE = "synthetic-private-9"

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
X = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/package/2006/relationships"


def archive(path, files):
    with ZipFile(path, "w") as zipped:
        for name, xml in files.items():
            zipped.writestr(name, xml)


@pytest.fixture(params=["python", "cli"])
def project(request, tmp_path):
    if request.param == "python":
        return project_document

    def invoke(path, values):
        policy = tmp_path / "public.json"
        policy.write_text(json.dumps(values))
        result = subprocess.run(
            [sys.executable, "-m", "veil.documents", str(path), "--public-values", str(policy)],
            check=True, capture_output=True,
        )
        return json.loads(result.stdout)

    return invoke


@pytest.mark.parametrize("private", [PRIVATE, "synthetic-private-with-another-length"])
def test_text_and_csv(tmp_path, private, project):
    doc = tmp_path / "private-name.txt"
    doc.write_text("Harmless note\n" + private + " paid\n")
    assert project(doc, PUBLIC)["tables"] == [[["Harmless note"], ["[withheld]"]]]
    csv = tmp_path / "input.csv"
    csv.write_bytes(b'\xef\xbb\xbfStatus,Private\r\npaid,"multi,\nline"\r\n')
    assert project(csv, PUBLIC)["tables"] == [
        [["Status", "[withheld]"], ["paid", "[withheld]"]]
    ]


def test_word_paragraphs_and_tables(tmp_path, project):
    pytest.importorskip("defusedxml")
    doc = tmp_path / "file.docx"
    archive(doc, {
        "word/document.xml": f"""<w:document xmlns:w="{W}"><w:body>
        <w:p><w:r><w:t>Harmless </w:t></w:r><w:r><w:t>note</w:t></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>{PRIVATE}</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>paid</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        </w:body></w:document>""",
        "docProps/core.xml": PRIVATE,
        "word/comments.xml": "Status",
    })
    assert project(doc, PUBLIC)["tables"] == [[["Harmless note"], ["[withheld]", "paid"]]]


def test_excel_omits_hidden_content_and_formula_cache(tmp_path, project):
    pytest.importorskip("defusedxml")
    doc = tmp_path / "file.xlsx"
    archive(doc, {
        "xl/workbook.xml": f'''<workbook xmlns="{X}" xmlns:r="{R}"><sheets>
            <sheet name="{PRIVATE}" r:id="a"/><sheet state="hidden" r:id="b"/>
            </sheets></workbook>''',
        "xl/_rels/workbook.xml.rels": f'''<Relationships xmlns="{P}">
            <Relationship Id="a" Type="{R}/worksheet" Target="/xl/worksheets/sheet1.xml"/>
            </Relationships>''',
        "xl/sharedStrings.xml": f'<sst xmlns="{X}"><si><r><t>pa</t></r><r><t>id</t></r></si></sst>',
        "xl/worksheets/sheet1.xml": f'''<worksheet xmlns="{X}">
           <cols><col min="6" max="6" hidden="1"/></cols><sheetData><row hidden="1">
           <c r="A1" t="s"><v>0</v></c></row><row><c r="A2" t="s"><v>0</v></c>
           <c r="C2" t="inlineStr"><is><t>{PRIVATE}</t></is></c>
           <c r="D2" t="str"><f>anything</f><v>paid</v></c><c r="E2"><v>1234</v></c>
           <c r="F2" t="s"><v>0</v></c></row></sheetData></worksheet>''',
    })
    assert project(doc, PUBLIC)["tables"] == [
        [["paid", "", "[withheld]", "[withheld]", "[withheld]", "[withheld]"]]
    ]


@pytest.mark.parametrize("kind", ["txt", "csv", "docx", "xlsx"])
def test_invalid_inputs_write_nothing_and_hide_source_details(tmp_path, kind):
    doc = tmp_path / (PRIVATE + "." + kind)
    if kind == "csv":
        doc.write_text('paid,"unterminated')
    elif kind == "docx":
        archive(doc, {"word/document.xml": '<!DOCTYPE x><x/>'})
    else:
        doc.write_bytes(b'\xff' + PRIVATE.encode())
    policy = tmp_path / "policy.json"
    policy.write_text(json.dumps(PUBLIC))
    result = subprocess.run([sys.executable, "-m", "veil.documents", str(doc), "--public-values",
                             str(policy)], capture_output=True)
    assert result.returncode != 0 and not result.stdout
    assert PRIVATE.encode() not in result.stderr and b"Traceback" not in result.stderr
