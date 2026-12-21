"""Besitzübergang für Input-Flags (`settings/input.kdl` → `state/generated/niri.kdl`).

Das Problem
    Niri schaltet Flags wie `tap` oder `natural-scroll` **nicht per Wert** ab.
    Die Doku ist eindeutig: „For flags like `tap`, omit them or comment them out
    to disable the setting." Über einen Include kann die App also nichts
    abschalten, was in der Nutzerdatei gesetzt ist.

    Konsequenz: Die App übernimmt den Besitz. Die verwalteten Zeilen wandern
    einmal aus `settings/input.kdl` in die generierte Schicht (mit dem aktuellen
    Zustand), danach drückt die App „an" durch Vorhandensein und „aus" durch
    Weglassen aus — ohne die Datei des Menschen wieder anzufassen.

Sicherheit
    Standard ist der Trockenlauf. `--apply` sichert vorher nach
    `state/undo/input.kdl.<zeitstempel>` und entfernt ausschließlich Zeilen der
    verwalteten Schlüssel (auch deren auskommentierte Fassungen). Jede andere
    Zeile bleibt byteweise erhalten.

Aufruf
    python3 scripts/desktop_apps/settings_modules/niri_input.py --dry-run
    python3 scripts/desktop_apps/settings_modules/niri_input.py --apply
"""

from __future__ import annotations

import hashlib
import os
import re
import sys
from datetime import datetime

if __package__ in (None, ""):                     # Direktaufruf ohne Paket
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    from settings_modules import common, niri_generated, state
else:
    from . import common, niri_generated, state

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
_REPO_USER_INPUT = os.path.join(REPO, "settings", "input.kdl")
USER_INPUT = (
    common.USER_INPUT_FILE
    if os.path.exists(common.USER_INPUT_FILE)
    else (_REPO_USER_INPUT if os.path.exists(_REPO_USER_INPUT) else common.USER_INPUT_FILE)
)

# Aktion → (Flag, Blöcke, in denen es geführt wird)
MANAGED = {
    "input_toggle_natural_scroll":      ("natural-scroll",       ("touchpad", "mouse", "trackpoint")),
    "input_toggle_touchpad_tap":        ("tap",                  ("touchpad",)),
    "input_toggle_handedness":          ("left-handed",          ("mouse", "touchpad")),
    "input_toggle_focus_follows_mouse": ("focus-follows-mouse",  ("input",)),
    "input_toggle_warp_mouse":          ("warp-mouse-to-focus",  ("input",)),
    "input_toggle_touchpad_dwt":        ("dwt",                  ("touchpad",)),
}
KEYS = {key for key, _blocks in MANAGED.values()}

# Skalare, die im selben Geräteblock stehen und deshalb mitwandern müssen:
# ein generierter `mouse`-Block ersetzt den Block der Nutzerdatei, statt ihn zu
# mischen. Ohne diese Werte greifen die libinput-Defaults (Zeiger fühlt sich an,
# als hätte jemand die Geschwindigkeit verstellt).
SCALARS = ("accel-profile", "accel-speed")
DEVICES = ("touchpad", "mouse", "trackpoint")
SOURCE_HASH_PREFIX = "// source-sha256: "


def tracked_source_files() -> list[str]:
    """Deduplizierte Liste aller überwachten Nutzer-/Quell-KDL-Dateien (ADR-0008)."""
    candidates = common.unique_paths(
        USER_INPUT,
        common.NIRI_INPUT_FILE,
        common.NIRI_LAYOUT_FILE,
        common.NIRI_SETTINGS_FILE,
        common.USER_MONITORS_FILE,
        common.USER_KEYBINDS_FILE,
    )
    return [p for p in candidates if os.path.exists(p)]


def compute_sources_sha256() -> str:
    """Berechnet einen deterministischen SHA-256-Hash über alle Quell-KDL-Dateien."""
    h = hashlib.sha256()
    for path in sorted(tracked_source_files(), key=os.path.realpath):
        real = os.path.realpath(path)
        h.update(real.encode("utf-8"))
        h.update(b"\0")
        try:
            with open(real, "rb") as fh:
                h.update(fh.read())
        except OSError:
            pass
        h.update(b"\0")
    return h.hexdigest()


