"""
ContextEngine for BalonixOS
Extracts semantically rich, low-overhead context from Niri and Wayland.
"""

import json
import subprocess
from typing import Dict, Any, Optional

from balo_engine.config import SENSITIVE_APP_IDS


class ContextEngine:
    """Provides realtime desktop context with strict Level 0 secret protections."""

    @staticmethod
    def get_focused_window() -> Dict[str, Any]:
        """Queries Niri IPC for the currently focused window."""
        try:
            res = subprocess.run(
                ["niri", "msg", "--json", "focused-window"],
                capture_output=True,
                text=True,
                timeout=1.0,
            )
            if res.returncode == 0 and res.stdout.strip():
                data = json.loads(res.stdout)
                return {
                    "app_id": data.get("app_id", "desktop"),
                    "title": data.get("title", ""),
                    "pid": data.get("pid"),
                    "workspace_id": data.get("workspace_id"),
                    "is_floating": data.get("is_floating", False),
                    "is_focused": data.get("is_focused", True),
                }
        except Exception:
            pass
        return {"app_id": "desktop", "title": "", "pid": None, "workspace_id": None}

    @classmethod
    def get_active_output(cls) -> str:
        """Determines the active/focused output name from Niri workspaces."""
        try:
            res = subprocess.run(
                ["niri", "msg", "--json", "workspaces"],
                capture_output=True,
                text=True,
                timeout=1.0,
            )
            if res.returncode == 0 and res.stdout.strip():
                workspaces = json.loads(res.stdout)
                for ws in workspaces:
                    if ws.get("is_focused") and ws.get("output"):
                        return ws.get("output")
        except Exception:
            pass
        # Fallback to first active Niri output
        try:
            res_out = subprocess.run(
                ["niri", "msg", "--json", "outputs"],
                capture_output=True,
                text=True,
                timeout=1.0,
            )
            if res_out.returncode == 0 and res_out.stdout.strip():
                outs = json.loads(res_out.stdout)
                if outs:
                    return next(iter(outs.keys()))
        except Exception:
            pass
        return "eDP-1"

    @classmethod
    def is_sensitive_window(cls, app_id: Optional[str]) -> bool:
        """Checks if the focused application is a password manager or vault."""
        if not app_id:
            return False
        return app_id.lower() in SENSITIVE_APP_IDS

    @classmethod
    def get_active_selection(cls) -> Dict[str, Any]:
        """
        Retrieves the highlighted text (primary selection) or clipboard,
        enforcing the SecretShield policy.
        """
        win = cls.get_focused_window()
        app_id = win.get("app_id", "")

        # Level 0 Shield: Never read clipboard from password managers
        if cls.is_sensitive_window(app_id):
            return {
                "text": None,
                "source": "none",
                "shield_active": True,
                "reason": f"Sicherheits-Sperre aktiv: '{app_id}' ist ein geschütztes Passwort-Fenster.",
            }

        # 1. Try primary selection (highlighted text)
        try:
            res = subprocess.run(
                ["wl-paste", "-p"],
                capture_output=True,
                text=True,
                timeout=0.5,
            )
            if res.returncode == 0 and res.stdout.strip():
                return {
                    "text": res.stdout.strip(),
                    "source": "primary_selection",
                    "shield_active": False,
                    "reason": None,
                }
        except Exception:
            pass

        # 2. Fallback to standard clipboard
        try:
            res = subprocess.run(
                ["wl-paste"],
                capture_output=True,
                text=True,
                timeout=0.5,
            )
            if res.returncode == 0 and res.stdout.strip():
                return {
                    "text": res.stdout.strip(),
                    "source": "clipboard",
                    "shield_active": False,
                    "reason": None,
                }
        except Exception:
            pass

        return {
            "text": None,
            "source": "none",
            "shield_active": False,
            "reason": "Kein Text markiert oder in der Zwischenablage.",
        }

    @classmethod
    def get_full_context(cls, include_selection: bool = False) -> Dict[str, Any]:
        """Combines window focus and optional lazy selection into a compact context dict."""
        win = cls.get_focused_window()
        sel = (
            cls.get_active_selection()
            if include_selection
            else {
                "text": None,
                "source": "lazy_skipped",
                "shield_active": False,
                "reason": None,
            }
        )

        return {
            "window": win,
            "selection": sel,
            "is_terminal": win.get("app_id") in {
                "ghostty",
                "foot",
                "kitty",
                "alacritty",
                "org.wezfurlong.wezterm",
            },
        }
