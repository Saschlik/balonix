#!/usr/bin/env python3
"""Unit tests for agent declarative Nix package mutator (apply_change.py)."""

import importlib.util
import io
import os
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
APPLY_CHANGE_PATH = REPO_ROOT / "system" / "llm-agent" / "scripts" / "apply_change.py"

_spec = importlib.util.spec_from_file_location("apply_change", APPLY_CHANGE_PATH)
apply_change = importlib.util.module_from_spec(_spec)
assert _spec.loader is not None
_spec.loader.exec_module(apply_change)


class ApplyChangeTests(unittest.TestCase):
    def test_resolve_user_packages_file_precedence(self):
        with tempfile.TemporaryDirectory() as tmp:
            os_repo = os.path.join(tmp, "os")
            personal_repo = os.path.join(tmp, "personal")
            os.makedirs(os.path.join(os_repo, "system", "llm-agent"), exist_ok=True)
            os.makedirs(os.path.join(personal_repo, "settings", "modules", "06-apps"), exist_ok=True)

            personal_nix = os.path.join(personal_repo, "settings", "personal.nix")
            mod_packages = os.path.join(personal_repo, "settings", "modules", "06-apps", "02-packages.nix")
            with open(personal_nix, "w", encoding="utf-8") as fh:
                fh.write("{ ... }: {}\n")

            with patch.dict(os.environ, {"BALONIX_PERSONAL_REPO": personal_repo}):
                self.assertEqual(apply_change._resolve_user_packages_file(os_repo), personal_nix)

                with open(mod_packages, "w", encoding="utf-8") as fh:
                    fh.write("{ ... }: {}\n")
                self.assertEqual(apply_change._resolve_user_packages_file(os_repo), mod_packages)

    def test_find_pkg_list_bounds_variants(self):
        marker_text = (
            "{ pkgs, ... }:\n{\n  balonix.personal.packages = with pkgs; [\n"
            "    ripgrep\n"
            "    # ── Agent-installed packages (end)\n  ];\n}\n"
        )
        pos, indent = apply_change._find_pkg_list_bounds(marker_text)
        self.assertGreater(pos, 0)
        self.assertEqual(indent, "    ")
        self.assertTrue(marker_text[pos:].lstrip().startswith("# ── Agent-installed packages (end)"))

        plain_text = "{\n  balonix.personal.packages = with pkgs; [\n    fd\n  ];\n}\n"
        pos2, indent2 = apply_change._find_pkg_list_bounds(plain_text)
        self.assertGreater(pos2, 0)
        self.assertEqual(indent2, "    ")

        sys_text = "{\n  environment.systemPackages = with pkgs; [\n      git\n  ];\n}\n"
        pos3, _ = apply_change._find_pkg_list_bounds(sys_text)
        self.assertGreater(pos3, 0)

        missing_pos, _ = apply_change._find_pkg_list_bounds("{ pkgs }: {}")
        self.assertEqual(missing_pos, -1)

    def test_apply_install_rejects_malformed_package_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            for bad_name in ("", "; rm -rf /", "../evil", "-leading-dash", "foo bar"):
                with self.subTest(bad_name=bad_name):
                    with redirect_stderr(io.StringIO()):
                        with self.assertRaises(SystemExit) as ctx:
                            apply_change.apply_install([bad_name], "user", tmp)
                    self.assertEqual(ctx.exception.code, 1)


if __name__ == "__main__":
    unittest.main()