def read_recorded_source_sha256() -> str | None:
    """Liest den gespeicherten `// source-sha256: <hex>`-Header aus `state/generated/niri.kdl`."""
    if not os.path.exists(state.GENERATED_NIRI):
        return None
    for line in state.read_text(state.GENERATED_NIRI, "").splitlines()[:10]:
        stripped = line.strip()
        if stripped.startswith(SOURCE_HASH_PREFIX):
            digest = stripped[len(SOURCE_HASH_PREFIX):].strip()
            if digest:
                return digest
    return None


def record_source_sha256(digest: str) -> dict:
    """Speichert oder aktualisiert `// source-sha256: <hex>` im Header von `state/generated/niri.kdl`."""
    niri_generated._ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, niri_generated.HEADER).splitlines()
    header_line = f"{SOURCE_HASH_PREFIX}{digest}"
    for idx, line in enumerate(lines[:10]):
        if line.strip().startswith(SOURCE_HASH_PREFIX):
            if line.strip() == header_line:
                return {"ok": True, "changed": False, "sha256": digest}
            lines[idx] = header_line
            return state.write_text(state.GENERATED_NIRI, "\n".join(lines) + "\n", backup=False)

    insert_at = 1 if lines and lines[0].startswith("// GENERIERT") else 0
    lines.insert(insert_at, header_line)
    return state.write_text(state.GENERATED_NIRI, "\n".join(lines) + "\n", backup=False)


def scan_user_file(path):
    """{flag: {block, …}} — welcher Block setzt welches Flag aktiv?"""
    found = {}
    stack = []
    for line in state.read_text(path, "").splitlines():
        body = line.strip()
        if not body or body.startswith("//"):
            continue
        opener = re.match(r"^([\w-]+)\s*\{", body)
        if opener:
            stack.append(opener.group(1))
            continue
        if body.startswith("}"):
            if stack:
                stack.pop()
            continue
        if stack:
            name = re.split(r"[\s{]", body)[0]
            if name in KEYS:
                found.setdefault(name, set()).add(stack[-1])
    return found


def strip_managed_lines(path):
    """Verwaltete Zeilen entfernen — aktive wie auskommentierte."""
    kept, removed = [], []
    for line in state.read_text(path, "").splitlines():
        body = line.strip()
        if body.startswith("//"):
            body = body[2:].strip()
        name = re.split(r"[\s{]", body)[0] if body else ""
        if name in KEYS:
            removed.append(line)
            continue
        kept.append(line)
    return "\n".join(kept).rstrip("\n") + "\n", removed


def mirror_device_scalars():
    """Aktive Geräte-Skalare aus der Nutzerdatei in die generierte Schicht kopieren.

    Idempotent: nur was in der Nutzerdatei aktiv steht, wird gespiegelt.
    """
    found = {}
    stack = []
    for line in state.read_text(USER_INPUT, "").splitlines():
        body = line.strip()
        if not body or body.startswith("//"):
            continue
        opener = re.match(r"^([\w-]+)\s*\{", body)
        if opener:
            stack.append(opener.group(1))
            continue
        if body.startswith("}"):
            if stack:
                stack.pop()
            continue
        if stack and stack[-1] in DEVICES:
            match = re.match(r"^([\w-]+)\s+(.+)$", body)
            if match and match.group(1) in SCALARS:
                found.setdefault(stack[-1], {})[match.group(1)] = match.group(2).strip().strip('"')

    written = {}
    for device, values in found.items():
        for key, value in values.items():
            if niri_generated.get_field("input", device, key) == str(value):
                written[f"{device}.{key}"] = True
                continue
            result = niri_generated.set_field("input", device, key, value)
            written[f"{device}.{key}"] = bool(result.get("ok"))
    digest = compute_sources_sha256()
    record_source_sha256(digest)
    return {"ok": all(written.values()) if written else True, "written": written, "sha256": digest}


