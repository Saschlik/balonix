#!/usr/bin/env python3
"""Prüfstand: Folgt der Status jeder Änderung?

Kernfrage je Aktion: Datei schreiben → liest der Status den neuen Wert? Die
Fehlerklasse ist real aufgetreten (Regler sprang zurück, Datei enthielt längst
den neuen Wert), deshalb wird hier jede zustandsändernde Aktion durchgespielt:
Urwert lesen → Testwert schreiben → Status prüfen → Urwert zurückschreiben →
prüfen, dass der Urwert wieder da ist.

Aufruf:  python3 scripts/audit_roundtrip.py
"""
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BACKEND = f"{REPO}/scripts/desktop_apps/settings_backend.py"


def backend(*args):
    out = subprocess.run([sys.executable, BACKEND, *args],
                         capture_output=True, text=True).stdout
    return out


def status():
    try:
        return json.loads(backend("status"))
    except json.JSONDecodeError:
        return {}


def read(path, st):
    """Punkt-Pfad aus dem Status lesen: 'niriLayout.gaps'."""
    node = st
    for part in path.split("."):
        if not isinstance(node, dict):
            return None
        node = node.get(part)
    return node


# (Aktion, Test-Argumente, Status-Pfad, erwarteter Wert, Beschreibung)
WRITES = [
    ("niri_set_gaps", ["20"], "niriLayout.gaps", 20, "Abstände"),
    ("niri_set_col_width", ["0.65"], "niriLayout.defaultColProportion", 0.65, "Spaltenbreite"),
    ("niri_set_overview_zoom", ["0.8"], "niriLayout.overviewZoom", 0.8, "Übersichts-Zoom"),
    ("niri_set_center_focus", ["always"], "niriLayout.centerFocused", "always", "Spalte zentrieren"),
    # Achtung: Der `struts`-Block in der generierten Schicht ERSETZT den der
    # Nutzerdatei. Wird nur eine Seite geschrieben, fallen die anderen auf 0 —
    # links/rechts (je 96 px) verschwanden so schon einmal. Der Test prüft
    # deshalb zusätzlich, dass die übrigen Seiten unangetastet bleiben.
    ("niri_set_strut", ["top", "60"], "niriLayout.strutTop", 60, "Reserve oben"),
    ("input_set_accel_speed", ["0.4"], "input.accelSpeed", 0.4, "Zeigergeschwindigkeit"),
    ("input_set_accel_profile", ["adaptive"], "input.accelProfile", "adaptive", "Beschleunigung"),
    ("input_set_xkb_layout", ["de"], "input.xkbLayout", "de", "Tastaturlayout"),
]

TOGGLES = [
    ("niri_toggle_shadows", "niriLayout.shadowOn", "Fensterschatten"),
    ("niri_toggle_focus_ring", "niriLayout.focusRingOn", "Fokusrahmen"),
    ("niri_toggle_skip_overlay", "niriLayout.skipHotkeyOverlay", "Tastenkreisel-Overlay"),
    ("input_toggle_natural_scroll", "input.naturalScroll", "Natürliches Scrollen"),
    ("input_toggle_handedness", "input.leftHanded", "Linkshänder"),
    ("input_toggle_focus_follows_mouse", "input.focusFollowsMouse", "Zeiger springt zum Fokus"),
    ("input_toggle_touchpad_tap", "input.touchpadTap", "Touchpad Tippen"),
    ("input_toggle_touchpad_dwt", "input.touchpadDwt", "Tippen beim Tippen sperren"),
    ("input_toggle_warp_mouse", "input.warpMouse", "Zeiger springt zum Fokus (warp)"),
]


def main():
    failures = []
    checked = 0

    print("── Wert schreiben → Status lesen")
    for action, args, path, expected, label in WRITES:
        before = read(path, status())
        # Bei den Leisten-Reserven die Nachbarseiten merken: ein unvollständiger
        # Block würde sie auslöschen, ohne dass der geprüfte Wert auffällt.
        neighbours = {}
        if action == "niri_set_strut":
            for side in ("strutLeft", "strutRight", "strutBottom"):
                neighbours[side] = read(f"niriLayout.{side}", status())
        backend("action", action, *args)
        after = read(path, status())
        ok = after == expected
        # Zurückschreiben, egal ob der Test grün war — der Nutzer soll seine
        # Einstellung behalten, auch wenn der Test fehlschlägt. Mehrteilige
        # Aktionen (niri_set_strut top 48) brauchen ihre Argumente vollständig.
        if before is not None:
            if action == "niri_set_strut":
                restore = ["top", str(before)]
            elif isinstance(before, bool):
                restore = [str(before).lower()]
            else:
                restore = [str(before)]
            backend("action", action, *restore)
        restored = read(path, status())
        checked += 1
        mark = "✓" if ok else "✗"
        print(f"  {mark} {label:32s} {path:34s} erwartet {expected!r}, gelesen {after!r}")
        if not ok:
            failures.append(f"{label}: geschrieben {expected!r}, gelesen {after!r}")
        if neighbours:
            current = status()
            for side, was in neighbours.items():
                now = read(f"niriLayout.{side}", current)
                if now != was:
                    failures.append(
                        f"{label}: {side} wurde {was!r} → {now!r} "
                        f"(unvollständiger struts-Block löscht die anderen Seiten)")
                    print(f"       · BLOCK UNVOLLSTÄNDIG: {side} {was} → {now}")
        if before is not None and restored != before:
            failures.append(f"{label}: Urwert {before!r} nicht wiederhergestellt ({restored!r})")

    print("\n── Schalter umlegen → Status lesen")
    for action, path, label in TOGGLES:
        before = read(path, status())
        backend("action", action)
        flipped = read(path, status())
        backend("action", action)
        back = read(path, status())
        checked += 1
        ok = flipped != before and back == before
        mark = "✓" if ok else "✗"
        print(f"  {mark} {label:32s} {path:34s} {before!r} → {flipped!r} → {back!r}")
        if not ok:
            failures.append(f"{label}: {before!r} → {flipped!r} → {back!r} (erwartet: kippt und zurück)")

    print(f"\n{checked} Aktionen geprüft · {len(failures)} Auffälligkeit(en)")
    for item in failures:
        print("  ✗", item)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
