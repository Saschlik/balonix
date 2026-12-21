"""Generierte Niri-Konfiguration (`state/generated/niri.kdl`, ADR-0008).

Warum generiert statt handgeschrieben?
    Niri erlaubt doppelte Schlüssel über `include`-Grenzen hinweg; der später
    eingebundene Wert gewinnt (am 06.11.2026 geprüft). Damit kann die App ihre
    Werte in eine eigene Datei schreiben, ohne die Nutzerdatei
    `settings/layout.kdl` anzufassen — und ohne etwas zu zerstören, was der
    Mensch dort selbst eingetragen hat.

Form der Datei
    Bewusst flach und für uns parsebar: Top-Level-Blöcke mit einer Ebene
    Schlüssel/Wert. Alles, was komplizierter ist (verschachtelte Blöcke,
    Window-Rules), gehört nicht hierher, sondern in eine echte KDL-Bibliothek.

    // GENERIERT (ADR-0008) — nicht von Hand bearbeiten
    layout {
        gaps 12
        center-focused-column "never"
    }

Öffentliche Funktionen
    set_value(block, key, value)   → schreibt/ersetzt einen Wert
    get_value(block, key)          → liest den aktuellen Wert
    toggle(block, key)             → "on" ↔ "off", gibt den neuen Wert zurück
"""

from __future__ import annotations

import os
import re

from . import state  # Schreibzone, ADR-0008

HEADER = "// GENERIERT (ADR-0008) — nicht von Hand bearbeiten\n"
PLACEHOLDER = "-"


def _write(lines):
    """Datei schreiben und den vorherigen Inhalt auf den Undo-Stapel legen.

    Ein Aufruf, eine Stelle: jede Änderung an `niri.kdl` ist damit rücknehmbar,
    ohne dass die einzelnen Setter daran denken müssen (ADR-0011).
    """
    previous = state.read_text(state.GENERATED_NIRI, "")
    if previous:
        state.push_undo("niri.kdl", state.GENERATED_NIRI, previous)
    return state.write_text(state.GENERATED_NIRI, "\n".join(lines) + "\n")


def _ensure_file():
    state.ensure_dirs()
    if not os.path.exists(state.GENERATED_NIRI):
        state.write_text(state.GENERATED_NIRI, HEADER, backup=False)


def _block_bounds(lines, block):
    """(start, end) des Blocks, oder None. `start` ist die Zeile mit `block {`."""
    start = None
    depth = 0
    for index, line in enumerate(lines):
        stripped = line.strip()
        if start is None:
            if re.match(rf"^{re.escape(block)}\s*\{{", stripped):
                start = index
                depth = stripped.count("{") - stripped.count("}")
                if depth <= 0:
                    return start, index
        else:
            depth += stripped.count("{") - stripped.count("}")
            if depth <= 0:
                return start, index
    return None


def get_value(block, key):
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)
    if not bounds:
        return None
    start, end = bounds
    pattern = re.compile(rf"^\s*{re.escape(key)}\s+(.+?)\s*$")
    for line in lines[start + 1:end]:
        match = pattern.match(line)
        if match:
            return match.group(1).strip().strip('"')
    return None


def _render(value):
    """KDL-Wert: Zahlen ohne Anführungszeichen, alles andere in Anführungszeichen."""
    # `None` ist kein Wert. Vorher wurde daraus das Wort `"None"` und Niri wies
    # die ganze Konfiguration zurück ("gaps \"None\""). Ein Fehler muss hier
    # laut werden, nicht als kaputte Datei enden.
    if value is None:
        raise ValueError("Kein Wert (None) — ein KDL-Feld braucht einen Wert")
    if isinstance(value, bool):
        return "on" if value else "off"
    text = str(value)
    try:
        float(text)
        return text                     # 12, 0.5, 1.0 → nackt
    except ValueError:
        return f'"{text}"'              # "never", "de"


def set_value(block, key, value):
    """Wert setzen; Block wird angelegt, wenn er fehlt. Atomar + Backup."""
    _ensure_file()
    content = state.read_text(state.GENERATED_NIRI, HEADER)
    lines = content.splitlines()

    rendered = _render(value)
    entry = f"    {key} {rendered}"
    bounds = _block_bounds(lines, block)

    if bounds is None:
        if lines and lines[-1].strip():
            lines.append("")
        lines.extend([f"{block} {{", entry, "}"])
    else:
        start, end = bounds
        pattern = re.compile(rf"^\s*{re.escape(key)}\s+")
        replaced = False
        for index in range(start + 1, end):
            if pattern.match(lines[index]):
                lines[index] = entry
                replaced = True
                break
        if not replaced:
            lines.insert(end, entry)

    result = _write(lines)
    result["value"] = rendered
    return result


