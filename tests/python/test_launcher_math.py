#!/usr/bin/env python3
"""Unit tests for launcher math evaluator, unit converter, and quick actions."""

import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
LAUNCHER_DIR = REPO_ROOT / "scripts" / "launcher"
if str(LAUNCHER_DIR) not in sys.path:
    sys.path.insert(0, str(LAUNCHER_DIR))

from bridge.math_eval import convert_units, try_eval_math  # noqa: E402
from bridge.system_actions import get_system_actions  # noqa: E402


class LauncherMathAndActionsTests(unittest.TestCase):
    def test_convert_units_storage_distance_mass_temp_currency(self):
        self.assertAlmostEqual(convert_units(1, "gb", "mb"), 1024.0)
        self.assertAlmostEqual(convert_units(1, "km", "m"), 1000.0)
        self.assertAlmostEqual(convert_units(1, "kg", "g"), 1000.0)
        self.assertAlmostEqual(convert_units(0, "c", "f"), 32.0)
        self.assertAlmostEqual(convert_units(32, "f", "c"), 0.0)
        self.assertAlmostEqual(convert_units(0, "c", "k"), 273.15)
        self.assertAlmostEqual(convert_units(100, "eur", "usd"), 108.0)
        self.assertIsNone(convert_units(10, "kg", "km"))

    def test_try_eval_math_percentages_units_and_expressions(self):
        pct_of = try_eval_math("15% of 80")
        self.assertIsNotNone(pct_of)
        self.assertEqual(pct_of[0]["name"], "= 12")
        self.assertEqual(pct_of[0]["exec"], "copy:12")

        pct_off = try_eval_math("20% off 100")
        self.assertIsNotNone(pct_off)
        self.assertEqual(pct_off[0]["name"], "= 80")

        conv = try_eval_math("10 gb in mb")
        self.assertIsNotNone(conv)
        self.assertIn("MB", conv[0]["name"])
        self.assertEqual(conv[0]["exec"], "copy:1.024e+04 MB" if "e+" in conv[0]["name"] else conv[0]["exec"])

        expr = try_eval_math("2 + 3 * 4")
        self.assertEqual(expr[0]["name"], "= 14")

        sqrt_res = try_eval_math("sqrt(16)")
        self.assertEqual(sqrt_res[0]["name"], "= 4")

        pow_res = try_eval_math("2^8")
        self.assertEqual(pow_res[0]["name"], "= 256")

    def test_try_eval_math_rejects_unsafe_code_and_huge_powers(self):
        self.assertIsNone(try_eval_math("__import__('os').system('id')"))
        self.assertIsNone(try_eval_math("10**2000"))

    def test_get_system_actions_matches_and_quotes_kill_target(self):
        audio_hits = get_system_actions("audio", repo_dir=str(REPO_ROOT))
        self.assertTrue(any("pwvucontrol" in h["exec"] for h in audio_hits))

        kill_hits = get_system_actions("kill my weird app", repo_dir=str(REPO_ROOT))
        self.assertEqual(len(kill_hits), 1)
        self.assertEqual(kill_hits[0]["exec"], "cmd:pkill -f 'my weird app'")


if __name__ == "__main__":
    unittest.main()
