#!/usr/bin/env python3
"""Unit tests for Settings 1.0 release version, catalog check, and UI/backend paradox fixes."""

import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
SETTINGS_UI_DIR = REPO_ROOT / "experience" / "settings"

if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))
if str(SETTINGS_UI_DIR) not in sys.path:
    sys.path.insert(0, str(SETTINGS_UI_DIR))

import tokens as T  # noqa: E402
from settings_modules import audio as audio_mod  # noqa: E402

try:
    import gi  # noqa: E402

    gi.require_version("Gtk", "4.0")
    gi.require_version("Adw", "1")
    from gi.repository import Adw, Gtk  # noqa: E402
    from i18n import set_lang  # noqa: E402
    from pages import home as home_page  # noqa: E402

    Adw.init()
    HAS_GTK = True
except (ImportError, ValueError):
    Adw = Gtk = set_lang = home_page = None  # type: ignore[assignment]
    HAS_GTK = False


def _collect_label_texts(widget) -> list[str]:
    texts: list[str] = []
    if isinstance(widget, Gtk.Label):
        texts.append(widget.get_text())
    child = widget.get_first_child()
    while child is not None:
        texts.extend(_collect_label_texts(child))
        child = child.get_next_sibling()
    return texts


class _DummyWindow:
    view_mode = "live"

    def live_bind(self, _setter):
        pass

    def act(self, *_args):
        pass

    def navigate(self, *_args):
        pass


class SettingsAuditFixesTests(unittest.TestCase):
    def test_app_version_is_1_0_0(self):
        self.assertEqual(T.APP_VERSION, "1.0.0")
        nix_default = (SETTINGS_UI_DIR / "default.nix").read_text(encoding="utf-8")
        self.assertIn('version = "1.0.0";', nix_default)

    def test_catalog_check_passes_with_zero_errors(self):
        res = subprocess.run(
            [sys.executable, str(SETTINGS_UI_DIR / "catalog.py"), "--check"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(res.returncode, 0, res.stdout + res.stderr)

    @unittest.skipUnless(HAS_GTK, "GTK4/Libadwaita (gi) not installed")
    def test_home_hero_and_cpu_card_avoid_gen_prefix_and_load_percent_paradox(self):
        set_lang("de")
        status = {
            "osIdentity": {
                "os_name": "BalonixOS (NixOS Derivative)",
                "kernel": "6.18.65",
                "hostname": "balonix-desktop",
            },
            "nixos": {"generation": "Gen 336", "current_generation": 336},
            "hardware": {"cpu_temp_c": 49.6, "cpuLoad": "0.54"},
        }
        hero_labels = " | ".join(_collect_label_texts(home_page._hero(status)))
        self.assertIn("System-Stand #336", hero_labels)
        self.assertNotIn("#Gen", hero_labels)

        grid_labels = " | ".join(_collect_label_texts(home_page._status_grid(_DummyWindow(), status)))
        self.assertIn("Load 0.54", grid_labels)
        self.assertNotIn("0.54 %", grid_labels)

    def test_audio_surround_active_is_false_for_stereo(self):
        class _FakeAudioDomain:
            @staticmethod
            def get_status():
                return {
                    "volume": 0.2,
                    "volume_muted": False,
                    "mic_volume": 0.8,
                    "mic_muted": False,
                    "sinks": [],
                    "sources": [],
                    "surround_profile": "Stereo (Surround deaktiviert)",
                    "surround_active": True,
                }

            @staticmethod
            def get_active_surround_id():
                return "Stereo"

            @staticmethod
            def get_surround_profiles():
                return [{"id": "Stereo", "label": "Stereo (Surround deaktiviert)"}]

        with patch.object(audio_mod, "AudioDomain", _FakeAudioDomain), \
             patch.object(audio_mod, "get_clickclick_status", return_value={}), \
             patch.object(audio_mod, "run_cmd", return_value=""):
            res = audio_mod.get_audio_status()
        self.assertFalse(res["surround_active"])


if __name__ == "__main__":
    unittest.main()
