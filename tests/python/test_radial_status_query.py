#!/usr/bin/env python3
"""Unit tests for radial_status_query helper functions."""

import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

import radial_status_query as rsq  # noqa: E402


class RadialStatusQueryTests(unittest.TestCase):
    def test_clean_audio_desc_strips_noise_and_truncates(self):
        self.assertEqual(rsq.clean_audio_desc("", "Ausgang"), "Ausgang")
        self.assertEqual(
            rsq.clean_audio_desc("Built-in Audio Analog Stereo", "Ausgang"),
            "Ausgang",
        )
        self.assertEqual(
            rsq.clean_audio_desc("Focusrite Scarlett 2i2 (Analog Stereo)", "Ausgang"),
            "Focusrite Scarlett 2i2",
        )
        long_name = "Very Long External USB Audio Interface Studio Pro"
        cleaned = rsq.clean_audio_desc(long_name, "Ausgang")
        self.assertTrue(cleaned.endswith("…"))
        self.assertLessEqual(len(cleaned), 29)

    def test_kdl_subblock_flag_reads_on_and_off(self):
        sample = """
layout {
    gaps 8
    shadow {
        on
    }
    focus-ring {
        off
    }
}
"""
        self.assertTrue(rsq._kdl_subblock_flag(sample, "layout", "shadow"))
        self.assertFalse(rsq._kdl_subblock_flag(sample, "layout", "focus-ring"))
        self.assertIsNone(rsq._kdl_subblock_flag(sample, "layout", "missing"))


if __name__ == "__main__":
    unittest.main()
