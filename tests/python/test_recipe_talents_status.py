#!/usr/bin/env python3
"""Unit tests for the talents.d status reader in the settings backend."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
DESKTOP_APPS_DIR = REPO_ROOT / "scripts" / "desktop_apps"
if str(DESKTOP_APPS_DIR) not in sys.path:
    sys.path.insert(0, str(DESKTOP_APPS_DIR))

from settings_modules import apps_ai  # noqa: E402


def _write(dir_path: Path, name: str, payload) -> None:
    dir_path.mkdir(parents=True, exist_ok=True)
    text = payload if isinstance(payload, str) else json.dumps(payload)
    (dir_path / name).write_text(text, encoding="utf-8")


class RecipeTalentsStatusTests(unittest.TestCase):
    def test_user_recipes_override_system_recipes(self):
        with tempfile.TemporaryDirectory() as base:
            user = Path(base) / "user"
            system = Path(base) / "system"
            _write(system, "a.json", {"id": "media.next", "title_de": "System", "zone": "green"})
            _write(user, "a.json", {"id": "media.next", "title_de": "Nutzer", "zone": "yellow"})
            _write(
                system,
                "b.json",
                {"id": "wlan", "title_de": "WLAN", "zone": "green", "read_only": True},
            )
            result = apps_ai._load_recipe_talents([user, system])
            by_id = {r["id"]: r for r in result}
            self.assertEqual(by_id["media.next"]["title"], "Nutzer")
            self.assertEqual(by_id["media.next"]["zone"], "yellow")
            self.assertTrue(by_id["wlan"]["readOnly"])

    def test_broken_files_are_skipped_not_fatal(self):
        with tempfile.TemporaryDirectory() as base:
            d = Path(base)
            _write(d, "kaputt.json", "{nicht json")
            _write(d, "kein-id.json", {"title_de": "ohne id"})
            _write(d, "notiz.txt", "ignoriert")
            self.assertEqual(apps_ai._load_recipe_talents([d]), [])

    def test_missing_directories_are_empty(self):
        with tempfile.TemporaryDirectory() as base:
            missing = Path(base) / "gibt-es-nicht"
            self.assertEqual(apps_ai._load_recipe_talents([missing]), [])


if __name__ == "__main__":
    unittest.main()
