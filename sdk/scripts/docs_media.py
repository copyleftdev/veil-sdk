"""Resolve the walkthrough's raw HTML media links relative to its built page."""
from mkdocs.utils import get_relative_url


def on_page_content(html, page, **kwargs):
    if page.file.src_uri == "testing-philosophy.md":
        # GitHub uses the source directory. MkDocs serves this page one level deeper.
        directory = get_relative_url("assets/walks/", page.url)
        return html.replace('="assets/walks/', f'="{directory}')
    return html
