#!/usr/bin/env python3
"""Unit tests for automatic idle exit of balonix_search_query --stdio-worker."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SEARCH_SCRIPT = REPO_ROOT / "scripts" / "desktop_apps" / "balonix_search_query.py"


class SearchWorkerIdleTests(unittest.TestCase):
    def test_stdio_worker_serves_query_and_exits_after_idle_timeout(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            env = os.environ.copy()
            env["HOME"] = tmpdir
            env["BALONIX_SEARCH_WORKER_IDLE_SECS"] = "0.25"

            with subprocess.Popen(
                [sys.executable, str(SEARCH_SCRIPT), "--stdio-worker"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                env=env,
            ) as proc:
                try:
                    assert proc.stdin is not None
                    assert proc.stdout is not None
                    proc.stdin.write(f'{{"home_dir": "{tmpdir}", "query": "test", "limit": 5}}\n')
                    proc.stdin.flush()

                    reply = proc.stdout.readline()
                    self.assertEqual(reply.strip(), "[]")

                    # Keep stdin open and verify the worker exits automatically after idle timeout.
                    rc = proc.wait(timeout=3.0)
                    self.assertEqual(rc, 0)
                finally:
                    if proc.poll() is None:
                        proc.kill()
                        proc.wait(timeout=1.0)


if __name__ == "__main__":
    unittest.main()