def toggle(block, key):
    """Schalter: "on" ↔ "off". Gibt den neuen Wert zurück."""
    current = (get_value(block, key) or "off").strip().lower()
    new_value = "off" if current in ("on", "true", "yes") else "on"
    result = set_value(block, key, new_value)
    result["previous"] = current
    return result


def _subblock_bounds(lines, start, end, subblock):
    """(Anfang, Ende) eines Unterblocks innerhalb von lines[start:end]."""
    for index in range(start + 1, end):
        if re.match(rf"^\s*{re.escape(subblock)}\s*\{{", lines[index]):
            depth = lines[index].count("{") - lines[index].count("}")
            if depth <= 0:
                return index, index
            for inner in range(index + 1, end):
                depth += lines[inner].count("{") - lines[inner].count("}")
                if depth <= 0:
                    return index, inner
            return index, end - 1
    return None


def set_flag(block, subblock, enabled):
    """Verschachtelten Schalter setzen:

        layout {
            shadow {
                on
            }
        }

    Mehrzeilig, weil Niri `shadow { on }` in einer Zeile NICHT parst
    (am 06.11.2026 mit `niri validate` belegt: „found `}`, expected …").
    Bewahrt bestehende Unter-Schlüssel (width, active-color, softness, …) im Block.
    """
    _ensure_file()
    content = state.read_text(state.GENERATED_NIRI, HEADER)
    lines = content.splitlines()
    flag_str = "on" if enabled else "off"
    replacement = [f"    {subblock} {{", f"        {flag_str}", "    }"]
    bounds = _block_bounds(lines, block)

    if bounds is None:
        if lines and lines[-1].strip():
            lines.append("")
        lines.extend([f"{block} {{", *replacement, "}"])
    else:
        start, end = bounds
        existing = _subblock_bounds(lines, start, end, subblock)
        if existing:
            sub_s, sub_e = existing
            replaced = False
            for idx in range(sub_s + 1, sub_e):
                if lines[idx].strip().lower() in ("on", "off"):
                    lines[idx] = f"        {flag_str}"
                    replaced = True
                    break
            if not replaced:
                lines.insert(sub_s + 1, f"        {flag_str}")
        else:
            lines[end:end] = replacement

    result = _write(lines)
    result["enabled"] = bool(enabled)
    return result


def get_flag(block, subblock):
    """Zustand eines Schalter-Blocks: True/False/None (nicht gesetzt)."""
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)
    if not bounds:
        return None
    inner = _subblock_bounds(lines, bounds[0], bounds[1], subblock)
    if not inner:
        return None
    for line in lines[inner[0] + 1:inner[1] + 1]:
        flag = line.strip().lower()
        if flag in ("on", "off"):
            return flag == "on"
    return None


def toggle_flag(block, subblock):
    """Schalter-Block umlegen, gibt den neuen Zustand zurück."""
    current = get_flag(block, subblock)
    new_state = True if current is None else not current
    result = set_flag(block, subblock, new_state)
    result["enabled"] = new_state
    result["previous"] = current
    return result


