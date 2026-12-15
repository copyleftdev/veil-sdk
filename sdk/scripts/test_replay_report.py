"""Regression checks for how incomplete provider runs appear in release evidence."""
from pathlib import Path
import tempfile
import unittest

from replay_report import CONNECT_SUITE, NATIVE_SUITE, WORKER_SUITE, results, suite_outcomes


class ReplayReportTests(unittest.TestCase):
    def test_missing_native_case_stays_unobserved_when_parent_passes(self):
        rows = results("commit", {"aws_pinned_version_to_browser": "passed"},
                       {NATIVE_SUITE: "passed", WORKER_SUITE: "passed"})
        providers = {row["provider"]: row for row in rows}
        self.assertEqual(providers["AWS Secrets Manager"]["replay"], "AlreadySpent")
        self.assertEqual(providers["OpenBao KV v2"]["status"], "unobserved")
        self.assertIsNone(providers["OpenBao KV v2"]["first_use"])
        self.assertEqual(providers["HashiCorp Vault KV v2"]["status"], "unobserved")

    def test_partially_failed_suite_cannot_confirm_its_observations(self):
        rows = results("commit", {"aws_pinned_version_to_browser": "passed"},
                       {NATIVE_SUITE: "failed", WORKER_SUITE: "failed"})
        self.assertEqual(rows[1]["status"], "unconfirmed")
        self.assertEqual(rows[-1]["status"], "failed")
        self.assertTrue(all(row["replay"] is None for row in rows))

    def test_connect_receipt_requires_completed_simulator_walks(self):
        for status in ("passed", "skipped", "failed", "unobserved"):
            with self.subTest(status=status):
                suites = {} if status == "unobserved" else {CONNECT_SUITE: status}
                connect = next(row for row in results("commit", {}, suites)
                               if row["provider"] == "1Password Connect")
                self.assertEqual(connect["status"], status)
                self.assertEqual(connect["replay"], "AlreadySpent" if status == "passed" else None)
                self.assertEqual(bool(connect["first_use"]), status == "passed")

    def test_skipped_or_absent_worker_is_distinct_from_a_pass(self):
        with tempfile.TemporaryDirectory() as temp:
            junit = Path(temp) / "report.xml"
            self.assertEqual(suite_outcomes(junit), {})
            junit.write_text('<testsuite><testcase classname="scripts.provider_gym" '
                             'name="test_cloudflare_worker_contract"><skipped/></testcase>'
                             '<testcase classname="unrelated" name="test_cloudflare_worker_contract"/>'
                             '</testsuite>')
            self.assertEqual(suite_outcomes(junit), {WORKER_SUITE: "skipped"})
            self.assertEqual(results("commit", {}, suite_outcomes(junit))[-1]["status"], "skipped")


if __name__ == "__main__":
    unittest.main()
