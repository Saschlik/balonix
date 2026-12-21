"""Pure Python row specifications and value helpers for BalonixOS Settings 2.0.

Contains zero GTK/gi imports so row specs and value formatters can be imported
and unit-tested in headless environments.
"""

from __future__ import annotations

import html
from typing import Any, Callable, Union

from i18n import get_lang, tr_maybe

# Eine Zeile kann bedienbar sein oder nicht — und der Zustand darf vom
# Status abhängen (z. B. „Geschwindigkeit wirkt nur mit Beschleunigung adaptiv“).
Flag = Union[bool, Callable[..., Any]]

_esc = lambda s: html.escape(html.unescape(str(s)), quote=False)


def format_value(value, spec, step: float = 1):
    """Anzeigetext eines Reglers.

    `display_scale`/`decimals` betreffen NUR die Anzeige — der Wert, der an die
    Aktion geht, bleibt der rohe Reglerwert. Der Dezimaltrenner folgt der
    Sprache: deutsch „0,50×", englisch „0.50×".
    """
    factor = float(spec.get("display_scale") or 1)
    decimals = spec.get("decimals")
    if decimals is None:
        decimals = 2 if float(step) < 1 else 0
    text = f"{float(value) * factor:.{int(decimals)}f}"
    if get_lang() == "de":
        text = text.replace(".", ",")
    return f"{text}{spec.get('suffix') or ''}"


# ── Spec-Bausteine ──────────────────────────────────────────────────────────
def switch(key, title, *, description=None, value=None, action=None,
           args=None, icon=None, enabled=True, literal=False,
           secondary_icon=None, secondary_action=None, secondary_args=None,
           secondary_tooltip=None, secondary_style=None):
    return {"kind": "switch", "key": key, "title": title, "description": description,
            "value": value, "action": action, "args": args, "icon": icon,
            "enabled": enabled, "literal": literal,
            "secondary_icon": secondary_icon, "secondary_action": secondary_action,
            "secondary_args": secondary_args, "secondary_tooltip": secondary_tooltip,
            "secondary_style": secondary_style}


def select(key, title, *, options, description=None, value=None, action=None,
           args=None, icon=None, enabled=True, literal=False):
    return {"kind": "select", "key": key, "title": title, "description": description,
            "options": options, "value": value, "action": action, "args": args,
            "icon": icon, "enabled": enabled, "literal": literal}


def slider(key, title, *, min, max, step=1, suffix="", description=None,
           value=None, action=None, args=None, icon=None, enabled: Flag = True,
           display_scale=1, decimals=None, literal=False):
    """Regler. `display_scale`/`decimals` betreffen NUR die Anzeige — der Wert,
    der an die Aktion geht, bleibt unverändert. So kann ein Verhältnis (0.5)
    als „50 %" erscheinen, ohne dass das Backend Prozentwerte bekommt."""
    return {"kind": "slider", "key": key, "title": title, "description": description,
            "min": min, "max": max, "step": step, "suffix": suffix,
            "display_scale": display_scale, "decimals": decimals,
            "value": value, "action": action, "args": args, "icon": icon,
            "enabled": enabled, "literal": literal}


def spin(key, title, *, min, max, step=1, description=None, value=None,
         action=None, args=None, enabled=True, literal=False):
    return {"kind": "spin", "key": key, "title": title, "description": description,
            "min": min, "max": max, "step": step, "value": value,
            "action": action, "args": args, "enabled": enabled, "literal": literal}


def info(key, title, *, value, description=None, mono=False, icon=None, literal=False,
         swatch=False):
    return {"kind": "info", "key": key, "title": title, "description": description,
            "value": value, "mono": mono, "icon": icon, "literal": literal,
            "swatch": swatch}


def button(key, title, *, label, description=None, action=None, args=None,
           style=None, icon=None, enabled: Flag = True, literal=False, badge=None):
    return {"kind": "button", "key": key, "title": title, "description": description,
            "label": label, "action": action, "args": args, "style": style,
            "icon": icon, "enabled": enabled, "literal": literal, "badge": badge}


def link(key, title, *, description=None, target=None, icon=None, literal=False):
    return {"kind": "link", "key": key, "title": title, "description": description,
            "target": target, "icon": icon, "literal": literal}


def entry(key, title, *, value=None, placeholder=None, description=None,
          action=None, args=None, label=None, icon=None, enabled=True, literal=False):
    """Eingabefeld; Enter und optionaler Button lösen die Aktion aus."""
    return {"kind": "entry", "key": key, "title": title, "description": description,
            "value": value, "placeholder": placeholder, "action": action,
            "args": args, "label": label, "icon": icon, "enabled": enabled,
            "literal": literal}


def expander(key, title, *, description=None, icon=None, rows=None, literal=False):
    return {"kind": "expander", "key": key, "title": title, "description": description,
            "icon": icon, "rows": rows or [], "literal": literal}


def color(key, title, *, value=None, with_alpha=False, description=None,
          action=None, args=None, icon=None, enabled: Flag = True, literal=False):
    """Nativer GTK4-Farbwähler (`Gtk.ColorDialogButton`) mit Hex-Vorschau."""
    return {"kind": "color", "key": key, "title": title, "description": description,
            "value": value, "with_alpha": with_alpha, "action": action,
            "args": args, "icon": icon, "enabled": enabled, "literal": literal}


# ── Wert- und Argument-Auflösung ────────────────────────────────────────────
def _val(value, status, default=None):
    if callable(value):
        try:
            return value(status)
        except Exception:
            return default
    return default if value is None else value


def _args(spec, status, value, default):
    """Aktions-Argumente: fest, statusabhängig oder status- UND wertabhängig.

    args=lambda s: …       → statusabhängig
    args=lambda s, v: …    → z. B. (Monitor-Port, gewählter Modus)
    args=(…)               → fest
    None                   → Default der Zeilenart
    """
    extra = spec.get("args")
    if extra is None:
        return default
    if callable(extra):
        try:
            return tuple(extra(status, value))
        except TypeError:
            return tuple(extra(status))
    return tuple(extra)


def _opts(options, status):
    if callable(options):
        try:
            options = options(status)
        except Exception:
            options = []
    out = []
    for item in options or []:
        if isinstance(item, (tuple, list)) and len(item) == 2:
            out.append((item[0], item[1]))
        else:
            out.append((item, item))
    return out


def _label(spec, field, fallback=""):
    """Text einer Zeile: i18n-Schlüssel ODER Klartext.

    `"literal": True` markiert dynamische Werte (Dateinamen, Zeitstempel).
    Ohne das Flag würde jeder Dateiname als fehlender Übersetzungsschlüssel
    im Log landen (`MISSING KEY: niri.kdl`) — Rauschen, das echte Lücken
    unauffindbar macht.
    """
    value = spec.get(field, fallback)
    if spec.get("literal"):
        return str(value)
    return tr_maybe(value)


def _enabled(spec, status):
    """Ist die Zeile bedienbar? Akzeptiert echte Werte UND Funktionen."""
    flag = spec.get("enabled", True)
    if callable(flag):
        try:
            flag = flag(status)
        except Exception:
            flag = True
    return bool(flag)
