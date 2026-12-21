"""
BalonixOS Theme & Appearance Domain (`balo_engine.domains.theme`)
Consolidated, single source of truth for:
- Matugen dynamic color palettes (Dark/Light mode, Color Schemes)
- Wallpaper rotation & cycling (awww / swww)
- System typography (font family, font size, template rendering)
- Cursor themes & sizes
"""

import os
import re
import json
import subprocess
from typing import Dict, Any, List, Optional

REPO_DIR = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../.."))
CONFIGS_DIR = os.path.join(REPO_DIR, "configs")
FONT_CONF = os.path.join(CONFIGS_DIR, "font.conf")
ASTAL_IPC = os.path.join(REPO_DIR, "configs/astal/astal-ipc.sh")

STATE_DIR = os.path.expanduser("~/.config/balonix/settings/balo_theme")
STATE_FILE = os.path.join(STATE_DIR, "state.conf")
PUBLIC_STATE_FILE = os.path.join(STATE_DIR, "state")
THEME_CTL_SCRIPT = os.path.join(REPO_DIR, "scripts/theme_matugen/theme_ctl.sh")

AVAILABLE_FONTS = [
    "Geist",
    "Iosevka Nerd Font",
    "JetBrainsMono Nerd Font",
    "Adwaita Sans",
    "Inter",
]

SCHEMES = [
    "scheme-tonal-spot",
    "scheme-vibrant",
    "scheme-expressive",
    "scheme-fruitsalad",
    "scheme-rainbow",
    "scheme-neutral",
    "scheme-monochrome",
]


