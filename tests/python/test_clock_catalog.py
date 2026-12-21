#!/usr/bin/env python3
"""Unit tests for Balonix Uhr pure catalog, tab lookup, and timezone matcher."""

import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
CLOCK_DIR = REPO_ROOT / "experience" / "clock"
if str(CLOCK_DIR) not in sys.path:
    sys.path.insert(0, str(CLOCK_DIR))

import state as clock_state  # noqa: E402
from catalog import _norm_search, find_tz_matches, resolve_tab  # noqa: E402


class ClockCatalogTests(unittest.TestCase):
    def test_resolve_tab_aliases_and_defaults(self):
        self.assertEqual(resolve_tab("wecker"), "alarm")
        self.assertEqual(resolve_tab("FOKUS"), "pomodoro")
        self.assertEqual(resolve_tab("weltuhr"), "world")
        self.assertEqual(resolve_tab("stoppuhr"), "stopwatch")
        self.assertEqual(resolve_tab(None), "timer")
        self.assertEqual(resolve_tab("unknown-tab"), "timer")

    def test_norm_search_normalizes_umlauts_eszett_and_separators(self):
        self.assertEqual(_norm_search("München-Süd"), "munchen sud")
        self.assertEqual(_norm_search("Groß_Stadt"), "gross stadt")
        self.assertEqual(_norm_search("São_Paulo"), "sao paulo")

    def test_find_tz_matches_curated_alias_and_iana(self):
        sample_tzs = [
            "Europe/Berlin",
            "Europe/Paris",
            "Asia/Tokyo",
            "America/New_York",
        ]
        self.assertEqual(find_tz_matches("x", sample_tzs), [])

        tokio = find_tz_matches("Tokio", sample_tzs)
        self.assertGreater(len(tokio), 0)
        self.assertEqual(tokio[0], ("Asia/Tokyo", "Tokio"))

        munich = find_tz_matches("München", sample_tzs)
        self.assertEqual(munich[0], ("Europe/Berlin", "München"))

        munich_en = find_tz_matches("munich", sample_tzs)
        self.assertEqual(munich_en[0], ("Europe/Berlin", "München"))

        osaka = find_tz_matches("Osaka", sample_tzs)
        self.assertEqual(osaka[0], ("Asia/Tokyo", "Osaka"))

        paris = find_tz_matches("Europe/Paris", sample_tzs)
        self.assertIn(("Europe/Paris", "Paris"), paris)


class ClockPomodoroStateTests(unittest.TestCase):
    def test_reset_pomodoro_from_running_work_cycle_preserves_settings(self):
        pomo = {
            "phase": "work",
            "cycle": 2,
            "work_mins": 45,
            "short_break_mins": 5,
            "long_break_mins": 15,
            "cycles_before_long": 4,
            "running": True,
            "end_epoch": 1_800_000_000,
            "remaining_secs": 420,
            "focus_dnd": True,
            "ringing": True,
            "fired_epoch": 1_799_999_990,
        }
        clock_state.reset_pomodoro(pomo)
        self.assertEqual(pomo["phase"], "work")
        self.assertEqual(pomo["cycle"], 1)
        self.assertFalse(pomo["running"])
        self.assertEqual(pomo["end_epoch"], 0)
        self.assertFalse(pomo["ringing"])
        self.assertEqual(pomo["fired_epoch"], 0)
        self.assertEqual(pomo["remaining_secs"], 2700)
        self.assertEqual(pomo["work_mins"], 45)
        self.assertEqual(pomo["cycles_before_long"], 4)
        self.assertTrue(pomo["focus_dnd"])

    def test_reset_pomodoro_from_breaks_returns_to_work_cycle_one(self):
        for break_phase in ("short_break", "long_break"):
            pomo = {
                "phase": break_phase,
                "cycle": 3,
                "work_mins": 25,
                "short_break_mins": 5,
                "long_break_mins": 15,
                "cycles_before_long": 4,
                "running": False,
                "end_epoch": 0,
                "remaining_secs": 120,
                "focus_dnd": False,
                "ringing": False,
                "fired_epoch": 0,
            }
            clock_state.reset_pomodoro(pomo)
            self.assertEqual(pomo["phase"], "work")
            self.assertEqual(pomo["cycle"], 1)
            self.assertEqual(pomo["remaining_secs"], 1500)


if __name__ == "__main__":
    unittest.main()
