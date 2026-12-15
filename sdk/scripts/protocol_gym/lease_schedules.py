"""Deterministic deadline schedules against the SQLite gateway and HTTP receipt fixture."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Barrier
from unittest.mock import patch
import os

import veil_gateway as gateway
from scenarios import fixture


SECOND = 1_000_000_000


class Timeline:
    def __init__(self):
        self.wall = 100
        self.tick = 0

    def clock(self):
        return gateway.LeaseClock(lambda: self.wall * SECOND, lambda: self.tick * SECOND)


def run(contract, subject, spent_flag):
    rows = []
    # Seconds before access and during the read, followed by the independent oracle.
    for name, start, duration, wall_change, expected, reads in (
        ("just-before-expiry", 2, 0, 0, "paid", 1),
        ("at-expiry", 3, 0, 0, "lease_expired", 0),
        ("past-expiry", 4, 0, 0, "lease_expired", 0),
        ("expires-during-read", 2, 1, 1, "lease_expired", 1),
        ("wall-rolls-back-during-read", 1, 2, -10, "lease_expired", 1),
        ("wall-jumps-forward", 1, 0, 10, "lease_expired", 1),
        ("concurrent-before-expiry", 2, 0, 0, "paid", 1),
    ):
        with TemporaryDirectory() as root:
            ledger = Path(root) / "ledger"
            fixture(8100, {"account": os.environ["TEST_ACCOUNT"], "token": os.environ["TEST_BEARER"],
                           "mode": "normal", "path": "/v1/invoices/status", "field": "account",
                           "response_field": "status", "public_value": "paid"})
            timeline = Timeline()
            handle = gateway.issue(ledger, contract, subject, 3, clock=timeline.clock())
            timeline.wall += start
            timeline.tick += start
            real_read = gateway.read_record

            def slow_read(record):
                result = real_read(record)
                timeline.wall += wall_change
                timeline.tick += duration
                return result

            workers = 2 if name == "concurrent-before-expiry" else 1
            barrier = Barrier(workers, timeout=10)

            def invoke():
                clock = timeline.clock()
                barrier.wait()
                return gateway.invoke(contract, ledger, subject, handle, clock=clock)

            with patch.object(gateway, "read_record", side_effect=slow_read) as reader:
                with ThreadPoolExecutor(max_workers=workers) as pool:
                    attempts = [pool.submit(invoke) for _ in range(workers)]
                    results = sorted(future.result(timeout=20) for future in attempts)
                assert results == sorted([expected] + ["lease_consumed"] * (workers - 1)), name
                assert reader.call_count == reads, name
            delivered = int(expected == "paid")
            assert spent_flag(ledger, handle) == delivered, name
            assert fixture(8100)["receipts"] == [True] * delivered, name

            # Reopen the same durable ledger with a fresh clock at the exclusive deadline.
            timeline.wall = 103
            retry = gateway.invoke(contract, ledger, subject, handle, clock=timeline.clock())
            assert retry == "lease_expired", name
            assert spent_flag(ledger, handle) == delivered, name
            assert fixture(8100)["receipts"] == [True] * delivered, name
            rows.append({"schedule": name, "results": results, "reads": reads,
                         "receipts": delivered, "spent": bool(delivered), "retry": retry})
    return rows