class ThemeDomain:
    """Unified Theme, Colors & Typography Controller for BalonixOS."""

    @staticmethod
    def _run_cmd(cmd: List[str], timeout: float = 5.0) -> str:
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
            return res.stdout.strip()
        except Exception:
            return ""

    @classmethod
    def notify(cls, title: str, message: str, urgency: str = "normal") -> None:
        try:
            safe_urgency = urgency if urgency in ["low", "normal", "critical"] else "normal"
            subprocess.run(
                ["notify-send", "-a", "Theme", "-u", safe_urgency, "--", str(title), str(message)],
                timeout=1.0,
            )
        except Exception:
            pass

    @classmethod
    def get_status(cls) -> Dict[str, Any]:
        """Returns the full theming state."""
        # 1. Mode and Matugen scheme
        mode = "dark"
        matugen_type = "scheme-tonal-spot"
        matugen_contrast = "disable"
        auto_theme = False

        if os.path.exists(STATE_FILE):
            try:
                with open(STATE_FILE, "r") as f:
                    for line in f:
                        line = line.strip()
                        if line.startswith("THEME_MODE="):
                            mode = line.split("=", 1)[1].strip()
                        elif line.startswith("MATUGEN_TYPE="):
                            matugen_type = line.split("=", 1)[1].strip()
                        elif line.startswith("MATUGEN_CONTRAST="):
                            matugen_contrast = line.split("=", 1)[1].strip()
                        elif line.startswith("AUTO_THEME="):
                            auto_theme = line.split("=", 1)[1].strip().lower() == "true"
            except Exception:
                pass
        elif os.path.exists(PUBLIC_STATE_FILE):
            try:
                with open(PUBLIC_STATE_FILE, "r") as f:
                    if f.read().strip() == "1":
                        mode = "light"
            except Exception:
                pass

        # 2. Font configuration
        font_family = "Geist"
        if os.path.exists(FONT_CONF):
            try:
                with open(FONT_CONF, "r") as f:
                    for line in f:
                        if line.startswith("FONT="):
                            val = line.split("=", 1)[1].strip().strip('"\'')
                            if val:
                                font_family = val
                                break
            except Exception:
                pass

        # DConf font size
        font_size = "10"
        dconf_font = cls._run_cmd(["dconf", "read", "/org/gnome/desktop/interface/font-name"])
        if dconf_font:
            dconf_font = dconf_font.strip("'\"")
            parts = dconf_font.rsplit(" ", 1)
            if len(parts) == 2 and parts[1].isdigit():
                font_size = parts[1]

        # 3. Cursor
        cursor_size = 24
        raw_cur_size = cls._run_cmd(["dconf", "read", "/org/gnome/desktop/interface/cursor-size"])
        if raw_cur_size:
            try:
                cursor_size = int(raw_cur_size.strip())
            except ValueError:
                pass

        cursor_theme = "Bibata-Modern-Classic"
        raw_cur_theme = cls._run_cmd(["dconf", "read", "/org/gnome/desktop/interface/cursor-theme"])
        if raw_cur_theme:
            cursor_theme = raw_cur_theme.strip("'\"")

        # 4. Current Wallpaper
        current_wallpaper = ""
        swww_out = cls._run_cmd(["awww", "query"])
        if swww_out and "image: " in swww_out:
            current_wallpaper = swww_out.split("image: ")[-1].strip()

        return {
            "mode": mode,
            "scheme": matugen_type,
            "contrast": matugen_contrast,
            "auto_theme": auto_theme,
            "wallpaper": current_wallpaper,
            "font": font_family,
            "fontSize": font_size,
            "availableFonts": AVAILABLE_FONTS,
            "availableSchemes": SCHEMES,
            "cursorSize": cursor_size,
            "cursorTheme": cursor_theme,
        }

    @classmethod
    def toggle_mode(cls) -> Dict[str, Any]:
        """Toggles between Dark Mode and Light Mode."""
        if os.path.exists(THEME_CTL_SCRIPT):
            subprocess.run([THEME_CTL_SCRIPT, "toggle"], timeout=15.0)
        st = cls.get_status()
        mode_label = "Dunkelmodus" if st["mode"] == "dark" else "Hellmodus"
        cls.notify("Theme gewechselt", f"Aktiver Modus: {mode_label}")
        return {"success": True, "mode": st["mode"]}

    @classmethod
    def set_mode(cls, mode: str) -> Dict[str, Any]:
        """Sets Dark or Light mode explicitly."""
        target_mode = "light" if str(mode).lower().strip() == "light" else "dark"
        if os.path.exists(THEME_CTL_SCRIPT):
            subprocess.run([THEME_CTL_SCRIPT, "set", "--mode", target_mode], timeout=15.0)
        st = cls.get_status()
        mode_label = "Dunkelmodus" if target_mode == "dark" else "Hellmodus"
        cls.notify("Theme Modus gesetzt", mode_label)
        return {"success": True, "mode": target_mode}

    @classmethod
    def set_scheme(cls, scheme: str) -> Dict[str, Any]:
        """Sets Matugen color scheme (e.g. scheme-vibrant, scheme-tonal-spot)."""
        valid_scheme = scheme if scheme in SCHEMES else "scheme-tonal-spot"
        if os.path.exists(THEME_CTL_SCRIPT):
            subprocess.run([THEME_CTL_SCRIPT, "set", "--keep-auto", "--type", valid_scheme], timeout=15.0)
        cls.notify("Farbschema geändert", valid_scheme)
        return {"success": True, "scheme": valid_scheme}

    @classmethod
    def cycle_wallpaper(cls) -> Dict[str, Any]:
        """Picks the next wallpaper and regenerates Matugen palette."""
        if os.path.exists(THEME_CTL_SCRIPT):
            subprocess.run([THEME_CTL_SCRIPT, "random"], timeout=15.0)
        st = cls.get_status()
        cls.notify("Neues Hintergrundbild", os.path.basename(st.get("wallpaper", "")) or "Aktualisiert")
        return {"success": True, "wallpaper": st.get("wallpaper")}

    @classmethod
    def refresh(cls) -> Dict[str, Any]:
        """Regenerates colors for the current wallpaper."""
        if os.path.exists(THEME_CTL_SCRIPT):
            subprocess.run([THEME_CTL_SCRIPT, "refresh"], timeout=15.0)
        cls.notify("Farben aktualisiert", "Matugen Palette neu generiert")
        return {"success": True}

    @classmethod
    def set_font(cls, font_family: Optional[str] = None, font_size: Optional[int] = None) -> Dict[str, Any]:
        """
        Updates system-wide font:
        1. Writes configs/font.conf
        2. Interpolates templates (window-rules.kdl)
        3. Updates GNOME interface font in dconf
        4. Reloads AGS/Astal & Niri
        """
        target_font = font_family.strip() if font_family else ""
        if not target_font and os.path.exists(FONT_CONF):
            try:
                with open(FONT_CONF, "r") as f:
                    for line in f:
                        if line.startswith("FONT="):
                            target_font = line.split("=", 1)[1].strip().strip('"\'')
                            break
            except Exception:
                pass
        target_font = re.sub(r'[^a-zA-Z0-9 _-]', '', target_font).strip()
        if not target_font:
            target_font = "Geist"

        # Validate and clamp font size
        clamped_size = 10
        if font_size is not None:
            try:
                clamped_size = max(6, min(48, int(font_size)))
            except (ValueError, TypeError):
                clamped_size = 10
        size_str = str(clamped_size)

        # 1. Update configs/font.conf
        if os.path.exists(FONT_CONF):
            with open(FONT_CONF, "w") as f:
                f.write(
                    "# ==============================================================================\n"
                    "#  BALONIX SYSTEM FONT CONFIGURATION\n"
                    "#  Declares the unified system-wide font for all applications.\n"
                    "# ==============================================================================\n\n"
                    f'FONT="{target_font}"\n'
                )

        # 2. Update dconf
        full_font_str = f"'{target_font} {size_str}'"
        cls._run_cmd(["dconf", "write", "/org/gnome/desktop/interface/font-name", full_font_str])

        # 3. Reload AGS/Astal & Niri
        cls._run_cmd(["bash", ASTAL_IPC, "theme-reload"])
        cls._run_cmd(["niri", "msg", "action", "load-config-file"])

        cls.notify("System-Schrift geändert", f"{target_font} ({size_str}pt)")
        return {"success": True, "font": target_font, "fontSize": size_str}