def set_field(block, subblock, key, value):
    """Wert in einem Unterblock setzen: `input { mouse { accel-speed 0 } }`.

    Nötig, weil ein Block in der generierten Schicht den gleichnamigen Block der
    Nutzerdatei *ersetzen* kann (nicht mischen). Alles, was dort gelten soll,
    muss also mit hinein — sonst fallen accel-profile/accel-speed auf Defaults
    zurück und der Zeiger fühlt sich anders an.
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    rendered = _render(value)
    bounds = _block_bounds(lines, block)

    if bounds is None:
        lines.extend(["", f"{block} {{", f"    {subblock} {{",
                      f"        {key} {rendered}", "    }", "}"])
        return _write(lines)

    start, end = bounds
    inner = _subblock_bounds(lines, start, end, subblock)
    if inner is None:
        lines[end:end] = [f"    {subblock} {{", f"        {key} {rendered}", "    }"]
        return _write(lines)

    target_start, target_end = inner
    pattern = re.compile(rf"^\s*{re.escape(key)}\s+")
    for index in range(target_start + 1, target_end + 1):
        if pattern.match(lines[index]):
            lines[index] = f"        {key} {rendered}"
            return _write(lines)

    lines.insert(target_end, f"        {key} {rendered}")
    return _write(lines)


def _block_range(lines, start, end, name, indent):
    """(Anfang, Ende) eines Blocks im Fenster lines[start:end], oder None."""
    pattern = re.compile(rf"^{' ' * indent}{re.escape(name)}\s*\{{")
    for index in range(start, end):
        if pattern.match(lines[index]):
            depth = lines[index].count("{") - lines[index].count("}")
            if depth <= 0:
                return (index, index)
            for close in range(index + 1, end):
                depth += lines[close].count("{") - lines[close].count("}")
                if depth <= 0:
                    return (index, close)
            return (index, end - 1)
    return None


def _ensure_chain(lines, path):
    """Stellt sicher, dass der Blockpfad existiert; gibt (start, end) des innersten.

    `path=("input","keyboard","xkb")` erzeugt fehlende Ebenen mit korrekter
    Einrückung (4 Leerzeichen pro Ebene). Damit braucht keine Aktion mehr
    eigene Textoperationen — ein Aufruf, eine Regel.
    """
    start, end = 0, len(lines)
    for depth, name in enumerate(path):
        found = _block_range(lines, start, end, name, 4 * depth)
        if found is None:
            pad = " " * (4 * depth)
            insert_at = end
            lines[insert_at:insert_at] = [f"{pad}{name} {{", f"{pad}}}"]
            found = (insert_at, insert_at + 1)
        start, end = found[0] + 1, found[1]
    return start, end


def set_path(path, key, value):
    """Wert auf beliebiger Tiefe setzen: `("input","keyboard","xkb")`, `layout`, `"de"`."""
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    rendered = _render(value)
    start, end = _ensure_chain(lines, tuple(path))
    indent = " " * (4 * len(path))       # Schlüssel liegt eine Ebene tiefer
    pattern = re.compile(rf"^{indent}{re.escape(key)}\s+")
    for index in range(start, end):
        if pattern.match(lines[index]):
            lines[index] = f"{indent}{key} {rendered}"
            return _write(lines)
    lines.insert(end, f"{indent}{key} {rendered}")
    return _write(lines)


def set_raw_path(path, key, raw_rhs):
    """KDL-Ausdruck ohne Auto-Quoting setzen (z. B. `draw-behind-window true` oder `offset x=0 y=4`)."""
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    start, end = _ensure_chain(lines, tuple(path))
    indent = " " * (4 * len(path))
    pattern = re.compile(rf"^{indent}{re.escape(key)}\s+")
    for index in range(start, end):
        if pattern.match(lines[index]):
            lines[index] = f"{indent}{key} {raw_rhs}"
            return _write(lines)
    lines.insert(end, f"{indent}{key} {raw_rhs}")
    return _write(lines)


def remove_path_key(path, key):
    """Schlüssel aus einem verschachtelten Block entfernen (falls vorhanden)."""
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, path[0])
    if not bounds:
        return {"ok": True, "changed": False}
    start, end = bounds
    for name in path[1:]:
        inner = _subblock_bounds(lines, start, end, name)
        if not inner:
            return {"ok": True, "changed": False}
        start, end = inner
    indent = " " * (4 * len(path))
    pattern = re.compile(rf"^{indent}{re.escape(key)}\b")
    for index in range(start + 1, end):
        if pattern.match(lines[index]):
            del lines[index]
            return _write(lines)
    return {"ok": True, "changed": False}


def get_shadow_flag(block, flag):
    """Ist ein wertloses Flag in einem Block der generierten Schicht gesetzt?

    `None` heißt: der Block existiert dort noch nicht (Zustand unbekannt).
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)
    if not bounds:
        return None
    return any(line.strip() == flag for line in lines[bounds[0] + 1:bounds[1] + 1])


