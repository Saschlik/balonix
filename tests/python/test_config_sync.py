#!/usr/bin/env python3
"""Unit tests for BalonixOS 3-Way SHA-256 user-space config sync."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

import balonix_config_sync as cfg_sync  # noqa: E402


class ConfigSyncTests(unittest.TestCase):
    def test_fresh_seed_and_auto_update_when_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            os_cfg = Path(tmp) / "os-configs"
            user_cfg = Path(tmp) / "user-config"
            state_file = Path(tmp) / "state" / "managed-configs.json"

            (os_cfg / "btop").mkdir(parents=True)
            (os_cfg / "btop" / "btop.conf").write_text("theme = default\n", encoding="utf-8")
            (os_cfg / "starship.toml").write_text("add_newline = false\n", encoding="utf-8")

            stats1 = cfg_sync.sync_configs(
                str(os_cfg), str(user_cfg), str(state_file), items=("btop", "starship.toml")
            )
            self.assertEqual(stats1["seeded"], 2)
            self.assertEqual((user_cfg / "btop" / "btop.conf").read_text(encoding="utf-8"), "theme = default\n")
            self.assertEqual((user_cfg / "starship.toml").read_text(encoding="utf-8"), "add_newline = false\n")

            manifest = json.loads(state_file.read_text(encoding="utf-8"))
            self.assertIn("btop/btop.conf", manifest["files"])
            self.assertIn("starship.toml", manifest["files"])

            # Simulate OS update while user did NOT touch btop.conf or starship.toml
            (os_cfg / "btop" / "btop.conf").write_text("theme = material3\n", encoding="utf-8")
            (os_cfg / "starship.toml").write_text("add_newline = true\n", encoding="utf-8")

            stats2 = cfg_sync.sync_configs(
                str(os_cfg), str(user_cfg), str(state_file), items=("btop", "starship.toml")
            )
            self.assertEqual(stats2["updated"], 2)
            self.assertEqual((user_cfg / "btop" / "btop.conf").read_text(encoding="utf-8"), "theme = material3\n")
            self.assertEqual((user_cfg / "starship.toml").read_text(encoding="utf-8"), "add_newline = true\n")

    def test_user_modified_file_is_preserved_with_balonix_new(self):
        with tempfile.TemporaryDirectory() as tmp:
            os_cfg = Path(tmp) / "os-configs"
            user_cfg = Path(tmp) / "user-config"
            state_file = Path(tmp) / "state" / "managed-configs.json"

            os_cfg.mkdir(parents=True)
            (os_cfg / "starship.toml").write_text("format = v1\n", encoding="utf-8")
            cfg_sync.sync_configs(str(os_cfg), str(user_cfg), str(state_file), items=("starship.toml",))

            # User customizes starship.toml
            (user_cfg / "starship.toml").write_text("format = my_custom_prompt\n", encoding="utf-8")

            # OS updates starship.toml to v2
            (os_cfg / "starship.toml").write_text("format = v2\n", encoding="utf-8")
            stats = cfg_sync.sync_configs(str(os_cfg), str(user_cfg), str(state_file), items=("starship.toml",))

            self.assertEqual(stats["preserved_user"], 1)
            self.assertEqual((user_cfg / "starship.toml").read_text(encoding="utf-8"), "format = my_custom_prompt\n")
            self.assertEqual((user_cfg / "starship.toml.balonix-new").read_text(encoding="utf-8"), "format = v2\n")

    def test_legacy_os_symlinks_migrated_while_custom_symlinks_preserved(self):
        with tempfile.TemporaryDirectory() as tmp:
            os_cfg = Path(tmp) / "os-configs"
            user_cfg = Path(tmp) / "user-config"
            state_file = Path(tmp) / "state" / "managed-configs.json"
            custom_target = Path(tmp) / "my-dotfiles" / "yazi"

            (os_cfg / "btop").mkdir(parents=True)
            (os_cfg / "btop" / "btop.conf").write_text("color_theme = os\n", encoding="utf-8")
            (os_cfg / "yazi").mkdir(parents=True)
            (os_cfg / "yazi" / "yazi.toml").write_text("os_default = true\n", encoding="utf-8")

            custom_target.mkdir(parents=True)
            (custom_target / "yazi.toml").write_text("custom_user = true\n", encoding="utf-8")

            user_cfg.mkdir(parents=True)
            # Legacy OS symlink pointing into /etc/balonix/configs/... (even dangling in test)
            os.symlink("/etc/balonix/configs/btop", user_cfg / "btop")
            # Custom user symlink pointing to user's own dotfiles
            os.symlink(str(custom_target), user_cfg / "yazi")

            stats = cfg_sync.sync_configs(
                str(os_cfg), str(user_cfg), str(state_file), items=("btop", "yazi")
            )
            self.assertEqual(stats["migrated"], 1)
            self.assertEqual(stats["skipped_custom_symlink"], 1)

            self.assertFalse(os.path.islink(user_cfg / "btop"))
            self.assertTrue((user_cfg / "btop" / "btop.conf").is_file())
            self.assertEqual((user_cfg / "btop" / "btop.conf").read_text(encoding="utf-8"), "color_theme = os\n")

            self.assertTrue(os.path.islink(user_cfg / "yazi"))
            self.assertEqual((user_cfg / "yazi" / "yazi.toml").read_text(encoding="utf-8"), "custom_user = true\n")


if __name__ == "__main__":
    unittest.main()
