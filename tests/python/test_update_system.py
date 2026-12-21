#!/usr/bin/env python3
"""Tests for the BalonixOS 2-layer update system and installer templates."""

import io
import json
import subprocess
import sys
import tempfile
import types
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, patch

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
SETTINGS_UI_DIR = REPO_ROOT / "experience" / "settings"

for p in (str(DESKTOP_APPS_DIR), str(SETTINGS_UI_DIR)):
    if p not in sys.path:
        sys.path.insert(0, p)

try:
    from gi.repository import GLib as _  # noqa: F401
except ImportError:
    gi_stub = types.ModuleType("gi")
    gi_repo = types.ModuleType("gi.repository")
    glib_stub = types.SimpleNamespace(idle_add=lambda fn: fn())
    gi_repo.GLib = glib_stub
    gi_stub.repository = gi_repo
    sys.modules["gi"] = gi_stub
    sys.modules["gi.repository"] = gi_repo

import backend as settings_backend  # noqa: E402
from settings_modules.action_handlers import system_nix  # noqa: E402


class UpdateSystemTests(unittest.TestCase):
    def test_check_flake_balonix_github_update_available_and_uptodate(self):
        lock_payload = {
            "nodes": {
                "balonix": {
                    "locked": {
                        "lastModified": 1796549284,
                        "owner": "Saschlik",
                        "repo": "balonix",
                        "rev": "aaaaaaa111111111111111111111111111111111",
                        "type": "github",
                    },
                    "original": {
                        "owner": "Saschlik",
                        "ref": "alpha",
                        "repo": "balonix",
                        "type": "github",
                    },
                },
                "root": {"inputs": {"balonix": "balonix"}},
            },
            "version": 7,
        }
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "flake.lock").write_text(json.dumps(lock_payload), encoding="utf-8")

            up_diff = subprocess.CompletedProcess(
                ["git"], 0, stdout="bbbbbbb222222222222222222222222222222222\trefs/heads/alpha\n", stderr=""
            )
            with patch("backend.subprocess.run", return_value=up_diff) as mock_run:
                res = settings_backend._check_flake_balonix_update(tmp)
                self.assertEqual(res["update_mode"], "2-layer-remote")
                self.assertEqual(res["locked_rev"], "aaaaaaa")
                self.assertEqual(res["upstream_rev"], "bbbbbbb")
                self.assertTrue(res["os_update_available"])
                self.assertEqual(res["os_lock_behind"], 1)
                mock_run.assert_called_once()

            up_same = subprocess.CompletedProcess(
                ["git"], 0, stdout="aaaaaaa111111111111111111111111111111111\trefs/heads/alpha\n", stderr=""
            )
            with patch("backend.subprocess.run", return_value=up_same):
                res_same = settings_backend._check_flake_balonix_update(tmp)
                self.assertEqual(res_same["update_mode"], "2-layer-remote")
                self.assertFalse(res_same["os_update_available"])
                self.assertEqual(res_same["os_lock_behind"], 0)

    def test_check_flake_balonix_local_dev_git_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            os_repo = Path(tmp) / "os-repo"
            personal_repo = Path(tmp) / "personal-repo"
            (os_repo / ".git").mkdir(parents=True)
            personal_repo.mkdir(parents=True)

            lock_payload = {
                "nodes": {
                    "balonix": {
                        "locked": {
                            "lastModified": 1796549284,
                            "ref": "alpha",
                            "rev": "1111111000000000000000000000000000000000",
                            "type": "git",
                            "url": f"file://{os_repo}",
                        },
                        "original": {
                            "ref": "alpha",
                            "type": "git",
                            "url": f"file://{os_repo}",
                        },
                    },
                    "root": {"inputs": {"balonix": "balonix"}},
                },
                "version": 7,
            }
            (personal_repo / "flake.lock").write_text(json.dumps(lock_payload), encoding="utf-8")

            side_effects = [
                subprocess.CompletedProcess(["git"], 0, stdout="ref\n", stderr=""),
                subprocess.CompletedProcess(["git"], 0, stdout="2222222000000000000000000000000000000000\n", stderr=""),
                subprocess.CompletedProcess(["git"], 0, stdout="3\n", stderr=""),
            ]
            with patch("backend.subprocess.run", side_effect=side_effects):
                res = settings_backend._check_flake_balonix_update(str(personal_repo))
            self.assertEqual(res["update_mode"], "2-layer-dev")
            self.assertEqual(res["locked_rev"], "1111111")
            self.assertEqual(res["upstream_rev"], "2222222")
            self.assertTrue(res["os_update_available"])
            self.assertEqual(res["os_lock_behind"], 3)

    def test_act_system_update_os_returns_clean_json_without_stdout_leak(self):
        buf = io.StringIO()
        fake_status = {"ok": True}
        with patch.object(system_nix.shutil, "which", return_value="/run/current-system/sw/bin/balonix-update"), \
             patch.object(system_nix.subprocess, "Popen", return_value=MagicMock()) as mock_popen, \
             patch.object(system_nix, "get_full_status", return_value=fake_status), \
             redirect_stdout(buf):
            ok = system_nix._act_system_update_os([])

        self.assertTrue(ok)
        parsed = json.loads(buf.getvalue())
        self.assertIn("BalonixOS-Update", parsed["_toast"])
        mock_popen.assert_called_once()
        cmd_arg_idx = mock_popen.call_args.args[0].index("--cmd") + 1
        self.assertIn("--auto", mock_popen.call_args.args[0][cmd_arg_idx])
        kwargs = mock_popen.call_args.kwargs
        self.assertEqual(kwargs.get("stdout"), system_nix.subprocess.DEVNULL)
        self.assertEqual(kwargs.get("stderr"), system_nix.subprocess.DEVNULL)

    def test_installer_generates_universal_two_layer_personal_flake(self):
        installer = (REPO_ROOT / "platform" / "installer" / "scripts" / "balonix-install").read_text(encoding="utf-8")
        forbidden_home = "/home/" + "balo"
        self.assertIn('TARGET_PERSONAL="${USER_HOME_MNT}/balonix-personal"', installer)
        self.assertIn('url = "github:Saschlik/balonix/alpha";', installer)
        self.assertIn('balonix.personal.repoPath = "/etc/balonix";', installer)
        self.assertIn('balonix.personal.personalRepoPath = "/etc/balonix-personal";', installer)
        self.assertIn("$TARGET_PERSONAL/settings/overrides", installer)
        self.assertIn("settings/overrides/niri.kdl", installer)
        self.assertIn("settings/overrides/ghostty.conf", installer)
        self.assertNotIn(forbidden_home, installer)

    def test_core_nix_modules_have_no_hardcoded_personal_username(self):
        forbidden_home = "/home/" + "balo"
        for rel in (
            "system/core/repo-location.nix",
            "system/core/balonix-cli.nix",
            "system/core/compat.nix",
            "system/security/boot-verify.nix",
        ):
            content = (REPO_ROOT / rel).read_text(encoding="utf-8")
            self.assertNotIn(forbidden_home, content, f"Hardcoded username found in {rel}")

    def test_enterprise_overrides_and_abi_modules_are_wired(self):
        self.assertTrue((REPO_ROOT / "system/core/compat.nix").is_file())
        self.assertTrue((REPO_ROOT / "system/security/boot-verify.nix").is_file())
        self.assertTrue((REPO_ROOT / "docs/adr/0021-enterprise-update-architecture.md").is_file())

        ghostty_cfg = (REPO_ROOT / "configs/ghostty/config").read_text(encoding="utf-8")
        self.assertIn("config-file = ?~/.config/balonix/overrides/ghostty.conf", ghostty_cfg)

        niri_cfg = (REPO_ROOT / "configs/niri/config.kdl").read_text(encoding="utf-8")
        self.assertIn('include "source/user-overrides.kdl"', niri_cfg)

        bash_cfg = (REPO_ROOT / "configs/bash/balonix.bashrc").read_text(encoding="utf-8")
        self.assertIn(".config/balonix/overrides/bashrc", bash_cfg)

        fish_cfg = (REPO_ROOT / "configs/fish/conf.d/balonix.fish").read_text(encoding="utf-8")
        self.assertIn(".config/balonix/overrides/config.fish", fish_cfg)

        astal_app = (REPO_ROOT / "configs/astal/app.ts").read_text(encoding="utf-8")
        self.assertIn("astal-override.css", astal_app)

    def test_closed_userspace_gaps_and_contract_ci_fixture(self):
        repo_loc = (REPO_ROOT / "system/core/repo-location.nix").read_text(encoding="utf-8")
        self.assertIn("matugen|niri|clickclick|font.conf", repo_loc)
        self.assertIn("$runtime/configs/clickclick", repo_loc)
        self.assertIn("$runtime/configs/font.conf", repo_loc)

        bash_cfg = (REPO_ROOT / "configs/bash/balonix.bashrc").read_text(encoding="utf-8")
        self.assertIn("overrides/starship.toml", bash_cfg)
        self.assertLess(bash_cfg.index("overrides/starship.toml"), bash_cfg.index("matugen/generated/starship.toml"))

        fish_cfg = (REPO_ROOT / "configs/fish/conf.d/balonix.fish").read_text(encoding="utf-8")
        self.assertIn("overrides/starship.toml", fish_cfg)
        self.assertLess(fish_cfg.index("overrides/starship.toml"), fish_cfg.index("matugen/generated/starship.toml"))

        contract_flake = REPO_ROOT / "tests/contracts/v1_0_personal_flake/flake.nix"
        self.assertTrue(contract_flake.is_file())
        ci_yml = (REPO_ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        self.assertIn("tests/contracts/v1_0_personal_flake", ci_yml)


if __name__ == "__main__":
    unittest.main()
