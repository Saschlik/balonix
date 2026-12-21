#!/usr/bin/env python3
"""Unit tests for pure settings widget spec constructors and value helpers (no GTK)."""

import importlib.util
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
SETTINGS_DIR = REPO_ROOT / "experience" / "settings"
if str(SETTINGS_DIR) not in sys.path:
    sys.path.insert(0, str(SETTINGS_DIR))

_SPEC_PATH = SETTINGS_DIR / "widgets" / "spec.py"
_loader_spec = importlib.util.spec_from_file_location("settings_widgets_spec", _SPEC_PATH)
spec_mod = importlib.util.module_from_spec(_loader_spec)
_loader_spec.loader.exec_module(spec_mod)


class SettingsWidgetsSpecTests(unittest.TestCase):
    def test_spec_builders_preserve_fields(self):
        sw = spec_mod.switch("k.sw", "Title", description="Desc", value=True, action="act.sw", literal=True)
        self.assertEqual(sw["kind"], "switch")
        self.assertEqual(sw["action"], "act.sw")
        self.assertTrue(sw["literal"])

        sl = spec_mod.slider("k.sl", "Vol", min=0, max=1, step=0.05, display_scale=100, decimals=0, suffix=" %")
        self.assertEqual(sl["kind"], "slider")
        self.assertEqual(sl["display_scale"], 100)

    def test_val_handles_static_callable_and_exception(self):
        self.assertEqual(spec_mod._val(42, {}, 0), 42)
        self.assertEqual(spec_mod._val(None, {}, "fallback"), "fallback")
        self.assertEqual(spec_mod._val(lambda s: s["x"], {"x": 9}, 0), 9)
        self.assertEqual(spec_mod._val(lambda _s: 1 / 0, {}, "safe"), "safe")

    def test_args_supports_fixed_single_and_two_arg_callables(self):
        self.assertEqual(spec_mod._args({}, {}, "v", ("def",)), ("def",))
        self.assertEqual(spec_mod._args({"args": ["a", "b"]}, {}, "v", ()), ("a", "b"))
        self.assertEqual(spec_mod._args({"args": lambda s: (s["id"],)}, {"id": 7}, "v", ()), (7,))
        self.assertEqual(spec_mod._args({"args": lambda s, v: (s["id"], v)}, {"id": 7}, "new", ()), (7, "new"))

    def test_opts_and_enabled_resolution(self):
        opts = spec_mod._opts([("a", "Alpha"), "beta"], {})
        self.assertEqual(opts, [("a", "Alpha"), ("beta", "beta")])
        dyn_opts = spec_mod._opts(lambda s: s["items"], {"items": ["one"]})
        self.assertEqual(dyn_opts, [("one", "one")])

        self.assertTrue(spec_mod._enabled({"enabled": True}, {}))
        self.assertFalse(spec_mod._enabled({"enabled": lambda s: s["on"]}, {"on": False}))

    def test_format_value_locale_and_scaling(self):
        sl = spec_mod.slider("k", "t", min=0, max=1, step=0.05, display_scale=100, decimals=0, suffix=" %")
        with patch.object(spec_mod, "get_lang", return_value="de"):
            self.assertEqual(spec_mod.format_value(0.5, sl, 0.05), "50 %")
            sl_dec = spec_mod.slider("k", "t", min=0.5, max=2, step=0.1, suffix="×")
            self.assertEqual(spec_mod.format_value(1.25, sl_dec, 0.1), "1,25×")
        with patch.object(spec_mod, "get_lang", return_value="en"):
            self.assertEqual(spec_mod.format_value(1.25, sl_dec, 0.1), "1.25×")

    def test_button_badge_and_switch_secondary_action_fields(self):
        btn = spec_mod.button("k.btn", "blender", label="Install", badge="5.2.3", literal=True)
        self.assertEqual(btn["badge"], "5.2.3")

        sw = spec_mod.switch(
            "k.sw",
            "obsidian",
            value=True,
            action="nix_list_toggle",
            secondary_icon="user-trash-symbolic",
            secondary_action="nix_list_remove",
            secondary_args=("modules/06-apps/02-packages.nix", "balonix.personal.packages", "obsidian"),
            secondary_tooltip="Remove obsidian",
            secondary_style="destructive-action",
        )
        self.assertEqual(sw["secondary_icon"], "user-trash-symbolic")
        self.assertEqual(sw["secondary_action"], "nix_list_remove")
        self.assertEqual(
            sw["secondary_args"],
            ("modules/06-apps/02-packages.nix", "balonix.personal.packages", "obsidian"),
        )
        self.assertEqual(sw["secondary_tooltip"], "Remove obsidian")
        self.assertEqual(sw["secondary_style"], "destructive-action")


if __name__ == "__main__":
    unittest.main()
