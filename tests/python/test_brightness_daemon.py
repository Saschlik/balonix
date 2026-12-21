#!/usr/bin/env python3
"""Unit tests for single-instance lock and condition-based worker in brightness_daemon."""

import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

import brightness_daemon  # noqa: E402


class BrightnessDaemonTests(unittest.TestCase):
    def test_acquire_instance_lock_prevents_duplicates_and_releases(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            lock_path = str(Path(tmpdir) / "balonix_brightness.lock")

            first = brightness_daemon.acquire_instance_lock(lock_path)
            self.assertIsNotNone(first)

            second = brightness_daemon.acquire_instance_lock(lock_path)
            self.assertIsNone(second)

            first.close()

            reacquired = brightness_daemon.acquire_instance_lock(lock_path)
            self.assertIsNotNone(reacquired)
            reacquired.close()

    def test_ddc_worker_wakes_on_condition_and_stops_cleanly(self):
        called = threading.Event()
        applied_values = []

        def fake_apply(_info, pct):
            applied_values.append(pct)
            called.set()

        mapping = {
            "eDP-1": {
                "display_id": -1,
                "name": "Test Display",
                "target": 50,
                "supported": True,
                "backend": "backlight",
            }
        }

        with mock.patch.object(brightness_daemon, "apply_backlight_brightness", side_effect=fake_apply):
            worker = brightness_daemon.DdcWorker(mapping)
            try:
                worker.set_target(-1, 75)
                self.assertTrue(called.wait(timeout=0.8), "DdcWorker did not process target update promptly")
                self.assertIn(75, applied_values)
            finally:
                worker.stop()
                worker.thread.join(timeout=1.0)
                self.assertFalse(worker.thread.is_alive())

    def test_detect_ddc_mapping_extracts_i2c_bus(self):
        detect_out = (
            "Display 1\n"
            "   I2C bus:          /dev/i2c-2\n"
            "   DRM connector:    card1-DVI-D-1\n"
            "   Monitor:          DEL:DELL U2412M:ABC\n"
        )
        calls = []

        def fake_run(cmd, **_kwargs):
            calls.append(cmd)
            if "detect" in cmd:
                return mock.Mock(returncode=0, stdout=detect_out)
            return mock.Mock(returncode=0, stdout="VCP 10 C 40 100\n")

        with mock.patch("shutil.which", return_value="/usr/bin/ddcutil"), mock.patch(
            "subprocess.run", side_effect=fake_run
        ):
            mapping = brightness_daemon.detect_ddc_mapping()

        self.assertIn("DVI-D-1", mapping)
        self.assertEqual(mapping["DVI-D-1"]["bus"], 2)
        self.assertEqual(mapping["DVI-D-1"]["target"], 40)
        self.assertIn(["ddcutil", "--bus", "2", "getvcp", "10", "--terse"], calls)

    def test_ddc_worker_uses_bus_noverify_and_runs_multi_monitor_in_parallel(self):
        lock = threading.Lock()
        cmds = []
        both_started = threading.Barrier(2, timeout=0.8)
        done = threading.Event()

        def fake_run(cmd, **_kwargs):
            with lock:
                cmds.append(cmd)
            both_started.wait()
            with lock:
                if len(cmds) >= 2:
                    done.set()
            return mock.Mock(returncode=0)

        mapping = {
            "DVI-D-1": {"display_id": 1, "bus": 2, "name": "Mon 1", "target": 50, "supported": True},
            "DP-1": {"display_id": 3, "bus": 4, "name": "Mon 2", "target": 50, "supported": True},
        }

        with mock.patch("subprocess.run", side_effect=fake_run):
            worker = brightness_daemon.DdcWorker(mapping)
            try:
                with worker.cond:
                    worker.targets[1] = 10
                    worker.targets[3] = 10
                    worker.cond.notify()
                self.assertTrue(done.wait(timeout=1.0), "Multi-monitor DDC writes did not run in parallel")
                self.assertIn(["ddcutil", "--bus", "2", "--noverify", "setvcp", "10", "10"], cmds)
                self.assertIn(["ddcutil", "--bus", "4", "--noverify", "setvcp", "10", "10"], cmds)
            finally:
                worker.stop()
                worker.thread.join(timeout=1.0)
                self.assertFalse(worker.thread.is_alive())


if __name__ == "__main__":
    unittest.main()
