#!/usr/bin/env python3
"""Unit tests for Secure Boot and AppArmor status detection helpers."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

from settings_modules import system as settings_system  # noqa: E402


class SettingsSecurityStatusTests(unittest.TestCase):
    def test_parse_sbctl_status_json_handles_real_schema_variants(self):
        enabled_payload = json.dumps({
            "installed": True,
            "setup_mode": False,
            "secure_boot": True,
        })
        self.assertEqual(
            settings_system._parse_sbctl_status_json(enabled_payload),
            ("enabled", True),
        )

        legacy_enabled_payload = json.dumps({
            "installed": True,
            "setup_mode": False,
            "enabled": True,
        })
        self.assertEqual(
            settings_system._parse_sbctl_status_json(legacy_enabled_payload),
            ("enabled", True),
        )

        setup_payload = json.dumps({
            "installed": False,
            "setup_mode": True,
            "secure_boot": False,
        })
        self.assertEqual(
            settings_system._parse_sbctl_status_json(setup_payload),
            ("setup", False),
        )

        disabled_payload = json.dumps({
            "installed": True,
            "setup_mode": False,
            "secure_boot": False,
        })
        self.assertEqual(
            settings_system._parse_sbctl_status_json(disabled_payload),
            ("disabled", False),
        )

        self.assertIsNone(settings_system._parse_sbctl_status_json(""))
        self.assertIsNone(settings_system._parse_sbctl_status_json("{bad json"))
        self.assertIsNone(settings_system._parse_sbctl_status_json("{}"))

    def test_read_efivar_secure_boot_reads_enabled_setup_and_disabled(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            self.assertIsNone(settings_system._read_efivar_secure_boot(tmpdir))

            sb_file = tmp / "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"
            sm_file = tmp / "SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c"

            sb_file.write_bytes(b"\x06\x00\x00\x00\x01")
            self.assertEqual(
                settings_system._read_efivar_secure_boot(tmpdir),
                ("enabled", True),
            )

            sb_file.write_bytes(b"\x06\x00\x00\x00\x00")
            sm_file.write_bytes(b"\x06\x00\x00\x00\x01")
            self.assertEqual(
                settings_system._read_efivar_secure_boot(tmpdir),
                ("setup", False),
            )

            sm_file.write_bytes(b"\x06\x00\x00\x00\x00")
            self.assertEqual(
                settings_system._read_efivar_secure_boot(tmpdir),
                ("disabled", False),
            )

    def test_is_apparmor_configured_for_next_boot(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            missing = str(tmp / "missing-kernel-params")
            self.assertFalse(settings_system._is_apparmor_configured_for_next_boot(missing))

            with_aa = tmp / "params-aa"
            with_aa.write_text("quiet lsm=landlock,yama,apparmor,bpf apparmor=1\n", encoding="utf-8")
            self.assertTrue(settings_system._is_apparmor_configured_for_next_boot(str(with_aa)))

            lsm_only = tmp / "params-lsm"
            lsm_only.write_text("quiet lsm=landlock,apparmor,bpf\n", encoding="utf-8")
            self.assertTrue(settings_system._is_apparmor_configured_for_next_boot(str(lsm_only)))

            without_aa = tmp / "params-no-aa"
            without_aa.write_text("quiet lsm=landlock,yama,bpf\n", encoding="utf-8")
            self.assertFalse(settings_system._is_apparmor_configured_for_next_boot(str(without_aa)))


if __name__ == "__main__":
    unittest.main()