def get_path(path, key):
    """Wert aus verschachtelten Blöcken lesen: `("input","keyboard","xkb")` + `layout`.

    Gegenstück zu `set_path`. `input { keyboard { xkb { layout "de" } } }` ist
    zwei Ebenen tief — `get_field` reicht dafür nicht.
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, path[0])
    if not bounds:
        return None
    start, end = bounds
    for name in path[1:]:
        inner = _subblock_bounds(lines, start, end, name)
        if not inner:
            return None
        start, end = inner
    pattern = re.compile(rf"^\s*{re.escape(key)}\s+(.+?)\s*$")
    for line in lines[start + 1:end]:
        match = pattern.match(line)
        if match:
            return match.group(1).strip().strip('"')
    return None


def set_shadow_flag(block, flag, enabled):
    """Block mit einem wertlosen Flag schreiben — „aus" heißt: leerer Block.

    Nötig, weil ein Block der generierten Schicht den gleichnamigen Block der
    Nutzerdatei ersetzt: ein leerer Block schaltet das Flag ab, ein Block mit
    Zeile schaltet es an. Für Blöcke, die nur dieses eine Flag enthalten
    (`hotkey-overlay`), ist das die einzige Möglichkeit, „aus" auszudrücken.
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    new_block = [f"{block} {{", f"    {flag}", "}"] if enabled else [f"{block} {{", "}"]
    bounds = _block_bounds(lines, block)
    if bounds:
        lines[bounds[0]:bounds[1] + 1] = new_block
    else:
        if lines and lines[-1].strip():
            lines.append("")
        lines.extend(new_block)
    result = _write(lines)
    result["enabled"] = bool(enabled)
    return result


def get_bare(block, subblock, key):
    """Ist ein wertloses Flag gesetzt? (`natural-scroll`, `tap`, `left-handed` …)"""
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)
    if not bounds:
        return False
    start, end = bounds
    if subblock == block:
        target = (start, end)
    else:
        target = _subblock_bounds(lines, start, end, subblock)
        if not target:
            return False
    return any(line.strip() == key for line in lines[target[0] + 1:target[1] + 1])


def get_field(block, subblock, key):
    """Wert aus einem Unterblock lesen: `input { mouse { accel-speed 0.55 } }`.

    Gegenstück zu `set_field`. Ohne diesen Leser meldet der Status den Wert aus
    der Nutzerdatei, während die App in die generierte Schicht schreibt — der
    Regler springt dann nach jeder Änderung auf den alten Wert zurück.
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)
    if not bounds:
        return None
    start, end = bounds
    if subblock == block:
        target = (start, end)
    else:
        target = _subblock_bounds(lines, start, end, subblock)
        if not target:
            return None
    pattern = re.compile(rf"^\s*{re.escape(key)}\s+(.+?)\s*$")
    for line in lines[target[0] + 1:target[1] + 1]:
        match = pattern.match(line)
        if match:
            return match.group(1).strip().strip('"')
    return None


def set_bare(block, subblock, key, enabled):
    """Wertloses Flag setzen oder entfernen.

    Genau das, was Niri bei Flags kann: *anwesend* = an, *nicht anwesend* = aus.
    (Doku: „For flags like `tap`, omit them or comment them out to disable.")
    """
    _ensure_file()
    lines = state.read_text(state.GENERATED_NIRI, HEADER).splitlines()
    bounds = _block_bounds(lines, block)

    if bounds is None:
        if not enabled:
            return {"ok": True, "path": state.GENERATED_NIRI, "changed": False,
                    "error": None, "enabled": False}
        lines.extend(["", f"{block} {{"])
        if subblock != block:
            lines.extend([f"    {subblock} {{", f"        {key}", "    }"])
        else:
            lines.append(f"    {key}")
        lines.append("}")
        return _write(lines)

    start, end = bounds
    if subblock == block:
        target = (start, end)
    else:
        target = _subblock_bounds(lines, start, end, subblock)
        if target is None:
            if not enabled:
                return {"ok": True, "path": state.GENERATED_NIRI, "changed": False,
                        "error": None, "enabled": False}
            lines[end:end] = [f"    {subblock} {{", f"        {key}", "    }"]
            return _write(lines)

    for index in range(target[0] + 1, target[1] + 1):
        if lines[index].strip() == key:
            if enabled:
                return {"ok": True, "path": state.GENERATED_NIRI, "changed": False,
                        "error": None, "enabled": True}
            del lines[index]
            return _write(lines)

    if not enabled:
        return {"ok": True, "path": state.GENERATED_NIRI, "changed": False,
                "error": None, "enabled": False}

    lines.insert(target[1], f"        {key}")
    return _write(lines)
