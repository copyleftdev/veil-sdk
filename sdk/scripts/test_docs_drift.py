"""Exercise the failure paths of the documentation drift check."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import docs_drift as drift


class DriftTests(unittest.TestCase):
    def test_repair_changes_only_the_generated_section_and_is_idempotent(self):
        with TemporaryDirectory() as folder:
            report = Path(folder) / "replay.md"
            report.write_text(f"before\n{drift.START}\nstale\n{drift.END}\nafter\n")
            with patch.object(drift, "REPORT", report):
                with self.assertRaisesRegex(ValueError, "is stale"):
                    drift.sync_providers(False)
                drift.sync_providers(True)
                expected = f"before\n{drift.START}\n\n{drift.provider_table()}\n\n{drift.END}\nafter\n"
                self.assertEqual(report.read_text(), expected)
                drift.sync_providers(True)
                drift.sync_providers(False)
                self.assertEqual(report.read_text(), expected)

    def test_broken_rendered_references_and_missing_provider_are_reported(self):
        with TemporaryDirectory() as folder:
            site = Path(folder)
            (site / "architecture").mkdir()
            (site / "llms.txt").write_text("")
            (site / "architecture/index.html").write_text(
                '<details class="source-file" id="example" data-symbols="missing_symbol">'
                f'<a href="{drift.REPO}blob/main/sdk/scripts/docs_drift.py">source</a>'
                '<pre>outdated content</pre></details><a href="#old-heading">title</a>'
                '<img src="../images/absent.png">')
            with self.assertRaises(ValueError) as raised:
                drift.check_pages(site)
            for message in ("provider sections differ", "displayed code differs", "missing jump target",
                            "missing anchor #old-heading", "missing site target ../images/absent.png"):
                self.assertIn(message, str(raised.exception))

    def test_stale_public_response_fails_the_live_check(self):
        with TemporaryDirectory() as folder:
            site = Path(folder)
            (site / "search").mkdir()
            for name in ("index.html", "llms.txt", "search/search_index.json"):
                (site / name).write_text("current")
            with patch.object(drift, "live_difference", return_value="stale public page"), \
                    patch.object(drift.time, "sleep"):
                with self.assertRaisesRegex(ValueError, "stale public page"):
                    drift.check_live(site)


if __name__ == "__main__":
    unittest.main()
