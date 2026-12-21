#!/usr/bin/env python3
"""Unit tests for the generic monitor reflow geometry (no hardware names)."""

import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

from settings_modules.display import compute_right_shift  # noqa: E402


def outputs(*entries):
    return {
        name: {"logical": {"x": x, "y": y, "width": w, "scale": s}}
        for name, x, y, w, s in entries
    }


class DisplayReflowTests(unittest.TestCase):
    def test_scale_up_shifts_every_monitor_to_the_right(self):
        outs = outputs(
            ("DP-1", 0, 0, 1920, 1.0),
            ("HDMI-A-1", 1920, 0, 1920, 1.0),
            ("DP-2", 3840, 360, 1920, 1.0),
        )
        # DP-1 von 1.0 auf 2.0 -> logische Breite 960, Delta -960
        self.assertEqual(
            compute_right_shift(outs, "DP-1", 2.0),
            [("HDMI-A-1", 960, 0), ("DP-2", 2880, 360)],
        )

    def test_scale_down_creates_space(self):
        outs = outputs(
            ("DP-1", 0, 0, 960, 2.0),
            ("HDMI-A-1", 960, 0, 1920, 1.0),
        )
        self.assertEqual(
            compute_right_shift(outs, "DP-1", 1.0),
            [("HDMI-A-1", 1920, 0)],
        )

    def test_monitors_left_and_stacked_are_untouched(self):
        outs = outputs(
            ("DP-1", 0, 0, 1920, 1.0),  # links -> bleibt
            ("HDMI-A-1", 1920, 0, 1920, 1.0),  # betroffen
            ("DP-2", 0, 1080, 1920, 1.0),  # gestapelt (gleiches x) -> bleibt
        )
        self.assertEqual(compute_right_shift(outs, "HDMI-A-1", 2.0), [])

    def test_same_scale_is_a_no_op(self):
        outs = outputs(("DP-1", 0, 0, 1920, 1.0), ("HDMI-A-1", 1920, 0, 1920, 1.0))
        self.assertEqual(compute_right_shift(outs, "DP-1", 1.0), [])

    def test_missing_port_or_invalid_scale_is_safe(self):
        outs = outputs(("DP-1", 0, 0, 1920, 1.0))
        self.assertEqual(compute_right_shift(outs, "HDMI-A-9", 2.0), [])
        self.assertEqual(compute_right_shift(outs, "DP-1", "kaputt"), [])
        self.assertEqual(compute_right_shift({}, "DP-1", 2.0), [])


if __name__ == "__main__":
    unittest.main()
