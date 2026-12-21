"""
BalonixOS Settings 2.0 — Theme-Bridge zu Matugen

Zwei Ebenen:
  1. Beim Start: GTK lädt ~/.config/gtk-4.0/gtk.css, das per Symlink auf
     Matugens gtk-4.css zeigt. Die Palette ist also automatisch da.
  2. Live: Wir laden Matugens M3-JSON + GTK4-CSS + unser style.css selbst als
     Provider und beobachten die Dateien. Ändert der Nutzer das Hintergrundbild
     oder Hell/Dunkel, wechseln die Farben im laufenden Fenster — ohne Neustart.
"""

import json
import os
import re

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk

_HERE = os.path.dirname(os.path.abspath(__file__))
APP_CSS = os.path.join(_HERE, "style.css")
MATUGEN_CSS = os.path.join(
    os.path.expanduser("~"), ".config", "matugen", "generated", "gtk-4.css"
)
FALLBACK_MATUGEN_CSS = os.path.normpath(
    os.path.join(_HERE, "..", "..", "configs", "matugen", "generated", "gtk-4.css")
)
MATUGEN_JSON = os.path.join(
    os.path.expanduser("~"), ".config", "matugen", "generated", "astal-colors.json"
)
FALLBACK_MATUGEN_JSON = os.path.normpath(
    os.path.join(_HERE, "..", "..", "configs", "matugen", "generated", "astal-colors.json")
)

_HEX_RE = re.compile(r"^#[0-9a-fA-F]{3,8}$")

# Reihenfolge und sichere GTK/Adwaita-Fallbacks, falls astal-colors.json fehlt
# oder einen Schlüssel auslässt.
_M3_FALLBACKS = (
    ("surface", "@card_bg_color"),
    ("surface_dim", "@window_bg_color"),
    ("surface_bright", "@card_bg_color"),
    ("surface_container_lowest", "@card_bg_color"),
    ("surface_container_low", "@window_bg_color"),
    ("surface_container", "@card_bg_color"),
    ("surface_container_high", "@card_bg_color"),
    ("surface_container_highest", "@card_bg_color"),
    ("primary", "@accent_color"),
    ("on_primary", "@accent_fg_color"),
    ("primary_container", "@accent_color"),
    ("on_primary_container", "@accent_fg_color"),
    ("secondary", "@accent_color"),
    ("secondary_container", "@card_bg_color"),
    ("on_secondary_container", "@window_fg_color"),
    ("tertiary", "@accent_color"),
    ("tertiary_container", "@card_bg_color"),
    ("error", "@error_color"),
    ("on_error", "@accent_fg_color"),
    ("error_container", "@error_color"),
    ("on_error_container", "@window_fg_color"),
    ("on_surface", "@window_fg_color"),
    ("on_surface_variant", "@window_fg_color"),
)

_provider = None
_monitor = None
_monitors = []
_debounce = None


def _read(path: str) -> str:
    try:
        with open(path, "r", encoding="utf-8") as fh:
            return fh.read()
    except Exception:
        return ""


def _load_m3_palette() -> dict[str, str]:
    for path in (MATUGEN_JSON, FALLBACK_MATUGEN_JSON):
        raw = _read(path)
        if not raw:
            continue
        try:
            data = json.loads(raw)
            if isinstance(data, dict) and data:
                return data
        except Exception:
            continue
    return {}


def _m3_css() -> str:
    palette = _load_m3_palette()
    lines = []
    for key, fallback in _M3_FALLBACKS:
        val = str(palette.get(key, "")).strip()
        color = val if _HEX_RE.match(val) else fallback
        lines.append(f"@define-color m3_{key} {color};")
    return "\n".join(lines)


def _compose() -> str:
    # M3-Tokens zuerst (direkt aus astal-colors.json bzw. GTK-Fallbacks),
    # danach Matugens gtk-4.css, danach unsere Aliase/Zustände — unsere Regeln gewinnen.
    matugen_css = _read(MATUGEN_CSS) or _read(FALLBACK_MATUGEN_CSS)
    return f"{_m3_css()}\n{matugen_css}\n{_read(APP_CSS)}"


def apply() -> bool:
    """CSS setzen. Gibt False zurück, wenn kein Display verfügbar ist."""
    global _provider
    display = Gdk.Display.get_default()
    if display is None:
        return False
    if _provider is not None:
        Gtk.StyleContext.remove_provider_for_display(display, _provider)
    _provider = Gtk.CssProvider()
    _provider.connect("parsing-error", _on_parsing_error)
    _provider.load_from_data(_compose().encode("utf-8"), -1)
    Gtk.StyleContext.add_provider_for_display(
        display, _provider, Gtk.STYLE_PROVIDER_PRIORITY_USER
    )
    return True


def _on_parsing_error(_provider, section, error):
    # GTK schweigt sonst — CSS-Fehler wären unsichtbar (z. B. `gap`, `display`).
    print(f"[settings.theme] CSS: {error.message}")


def watch(on_reload=None):
    """Live-Reload von Matugen-JSON/CSS und eigenem Stylesheet."""
    global _monitor, _monitors

    for old in _monitors:
        try:
            old.cancel()
        except Exception:
            pass
    _monitors = []
    _monitor = None

    def _reload():
        global _debounce
        _debounce = None
        apply()
        if on_reload:
            on_reload()
        return GLib.SOURCE_REMOVE

    def _schedule(*_args):
        global _debounce
        if _debounce:
            GLib.source_remove(_debounce)
        # 80 ms: Matugen schreibt mehrere Dateien kurz hintereinander.
        _debounce = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, _reload)

    candidates = [MATUGEN_JSON, MATUGEN_CSS, APP_CSS]
    if not os.path.exists(MATUGEN_JSON):
        candidates.append(FALLBACK_MATUGEN_JSON)

    for path in dict.fromkeys(candidates):
        parent = os.path.dirname(path)
        if not os.path.exists(path) and not os.path.isdir(parent):
            continue
        try:
            mon = Gio.File.new_for_path(path).monitor_file(
                Gio.FileMonitorFlags.NONE, None
            )
            mon.connect("changed", _schedule)
            _monitors.append(mon)
            if path == MATUGEN_CSS:
                _monitor = mon
        except Exception:
            continue

    if _monitor is None and _monitors:
        _monitor = _monitors[0]
    return _monitor
