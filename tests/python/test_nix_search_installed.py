#!/usr/bin/env python3
"""Unit tests for Nix package installed-state detection in apps_ai."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

from settings_modules import apps_ai  # noqa: E402
from settings_modules.action_handlers import apps_ai as apps_ai_handlers  # noqa: E402


class NixSearchInstalledTests(unittest.TestCase):
    def test_nix_store_drv_base_parses_store_paths_and_non_store_paths(self):
        with patch("settings_modules.apps_ai.os.path.realpath", side_effect=lambda p: p):
            self.assertEqual(
                apps_ai._nix_store_drv_base("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-firefox-161.0/bin/firefox"),
                "firefox",
            )
            self.assertEqual(
                apps_ai._nix_store_drv_base("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-gimp-with-plugins-3.2.8/bin/gimp-3.2"),
                "gimp-with-plugins",
            )
            self.assertEqual(
                apps_ai._nix_store_drv_base("/nix/store/cccccccccccccccccccccccccccccccc-niri-unstable-2026-08-02/bin/niri"),
                "niri-unstable",
            )
            self.assertIsNone(apps_ai._nix_store_drv_base("/usr/bin/foo"))

    def test_pname_variants_do_not_falsely_show_installed_when_only_base_pkg_is_in_path(self):
        def fake_which(cmd):
            return "/run/current-system/sw/bin/firefox" if cmd == "firefox" else None

        def fake_realpath(p):
            if p == "/run/current-system/sw/bin/firefox":
                return "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-firefox-161.0/bin/firefox"
            return p

        with patch("settings_modules.apps_ai.shutil.which", side_effect=fake_which), \
             patch("settings_modules.apps_ai.os.path.realpath", side_effect=fake_realpath):
            self.assertEqual(apps_ai._is_nix_pkg_installed("firefox", "firefox", set()), (True, False))
            for variant in ("firefox-beta", "firefox-beta-bin", "firefox-esr", "firefox-esr-153", "firefox-mobile"):
                self.assertEqual(
                    apps_ai._is_nix_pkg_installed(variant, "firefox", set()),
                    (False, False),
                    f"{variant} must not be treated as installed",
                )

    def test_agent_pkgs_matches_exact_attr_not_pname(self):
        with patch("settings_modules.apps_ai.shutil.which", return_value=None):
            self.assertEqual(apps_ai._is_nix_pkg_installed("firefox", "firefox", {"firefox"}), (True, True))
            self.assertEqual(apps_ai._is_nix_pkg_installed("firefox-esr", "firefox", {"firefox"}), (False, False))

    def test_attr_with_different_binary_name_matches_store_derivation(self):
        def fake_which(cmd):
            return "/etc/profiles/per-user/balo/bin/gimp" if cmd == "gimp" else None

        def fake_realpath(p):
            if p == "/etc/profiles/per-user/balo/bin/gimp":
                return "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-gimp-with-plugins-3.2.8/bin/gimp-3.2"
            return p

        with patch("settings_modules.apps_ai.shutil.which", side_effect=fake_which), \
             patch("settings_modules.apps_ai.os.path.realpath", side_effect=fake_realpath):
            self.assertEqual(
                apps_ai._is_nix_pkg_installed("gimp-with-plugins", "gimp", set()),
                (True, False),
            )
            self.assertEqual(
                apps_ai._is_nix_pkg_installed("gimp", "gimp", set()),
                (False, False),
            )

    def test_get_cached_nix_search_results_recomputes_stale_installed_flags(self):
        stale = {
            "query": "firefox",
            "results": [
                {"attr": "firefox", "pname": "firefox", "isInstalled": False, "isAgentManaged": False},
                {"attr": "firefox-esr", "pname": "firefox", "isInstalled": True, "isAgentManaged": False},
                {"attr": "firefox-mobile", "pname": "firefox", "isInstalled": True, "isAgentManaged": False},
            ],
        }

        def fake_which(cmd):
            return "/run/current-system/sw/bin/firefox" if cmd == "firefox" else None

        def fake_realpath(p):
            if p == "/run/current-system/sw/bin/firefox":
                return "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-firefox-161.0/bin/firefox"
            return p

        with tempfile.TemporaryDirectory() as tmp:
            cache_path = os.path.join(tmp, "nix_search_results.json")
            with open(cache_path, "w", encoding="utf-8") as fh:
                json.dump(stale, fh)

            with patch.object(apps_ai, "NIX_SEARCH_RESULTS_FILE", cache_path), \
                 patch.object(apps_ai, "get_installed_agent_packages", return_value=[]), \
                 patch("settings_modules.apps_ai.shutil.which", side_effect=fake_which), \
                 patch("settings_modules.apps_ai.os.path.realpath", side_effect=fake_realpath):
                refreshed = apps_ai.get_cached_nix_search_results()

        by_attr = {r["attr"]: r for r in refreshed["results"]}
        self.assertTrue(by_attr["firefox"]["isInstalled"])
        self.assertFalse(by_attr["firefox-esr"]["isInstalled"])
        self.assertFalse(by_attr["firefox-mobile"]["isInstalled"])

    def test_install_and_uninstall_handlers_emit_valid_versioned_intents(self):
        captured = []

        def fake_run(cmd, **_kwargs):
            captured.append(cmd)
            return subprocess.CompletedProcess(cmd, 0)

        with patch("settings_modules.action_handlers.apps_ai.os.path.exists", return_value=True), \
             patch("settings_modules.action_handlers.apps_ai.subprocess.run", side_effect=fake_run):
            apps_ai_handlers._act_apps_nix_install(["blender"])
            apps_ai_handlers._act_apps_nix_uninstall(["blender"])

        self.assertEqual(len(captured), 2)
        orch = shutil.which("balonixos-orchestrator")
        for cmd, expected_skill in zip(captured, ("InstallApplications", "UninstallApplications")):
            idx = cmd.index("--harness-intent")
            raw_intent = cmd[idx + 1]
            payload = json.loads(raw_intent)
            self.assertEqual(payload["version"], "1")
            self.assertEqual(payload["skill"], expected_skill)
            self.assertEqual(payload["params"], {"apps": ["blender"], "scope": "user"})
            if orch:
                val = subprocess.run(
                    [orch, "--validate"],
                    input=raw_intent,
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                self.assertEqual(val.returncode, 0, val.stderr or val.stdout)
                parsed, _ = json.JSONDecoder().raw_decode(val.stdout.lstrip())
                self.assertTrue(parsed["valid"])


if __name__ == "__main__":
    unittest.main()
