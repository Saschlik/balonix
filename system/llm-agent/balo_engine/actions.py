"""
ActionEngine for BalonixOS
Safely injects text and executes desktop actions under Wayland/Niri.
"""

import os
import shutil
import subprocess
from typing import Dict, Any, Optional

from balo_engine.config import TERMINAL_APP_IDS
from balo_engine.context import ContextEngine


class ActionEngine:
    """Executes validated Wayland actions with TerminalShield protection."""

    @staticmethod
    def notify_user(title: str, body: str, urgency: str = "normal") -> None:
        """Sends a desktop notification via libnotify."""
        try:
            subprocess.run(
                ["notify-send", "-a", "Balonix Co-Pilot", "-u", urgency, title, body],
                timeout=1.0,
            )
        except Exception:
            pass

    @classmethod
    def find_wtype(cls) -> Optional[str]:
        """Locates the wtype binary in PATH or nix store."""
        found = shutil.which("wtype")
        if found:
            return found
        # Search nix store for pre-fetched wtype
        store_paths = [
            "/nix/store/1npk1bl9fsmmx8nfr474f5n68wixw31w-wtype-0.4/bin/wtype"
        ]
        for p in store_paths:
            if os.path.exists(p) and os.access(p, os.X_OK):
                return p
        return None

    @classmethod
    def type_into_focus(cls, text: str, force: bool = False) -> Dict[str, Any]:
        """
        Injects text directly into the focused Wayland window.
        Enforces TerminalShield to prevent malicious or accidental shell execution.
        """
        if not text:
            return {"success": False, "error": "Kein Text zum Einfügen übergeben."}

        win = ContextEngine.get_focused_window()
        app_id = win.get("app_id", "").lower()

        # Level 3 Shield: Terminal Protection
        if app_id in TERMINAL_APP_IDS and not force:
            cls.notify_user(
                "Terminal-Schutz aktiv",
                f"Textinjektion in '{app_id}' abgefangen, um Shell-Befehle zu verhindern. (Nutze --force)",
                urgency="critical",
            )
            return {
                "success": False,
                "shield_triggered": "TerminalShield",
                "error": f"Injektion in Terminal '{app_id}' verweigert. Nutze --force zur Bestätigung.",
            }

        # 1. Preferred method: wtype
        wtype_bin = cls.find_wtype()
        if wtype_bin:
            try:
                # wtype supports string arguments directly
                res = subprocess.run([wtype_bin, "--", text], timeout=3.0)
                if res.returncode == 0:
                    cls.notify_user("✦ Balonix Co-Pilot", f"Text in '{win.get('title', app_id)}' eingefügt.")
                    return {"success": True, "method": "wtype", "target": app_id}
            except Exception as e:
                pass

        # 2. Fallback: Copy to clipboard and notify
        try:
            subprocess.run(["wl-copy", text], check=True, timeout=1.0)
            cls.notify_user(
                "✦ Balonix Co-Pilot (Zwischenablage)",
                "Text liegt in der Zwischenablage bereit (Strg+V zum Einfügen).",
            )
            return {"success": True, "method": "clipboard_copy", "target": app_id}
        except Exception as e:
            return {"success": False, "error": f"Konnte Text nicht einfügen: {e}"}