def sync_if_source_changed(reload_niri: bool = False) -> dict:
    """Synchronisiert gespiegelte Geräte-Skalare bei manuellem Edit an Quell-KDL-Dateien."""
    current = compute_sources_sha256()
    recorded = read_recorded_source_sha256()
    if recorded == current:
        return {"ok": True, "synced": False, "sha256": current}
    if recorded is None:
        record_source_sha256(current)
        return {"ok": True, "synced": False, "initialized": True, "sha256": current}

    report = mirror_device_scalars()
    if report.get("ok") and reload_niri:
        common.run_cmd("niri msg action load-config-file")
    return {
        "ok": bool(report.get("ok")),
        "synced": True,
        "sha256": current,
        "written": report.get("written", {}),
    }


def plan():
    active = scan_user_file(USER_INPUT)
    _text, removed = strip_managed_lines(USER_INPUT)
    return {
        "user_file": USER_INPUT,
        "active": {key: sorted(blocks) for key, blocks in sorted(active.items())},
        "removed": removed,
    }


def apply():
    """Migration: sichern, Zeilen entfernen, Zustand in die generierte Schicht."""
    state.ensure_dirs()
    if not os.path.exists(USER_INPUT):
        return {"ok": False, "error": f"Nutzerdatei fehlt: {USER_INPUT}"}

    backup = os.path.join(state.UNDO, f"input.kdl.{datetime.now():%Y%m%d-%H%M%S}")
    with open(USER_INPUT, encoding="utf-8") as src:
        original = src.read()
    with open(backup, "w", encoding="utf-8") as dst:
        dst.write(original)

    active = scan_user_file(USER_INPUT)
    new_text, removed = strip_managed_lines(USER_INPUT)
    with open(USER_INPUT, "w", encoding="utf-8") as handle:
        handle.write(new_text)

    written = {}
    for key, blocks in active.items():
        for block in blocks:
            result = niri_generated.set_bare("input", block, key, True)
            written[f"{block}.{key}"] = bool(result.get("ok"))

    mirrored = mirror_device_scalars()
    return {"ok": True, "backup": backup, "removed": removed, "written": written,
            "mirrored": mirrored.get("written")}


def toggle(action):
    """Flag umschalten (nach der Migration). Gibt den neuen Zustand zurück."""
    key, blocks = MANAGED[action]
    states = {block: niri_generated.get_bare("input", block, key) for block in blocks}
    enabled = not any(states.values())          # irgendwo an → alles aus
    changes = {}
    for block in blocks:
        changes[block] = bool(niri_generated.set_bare("input", block, key, enabled).get("ok"))
    return {"ok": all(changes.values()), "key": key, "enabled": enabled, "blocks": changes,
            "previous": states}


def main(argv=None):
    argv = argv if argv is not None else sys.argv[1:]
    if "--sync" in argv:
        report = mirror_device_scalars()
        print("GERÄTE-SKALARE GESPIEGELT" if report.get("ok") else "FEHLER")
        print(f"  {report.get('written')}")
        return 0 if report.get("ok") else 1
    if "--sync-if-changed" in argv:
        report = sync_if_source_changed(reload_niri=("--reload" in argv))
        if report.get("synced"):
            print(f"QUELL-KDL GEÄNDERT — RE-SYNC ({report.get('sha256', '')[:12]})")
        else:
            print(f"KEIN DRIFT ({report.get('sha256', '')[:12]})")
        return 0 if report.get("ok") else 1
    if "--apply" in argv:
        report = apply()
        print("MIGRATION ANGEWENDET" if report.get("ok") else f"FEHLER: {report.get('error')}")
        if report.get("ok"):
            print(f"  Sicherung: {report['backup']}")
            print(f"  entfernte Zeilen: {len(report['removed'])}")
            print(f"  generiert: {report['written']}")
        return 0 if report.get("ok") else 1

    report = plan()
    print(f"Nutzerdatei: {report['user_file']}")
    print("\nAktiv gesetzt:")
    if not report["active"]:
        print("  (nichts)")
    for key, blocks in report["active"].items():
        print(f"  {key:20s} in {', '.join(blocks)}")
    print(f"\nZeilen, die entfernt würden ({len(report['removed'])}):")
    for line in report["removed"]:
        print(f"  |{line}")
    print("\nTrockenlauf — schreiben mit --apply.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
