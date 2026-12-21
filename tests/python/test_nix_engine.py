#!/usr/bin/env python3
"""Unit tests for the Nix <-> GUI parser and list mutation guards in nix_engine."""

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
SETTINGS_UI_DIR = REPO_ROOT / "experience" / "settings"

if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))
if str(SETTINGS_UI_DIR) not in sys.path:
    sys.path.insert(0, str(SETTINGS_UI_DIR))

from settings_modules import nix_engine  # noqa: E402

try:
    import nix_sections  # noqa: E402
    HAS_GI = True
except (ImportError, ValueError):
    nix_sections = None  # type: ignore[assignment]
    HAS_GI = False


class NixEngineTests(unittest.TestCase):
    def test_multiline_write_text_dir_is_single_complex_item_and_no_false_schema_desc(self):
        nix_src = """\
# @section title="Grafiktablett" icon="input-tablet-symbolic"
{ config, pkgs, lib, ... }:

{
  balonix.hardware.tablet.enable = true;

  services.udev.packages = [
    (pkgs.writeTextDir "etc/udev/rules.d/69-wacom-hidraw.rules" ''
      SUBSYSTEM=="hidraw", ATTRS{idVendor}=="056a", TAG+="uaccess"
    '')
  ];
}
"""
        schema = nix_engine._load_schema()
        with tempfile.TemporaryDirectory() as tmp:
            fpath = os.path.join(tmp, "02-tablet.nix")
            with open(fpath, "w", encoding="utf-8") as fh:
                fh.write(nix_src)
            sec = nix_engine.parse_nix_file(fpath, "modules/03-devices/02-tablet.nix", schema)

        blocks = {b["attr"]: b for b in sec["blocks"]}
        self.assertIn("services.udev.packages", blocks)
        udev = blocks["services.udev.packages"]
        self.assertEqual(udev["kind"], "nix_list")
        self.assertTrue(udev["readonly"])
        self.assertNotIn("Benutzer-GUI-Paketen", udev["desc"])

        items = udev["items"]
        self.assertEqual(len(items), 1)
        self.assertTrue(items[0]["complex"])
        self.assertTrue(items[0]["enabled"])
        self.assertIn("pkgs.writeTextDir", items[0]["value"])
        self.assertIn("69-wacom-hidraw.rules", items[0]["value"])
        self.assertNotIn("')", items[0]["value"])
        self.assertNotIn('")', items[0]["value"])

    def test_load_schema_uses_exact_full_paths(self):
        schema = nix_engine._load_schema()
        self.assertIn("balonix.personal.packages", schema)
        self.assertEqual(schema["balonix.personal.packages"]["kind"], "nix_list")
        self.assertIn("Benutzer-GUI-Paketen", schema["balonix.personal.packages"]["desc"])

        self.assertIn("balonix.hardware.tablet.enable", schema)
        self.assertIn("Grafiktablett", schema["balonix.hardware.tablet.enable"]["desc"])

        self.assertIn("balonix.immune.closureScanner.enable", schema)
        self.assertNotEqual(
            schema["balonix.hardware.tablet.enable"]["desc"],
            schema["balonix.immune.closureScanner.enable"]["desc"],
        )

        self.assertNotIn("services.udev.packages", schema)
        self.assertNotIn("packages", schema)

    def test_simple_list_items_preserve_interpolations_comments_and_quotes(self):
        nix_src = """\
{ config, pkgs, inputs, ... }:

{
  # @widget nix_list item_kind="pkg"
  balonix.personal.packages = with pkgs; [
    inputs.antigravity-nix.packages.${pkgs.stdenv.hostPlatform.system}.default
    # obsidian
    "cjpalhdlnbpafiamejdnhcphjbkeiagm" # uBlock Origin
    "foo#bar"
    8080
    # normal prose comment with spaces
  ];
}
"""
        with tempfile.TemporaryDirectory() as tmp:
            fpath = os.path.join(tmp, "02-packages.nix")
            with open(fpath, "w", encoding="utf-8") as fh:
                fh.write(nix_src)
            sec = nix_engine.parse_nix_file(fpath, "modules/06-apps/02-packages.nix", {})

        blk = sec["blocks"][0]
        self.assertFalse(blk["readonly"])
        items = blk["items"]
        self.assertEqual(
            items,
            [
                {
                    "value": "inputs.antigravity-nix.packages.${pkgs.stdenv.hostPlatform.system}.default",
                    "enabled": True,
                    "complex": False,
                },
                {"value": "obsidian", "enabled": False, "complex": False},
                {"value": "cjpalhdlnbpafiamejdnhcphjbkeiagm", "enabled": True, "complex": False},
                {"value": "foo#bar", "enabled": True, "complex": False},
                {"value": "8080", "enabled": True, "complex": False},
            ],
        )

    def test_mixed_list_guards_toggle_and_remove_against_complex_expressions(self):
        nix_src = """\
{ pkgs, ... }:

{
  # @widget nix_list item_kind="pkg"
  balonix.personal.packages = [
    obsidian
    (pkgs.hello.override {
      stdenv = pkgs.clangStdenv;
    })
  ];
}
"""
        with tempfile.TemporaryDirectory() as tmp:
            settings_dir = os.path.join(tmp, "personal", "settings")
            mod_dir = os.path.join(settings_dir, "modules", "06-apps")
            os.makedirs(mod_dir, exist_ok=True)
            rel_path = os.path.join("modules", "06-apps", "02-packages.nix")
            fpath = os.path.join(settings_dir, rel_path)
            with open(fpath, "w", encoding="utf-8") as fh:
                fh.write(nix_src)

            sec = nix_engine.parse_nix_file(fpath, rel_path, {})
            blk = sec["blocks"][0]
            self.assertFalse(blk["readonly"])
            self.assertEqual(len(blk["items"]), 2)
            self.assertFalse(blk["items"][0]["complex"])
            self.assertTrue(blk["items"][1]["complex"])
            complex_summary = blk["items"][1]["value"]

            os_dir = os.path.join(tmp, "os")
            os.makedirs(os_dir, exist_ok=True)
            real_run = nix_engine.subprocess.run

            def _ci_safe_run(cmd, *args, **kwargs):
                if isinstance(cmd, (list, tuple)) and cmd and cmd[0] == "nix-instantiate" and not shutil.which("nix-instantiate"):
                    return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")
                return real_run(cmd, *args, **kwargs)

            with patch.object(nix_engine, "SETTINGS_DIR", settings_dir), \
                 patch.object(nix_engine, "BALONIX_DIR", os_dir), \
                 patch.object(nix_engine, "BALONIX_PERSONAL_DIR", os.path.join(tmp, "personal")), \
                 patch.object(nix_engine.subprocess, "run", side_effect=_ci_safe_run), \
                 patch.object(nix_engine.state, "push_undo"):
                res_toggle = nix_engine.toggle_nix_list_item(rel_path, "balonix.personal.packages", complex_summary)
                self.assertFalse(res_toggle["ok"])

                res_inner = nix_engine.remove_nix_list_item(rel_path, "balonix.personal.packages", "stdenv = pkgs.clangStdenv;")
                self.assertFalse(res_inner["ok"])

                with open(fpath, "r", encoding="utf-8") as fh:
                    self.assertEqual(fh.read(), nix_src)

                res_ok = nix_engine.toggle_nix_list_item(rel_path, "balonix.personal.packages", "obsidian")
                self.assertTrue(res_ok["ok"])
                with open(fpath, "r", encoding="utf-8") as fh:
                    updated = fh.read()
                self.assertIn("# obsidian", updated)
                self.assertIn("stdenv = pkgs.clangStdenv;", updated)

    def test_readonly_multiline_statement_is_skipped_completely(self):
        nix_src = """\
{ pkgs, ... }:

{
  # @readonly
  hardware.printers.ensurePrinters = [
    {
      name = "HP";
      description = "Printer";
    }
  ];

  balonix.hardware.tablet.enable = true;
}
"""
        with tempfile.TemporaryDirectory() as tmp:
            fpath = os.path.join(tmp, "03-printer.nix")
            with open(fpath, "w", encoding="utf-8") as fh:
                fh.write(nix_src)
            sec = nix_engine.parse_nix_file(fpath, "modules/03-devices/03-printer.nix", {})

        self.assertEqual([b["attr"] for b in sec["blocks"]], ["balonix.hardware.tablet.enable"])

    @unittest.skipUnless(HAS_GI, "PyGObject (gi) not installed")
    def test_nix_sections_renders_readonly_complex_list_as_info_only(self):
        blk = {
            "attr": "services.udev.packages",
            "rel_path": "modules/03-devices/02-tablet.nix",
            "title": "Services · Udev · Packages",
            "desc": "",
            "icon": "preferences-other-symbolic",
            "kind": "nix_list",
            "item_kind": "str",
            "readonly": True,
            "items": [
                {
                    "value": '(pkgs.writeTextDir "etc/udev/rules.d/69-wacom-hidraw.rules" …)',
                    "enabled": True,
                    "complex": True,
                }
            ],
        }
        spec = nix_sections._block_to_spec(blk, 0, 0)
        self.assertEqual(spec["kind"], "expander")
        rows = spec["rows"]
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["kind"], "info")
        self.assertTrue(rows[0]["mono"])
        self.assertTrue(rows[0]["literal"])
        self.assertFalse(any(r["kind"] in ("switch", "button", "entry") for r in rows))

    @unittest.skipUnless(HAS_GI, "PyGObject (gi) not installed")
    def test_nix_sections_renders_simple_list_items_as_single_rows_with_secondary_remove(self):
        blk = {
            "attr": "balonix.personal.packages",
            "rel_path": "modules/06-apps/02-packages.nix",
            "title": "Installierte Benutzer-Pakete",
            "desc": "Liste",
            "icon": "package-x-generic-symbolic",
            "kind": "nix_list",
            "item_kind": "pkg",
            "readonly": False,
            "items": [
                {"value": "obsidian", "enabled": True, "complex": False},
                {"value": "gimp-with-plugins", "enabled": False, "complex": False},
            ],
        }
        spec = nix_sections._block_to_spec(blk, 0, 0)
        self.assertEqual(spec["kind"], "expander")
        rows = spec["rows"]
        self.assertEqual(len(rows), 3)
        self.assertEqual([r["kind"] for r in rows], ["switch", "switch", "entry"])
        self.assertEqual(rows[0]["secondary_action"], "nix_list_remove")
        self.assertEqual(rows[0]["secondary_icon"], "user-trash-symbolic")
        self.assertEqual(rows[1]["secondary_action"], "nix_list_remove")


if __name__ == "__main__":
    unittest.main()
