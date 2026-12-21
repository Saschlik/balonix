#!/usr/bin/env python3
"""Unit tests for modularized settings action handlers and pure helpers."""

import ast
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

from settings_modules import actions, common  # noqa: E402
from settings_modules.action_handlers import ACTION_HANDLERS  # noqa: E402
from settings_modules.action_handlers import helpers  # noqa: E402


class SettingsActionsTests(unittest.TestCase):
    def test_registry_covers_entire_catalog_and_all_handlers_callable(self):
        self.assertGreaterEqual(len(ACTION_HANDLERS), 150)
        for name, fn in ACTION_HANDLERS.items():
            self.assertTrue(callable(fn), f"Handler {name} is not callable")

        catalog_path = REPO_ROOT / "state" / "generated" / "catalog.json"
        if catalog_path.exists():
            with open(catalog_path, "r", encoding="utf-8") as fh:
                entries = json.load(fh)["entries"]
        else:
            settings_dir = str(REPO_ROOT / "experience" / "settings")
            if settings_dir not in sys.path:
                sys.path.insert(0, settings_dir)
            import catalog as settings_catalog  # noqa: E402
            entries = settings_catalog.build()["entries"]

        registered = actions.list_registered_actions()
        missing = [
            e["id"]
            for e in entries
            if not e["id"].startswith("internal:") and e["id"] not in registered
        ]
        self.assertEqual(missing, [], f"Missing catalog action handlers: {missing}")

    def test_unknown_action_does_not_raise_and_prints_status_json(self):
        buf = io.StringIO()
        with patch.object(actions, "get_full_status", return_value={"ok": True}):
            with redirect_stdout(buf):
                actions.handle_action("__nonexistent_test_action__", [])
        self.assertEqual(json.loads(buf.getvalue()), {"ok": True})

    def test_resolve_open_config_path_redirects_and_blocks_traversal(self):
        with tempfile.TemporaryDirectory() as tmp:
            balonix_dir = os.path.join(tmp, "os")
            personal_dir = os.path.join(tmp, "personal")
            settings_dir = os.path.join(personal_dir, "settings")
            os.makedirs(os.path.join(balonix_dir, "settings"), exist_ok=True)
            os.makedirs(settings_dir, exist_ok=True)
            personal_cfg = os.path.join(settings_dir, "keybinds.kdl")
            with open(personal_cfg, "w", encoding="utf-8") as fh:
                fh.write("// personal\n")

            with patch.object(helpers, "BALONIX_DIR", balonix_dir), \
                 patch.object(helpers, "BALONIX_PERSONAL_DIR", personal_dir), \
                 patch.object(helpers, "SETTINGS_DIR", settings_dir), \
                 patch.object(helpers, "HOME_DIR", tmp):
                resolved = helpers._resolve_open_config_path(
                    os.path.join(balonix_dir, "settings", "keybinds.kdl")
                )
                self.assertEqual(resolved, os.path.normpath(personal_cfg))

                # Path traversal escaping settings/ must NOT resolve into personal settings
                traversal = os.path.join(balonix_dir, "settings", "..", "flake.nix")
                self.assertEqual(
                    helpers._resolve_open_config_path(traversal),
                    traversal,
                )

    def test_ensure_writable_mimeapps_replaces_symlink_preserving_content(self):
        with tempfile.TemporaryDirectory() as tmp:
            xdg_cfg = os.path.join(tmp, ".config")
            os.makedirs(xdg_cfg, exist_ok=True)
            store_target = os.path.join(tmp, "store-mimeapps.list")
            with open(store_target, "w", encoding="utf-8") as fh:
                fh.write("[Default Applications]\ntext/plain=nvim.desktop\n")
            mime_link = os.path.join(xdg_cfg, "mimeapps.list")
            os.symlink(store_target, mime_link)

            with patch.dict(os.environ, {"XDG_CONFIG_HOME": xdg_cfg}), \
                 patch.object(helpers, "HOME_DIR", tmp):
                helpers._ensure_writable_mimeapps()

            self.assertFalse(os.path.islink(mime_link))
            self.assertTrue(os.path.isfile(mime_link))
            with open(mime_link, "r", encoding="utf-8") as fh:
                self.assertIn("nvim.desktop", fh.read())

    def test_mutate_persona_reads_fallback_and_writes_user_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            balonix_dir = os.path.join(tmp, "os")
            os.makedirs(os.path.join(balonix_dir, "settings"), exist_ok=True)
            fallback_file = os.path.join(balonix_dir, "settings", "ai_persona.json")
            with open(fallback_file, "w", encoding="utf-8") as fh:
                json.dump({"language": "de", "talents": {"search": True}}, fh)

            user_file = os.path.join(tmp, "personal", "settings", "ai_persona.json")
            with patch.object(helpers, "BALONIX_DIR", balonix_dir), \
                 patch.object(helpers, "USER_PERSONA_FILE", user_file):
                helpers._mutate_persona(lambda p: p.__setitem__("language", "en"))

            with open(user_file, "r", encoding="utf-8") as fh:
                written = json.load(fh)
            self.assertEqual(written["language"], "en")
            self.assertTrue(written["talents"]["search"])

    def test_unique_paths_deduplicates_symlink_to_same_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            real_file = os.path.join(tmp, "target.kdl")
            link_file = os.path.join(tmp, "alias.kdl")
            with open(real_file, "w", encoding="utf-8") as fh:
                fh.write("layout {}\n")
            os.symlink(real_file, link_file)

            deduped = common.unique_paths(real_file, link_file)
            self.assertEqual(deduped, [real_file])

    def test_action_handlers_capture_or_silence_subprocess_stdout(self):
        handlers_dir = DESKTOP_APPS_DIR / "settings_modules" / "action_handlers"
        uncaptured = []
        for py_file in sorted(handlers_dir.glob("*.py")):
            tree = ast.parse(py_file.read_text(encoding="utf-8"), filename=str(py_file))
            for node in ast.walk(tree):
                if not isinstance(node, ast.Call):
                    continue
                func = node.func
                if (
                    isinstance(func, ast.Attribute)
                    and isinstance(func.value, ast.Name)
                    and func.value.id == "subprocess"
                    and func.attr in ("run", "Popen")
                ):
                    kw_names = {kw.arg for kw in node.keywords if kw.arg}
                    if "capture_output" not in kw_names and "stdout" not in kw_names:
                        uncaptured.append(f"{py_file.name}:{node.lineno} subprocess.{func.attr}")
        self.assertEqual(uncaptured, [], f"Uncaptured subprocess stdout leaks into JSON API: {uncaptured}")


if __name__ == "__main__":
    unittest.main()
