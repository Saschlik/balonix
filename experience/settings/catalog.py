"""Katalog-Generator — baut den Aktions-Katalog aus dem UI-Spec-Baum.

Warum AST statt Import?
    Die Seiten (`pages/*.py`) bauen ihre Specs erst zur Laufzeit und brauchen
    dafür GTK. Für einen Katalog brauchen wir nur die *Aufrufe* mit ihren
    Argumenten (`switch(...)`, `slider(...)`, `button(...)` …). Ein AST-Scan
    liefert das ohne Display, ohne GTK, in Millisekunden — und ist damit auch
    im Gate (`scripts/gate-check.sh`) benutzbar.

Drei Quellen, ein Ergebnis:
    pages/*.py           → welche Aktion, auf welcher Seite, mit welchem Titel
    i18n/{en,de}.json    → Titel und Beschreibung in beiden Sprachen (→ phrases)
    catalog_meta.json    → Overlay: tier, zone, domain, talents, Zusatz-Phrasen

Ziel: state/generated/catalog.json  (Write-Fence, ADR-0008)

Aufruf:
    python3 experience/settings/catalog.py            # schreiben + Zusammenfassung
    python3 experience/settings/catalog.py --list     # nur Aktionen ausgeben
    python3 experience/settings/catalog.py --check    # prüfen (Exit 1 bei Fehler)
"""

from __future__ import annotations

import argparse
import ast
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
PAGES = os.path.join(HERE, "pages")
META = os.path.join(HERE, "catalog_meta.json")
OUT = os.path.join(REPO, "state", "generated", "catalog.json")

SPEC_FUNCS = {"switch", "select", "slider", "spin", "info", "button", "link", "entry", "color"}
MAX_PER_DOMAIN = 8          # ADR-0010: Prompt-Grenze

# ── Heuristik: Aktion → (Domain, Takt, Zone) ────────────────────────────────
# Reihenfolge zählt: erster Treffer gewinnt. Feiner als Präfixe, damit keine
# Domäne über die 8-Aktionen-Grenze läuft.
RULES = [
    # ── Secrets (nie schreiben) — VOR der generischen "secret"-Regel ────────
    ("security_secret_scan",   "privacy.secrets",   "session", "green"),
    ("secret",                 "privacy.secrets",   "generation", "black"),
    ("agenix",                 "privacy.secrets",   "generation", "black"),
    # ── System ─────────────────────────────────────────────────────────────
    ("internal:update_check",  "system.updates",    "session", "green"),
    ("nix_gc",                 "system.updates",    "generation", "yellow"),
    ("update_",                "system.updates",    "generation", "yellow"),
    ("gc_",                    "system.updates",    "generation", "yellow"),
    ("store_",                 "system.updates",    "generation", "yellow"),
    ("rebuild",                "system.updates",    "generation", "red"),
    ("rollback_",              "system.generations", "generation", "red"),
    ("delete_old_generations", "system.generations", "generation", "red"),
    ("session_",               "system.session",    "session", "green"),
    ("hardware_",              "system.hardware",   "session", "green"),
    # ── Apps ───────────────────────────────────────────────────────────────
    ("apps_nix_",              "apps.packages",     "generation", "yellow"),
    ("apps_set_default",       "apps.standard",     "session", "green"),
    ("apps_",                  "apps.standard",     "session", "green"),
    ("flatpak_",               "apps.flatpak",      "generation", "yellow"),
    ("nix_",                   "apps.packages",     "generation", "yellow"),
    ("install_",               "apps.packages",     "generation", "yellow"),
    # ── Audio ──────────────────────────────────────────────────────────────
    ("audio_set_latency",      "audio.latency",     "session", "yellow"),
    ("audio_set_surround",     "audio.surround",    "session", "green"),
    ("audio_cycle_source",     "audio.input",       "session", "green"),
    ("audio_toggle_mic_mute",  "audio.input",       "live",    "green"),
    ("audio_toggle_mute",      "audio.output",      "live",    "green"),
    ("audio_set_volume",       "audio.output",      "live",    "green"),
    ("audio_",                 "audio.output",      "session", "green"),
    ("clickclick_",            "audio.clickclick",  "session", "green"),
    ("mic_",                   "audio.input",       "session", "green"),
    # ── Display ────────────────────────────────────────────────────────────
    ("display_toggle_nightlight", "display.nightlight", "live", "green"),
    ("display_set_nightlight", "display.nightlight", "live",   "green"),
    ("nightlight",             "display.nightlight", "live",   "green"),
    ("display_set_monitor_position", "display.arrangement", "session", "green"),
    ("display_auto_align",     "display.arrangement", "session", "green"),
    ("display_",               "display.monitors",  "session", "green"),
    # ── Eingabe ────────────────────────────────────────────────────────────
    ("input_toggle_tablet",    "input.tablet",      "session", "green"),
    # Stift-Einstellungen heißen `input_set_tablet_*` — ohne diese Zeile landen
    # sie über die allgemeine `input_`-Regel in `input.pointer` und sprengen dort
    # die Grenze von 8 Aktionen pro Domäne.
    ("input_set_tablet",       "input.tablet",      "session", "green"),
    ("tablet",                 "input.tablet",      "session", "green"),
    ("input_toggle_touchpad",  "input.touchpad",    "session", "green"),
    ("input_set_touchpad",     "input.touchpad",    "session", "green"),
    ("input_toggle_hot_corners", "desktop.niri.layout", "session", "green"),
    ("input_set_xkb_layout",   "input.keyboard",    "session", "green"),
    ("input_set_repeat_",      "input.keyboard",    "session", "green"),
    ("input_toggle_numlock",   "input.keyboard",    "session", "green"),
    ("input_toggle_focus_follows_mouse", "input.keyboard", "session", "green"),
    ("input_",                 "input.pointer",     "session", "green"),
    # ── Desktop / Niri ─────────────────────────────────────────────────────
    ("niri_set_gaps",          "desktop.niri.layout", "session", "green"),
    ("niri_set_center_focus",  "desktop.niri.layout", "session", "green"),
    ("niri_set_corner_radius", "desktop.niri.layout", "session", "green"),
    ("niri_toggle_skip_overlay", "desktop.niri.layout", "session", "green"),
    ("niri_toggle_focus_ring", "desktop.niri.focus",  "session", "green"),
    ("niri_focus_",            "desktop.niri.focus",  "session", "green"),
    ("niri_toggle_shadows",    "desktop.niri.shadow", "session", "green"),
    ("niri_set_shadow",        "desktop.niri.shadow", "session", "green"),
    ("niri_blur_",             "desktop.niri.blur",   "session", "green"),
    ("niri_anim_",             "desktop.niri.animations", "session", "green"),
    ("niri_",                  "desktop.niri.rules",  "session", "green"),
    ("dnd_",                   "desktop.dnd",       "live",    "green"),
    ("notify_",                "desktop.notifications", "live", "green"),
    ("theme_set_cursor",       "appearance.cursor", "session", "green"),
    ("theme_set_font",         "appearance.typography", "session", "green"),
    ("theme_",                 "appearance.theme",  "session", "green"),
    # ── Netzwerk ───────────────────────────────────────────────────────────
    ("network_toggle_wifi",    "network.wifi",      "live",    "green"),
    ("network_toggle_bluetooth", "network.bluetooth", "live",  "green"),
    ("network_",               "network.wifi",      "session", "green"),
    ("wifi_",                  "network.wifi",      "session", "green"),
    ("bluetooth_",             "network.bluetooth", "session", "green"),
    ("ssh_",                   "network.remote",    "session", "yellow"),
    ("vpn_",                   "network.vpn",       "generation", "red"),
    ("print",                  "network.printers",  "session", "green"),
    ("firewall",               "privacy.firewall",  "generation", "red"),
    ("privacy_toggle_app",     "privacy.blockout",  "session", "green"),
    ("privacy_add_app",        "privacy.blockout",  "session", "green"),
    ("privacy_",               "privacy.sandbox",   "session", "green"),
    # ── KI ─────────────────────────────────────────────────────────────────
    ("ai_reindex",             "ai.memory",         "session", "yellow"),
    ("ai_add_index_folder",    "ai.memory",         "session", "yellow"),
    ("ai_set_harness_config",  "ai.harness",        "session", "green"),
    ("ai_undo_last",           "ai.harness",        "session", "yellow"),
    ("ai_",                    "ai.persona",        "session", "green"),
    ("mcp_",                   "ai.mcp",            "session", "yellow"),
    # ── Sprache & Kalender ─────────────────────────────────────────────────
    ("locale_",                "locale.language",   "session", "green"),
    ("calendar_",              "locale.calendar",   "session", "green"),
    ("notes_",                 "locale.calendar",   "session", "green"),
    ("open_balonix_space",     "locale.calendar",   "live",    "green"),
]

TALENT_BY_DOMAIN = {
    "audio": "BinauralArtisan",
    "display": "SpaceShaper",
    "input": "SpaceShaper",
    "desktop": "SpaceShaper",
    "appearance": "SpaceShaper",
    "network": "NetworkSentinel",
    "privacy": "NetworkSentinel",
    "apps": "ConfigSmith",
    "ai": "CreativeDirector",
    "system": "ConfigSmith",
    "locale": "ConfigSmith",
}


def _classify(action: str):
    for needle, domain, tier, zone in RULES:
        if action.startswith(needle):
            return domain, tier, zone
    return "misc." + action.split("_")[0], "session", "green"


def _i18n():
    data = {}
    for code in ("en", "de"):
        path = os.path.join(HERE, "i18n", f"{code}.json")
        try:
            data[code] = json.load(open(path, encoding="utf-8"))
        except OSError:
            data[code] = {}
    return data


def _text(table, key):
    if not isinstance(key, str):
        return ""
    return str(table.get(key, "")) if "." in key else key


def _phrases(*texts):
    stop = {"der", "die", "das", "den", "dem", "und", "für", "mit", "von", "the", "and",
            "for", "with", "ein", "eine", "einen", "to", "of", "in", "im", "auf"}
    out = []
    for text in texts:
        for word in str(text).replace("/", " ").replace("·", " ").split():
            clean = word.strip(".,:;!?()[]»«\"'").lower()
            if len(clean) < 3 or clean in stop:
                continue
            if clean not in out:
                out.append(clean)
    return out[:24]


def _const(node, default=None):
    """Wert eines `ast.Constant`, sonst `default` — ohne Typfehler."""
    return node.value if isinstance(node, ast.Constant) else default


def _extract_str_constants(node) -> list[str]:
    """Extrahiert String-Konstanten aus Literalen oder bedingten Ausdrücken (`a if cond else b`)."""
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return [node.value]
    if isinstance(node, ast.IfExp):
        return _extract_str_constants(node.body) + _extract_str_constants(node.orelse)
    return []


def scan():
    """Alle Spec-Aufrufe aus pages/*.py einsammeln (ohne Import, ohne GTK)."""
    rows = []
    if not os.path.isdir(PAGES):
        return rows
    for name in sorted(os.listdir(PAGES)):
        if not name.endswith(".py") or name.startswith("__"):
            continue
        page = name[:-3]
        path = os.path.join(PAGES, name)
        tree = ast.parse(open(path, encoding="utf-8").read(), filename=path)
        for node in ast.walk(tree):
            if not isinstance(node, ast.Call):
                continue
            func = node.func
            fname = getattr(func, "id", None) or getattr(func, "attr", None)
            if fname not in SPEC_FUNCS:
                continue
            kwargs = {kw.arg: kw.value for kw in node.keywords if kw.arg}
            key = _const(node.args[0], "") if node.args else ""
            title = _const(node.args[1], "") if len(node.args) > 1 else ""
            actions = _extract_str_constants(kwargs.get("action")) + _extract_str_constants(kwargs.get("secondary_action"))
            for act in actions:
                rows.append({
                    "page": page,
                    "kind": fname,
                    "row": key,
                    "action": act,
                    "title": title,
                    "label": _const(kwargs.get("label"), ""),
                    "min": _const(kwargs.get("min")),
                    "max": _const(kwargs.get("max")),
                })

        # Zweiter Durchgang: Zeilen, die als Dict-Spec gebaut werden
        # ({"kind": "button", "action": ...}). Ohne das fehlten Aktionen
        # stillschweigend im Katalog — `ledger_rollback` war genau so ein Fall,
        # und der ist ein `git checkout` auf settings/.
        for node in ast.walk(tree):
            if not isinstance(node, ast.Dict):
                continue
            data = {}
            for key_node, value_node in zip(node.keys, node.values):
                if isinstance(key_node, ast.Constant) and isinstance(key_node.value, str):
                    data[key_node.value] = value_node
            actions = _extract_str_constants(data.get("action")) + _extract_str_constants(data.get("secondary_action"))
            for act in actions:
                rows.append({
                    "page": page,
                    "kind": "dict",
                    "row": _const(data.get("key"), ""),
                    "action": act,
                    "title": _const(data.get("title"), ""),
                    "label": _const(data.get("label"), ""),
                    "min": _const(data.get("min")),
                    "max": _const(data.get("max")),
                })
    return rows


def build():
    i18n = _i18n()
    overlay = {}
    if os.path.exists(META):
        overlay = json.load(open(META, encoding="utf-8"))
    extra = overlay.pop("$extra", {})          # Fähigkeiten ohne Backend-Aktion
    overlay.pop("$comment", None)
    overlay.pop("version", None)

    entries = {}
    used_overlay = set()
    for row in scan():
        action = row["action"]
        domain, tier, zone = _classify(action)
        # Overlay gewinnt (ADR-0010: Metadaten sind pflegbar, Heuristik nur Default)
        meta = overlay.get(action, {})
        if meta:
            used_overlay.add(action)
        domain = meta.get("domain", domain)
        tier = meta.get("tier", tier)
        zone = meta.get("zone", zone)

        title_en = _text(i18n["en"], row["title"])
        title_de = _text(i18n["de"], row["title"])
        # Ein Overlay darf Titel korrigieren — nötig, wenn eine Zeile keinen
        # i18n-Schlüssel hat und sonst die nackte Action-ID im Dialog stünde.
        title_meta = meta.get("title") or {}
        title_en = title_meta.get("en", title_en)
        title_de = title_meta.get("de", title_de)
        if action not in entries:
            entries[action] = {
                "id": action,
                "talent": meta.get("talent", TALENT_BY_DOMAIN.get(domain.split(".")[0], "ConfigSmith")),
                "domain": domain,
                "tier": tier,
                "zone": zone,
                "executor": meta.get("executor", "backend"),
                "title": {"en": title_en, "de": title_de},
                "pages": [],
                "rows": [],
                "args": meta.get("args", []),
                "phrases": [],
                "warning": meta.get("warning"),
            }
        entry = entries[action]
        if row["page"] not in entry["pages"]:
            entry["pages"].append(row["page"])
        if row["row"] and row["row"] not in entry["rows"]:
            entry["rows"].append(row["row"])
        curated = meta.get("phrases") or []
        for extra_phrase in curated:
            if extra_phrase not in entry["phrases"]:
                entry["phrases"].append(extra_phrase)
        # Kuratierte Phrasen sind eine bewusste Aussage — dann KEINE automatisch
        # aus Titeln abgeleiteten dazumischen. Die enthalten Müll wie "installed",
        # "package", "tastatur-" und kollidieren, sobald der Katalog wächst:
        # "paket suchen" landete bei „Paket deinstallieren", weil beide „paket"
        # als Titelwort trugen.
        if not curated:
            for phrase in _phrases(title_en, title_de, row["row"].replace(".", " ")):
                if phrase not in entry["phrases"]:
                    entry["phrases"].append(phrase)

    # Fähigkeiten, die keine Backend-Aktion haben (z. B. Lautstärke via wpctl,
    # Helligkeit via DDC) — sie gehören trotzdem in den Katalog, weil der
    # Router sie finden muss (ADR-0010/ADR-0012).
    for action, meta in extra.items():
        if action in entries:
            continue
        domain = meta.get("domain", "misc.extra")
        entries[action] = {
            "id": action,
            "talent": meta.get("talent", TALENT_BY_DOMAIN.get(domain.split(".")[0], "ConfigSmith")),
            "domain": domain,
            "tier": meta.get("tier", "live"),
            "zone": meta.get("zone", "green"),
            "executor": meta.get("executor", "live"),
            "title": meta.get("title", {"en": action, "de": action}),
            "pages": [],
            "rows": [],
            "args": meta.get("args", []),
            "phrases": meta.get("phrases", []),
        }

    unknown = sorted(set(overlay) - used_overlay)

    catalog = {
        "version": 2,
        "generated_from": ["experience/settings/pages/*.py", "experience/settings/i18n/*.json",
                           "experience/settings/catalog_meta.json"],
        "limits": {"max_per_domain": MAX_PER_DOMAIN},
        "entries": [entries[key] for key in sorted(entries)],
        "diagnostics": {"unknown_overlay_keys": unknown, "extra_actions": len(extra)},
    }
    return catalog


def problems(catalog):
    issues = []
    per_domain = {}
    for entry in catalog["entries"]:
        for field in ("id", "talent", "domain", "tier", "zone"):
            if not entry.get(field):
                issues.append(f"{entry.get('id', '?')}: Feld '{field}' fehlt")
        if entry.get("tier") not in ("live", "session", "generation"):
            issues.append(f"{entry['id']}: tier '{entry.get('tier')}' ungültig")
        if entry.get("zone") not in ("green", "yellow", "red", "black"):
            issues.append(f"{entry['id']}: zone '{entry.get('zone')}' ungültig")
        if not entry.get("phrases"):
            issues.append(f"{entry['id']}: keine phrases (reflex/match findet nichts)")
        per_domain[entry["domain"]] = per_domain.get(entry["domain"], 0) + 1
    for domain, count in sorted(per_domain.items()):
        if count > MAX_PER_DOMAIN:
            issues.append(f"Domain '{domain}' hat {count} Aktionen (Grenze {MAX_PER_DOMAIN})")
    for key in catalog.get("diagnostics", {}).get("unknown_overlay_keys", []):
        issues.append(f"catalog_meta.json: '{key}' existiert weder als Aktion noch als $extra")
    return issues, per_domain


def write(catalog, out_path=None):
    target = out_path or OUT
    parent = os.path.dirname(os.path.abspath(target))
    if parent:
        os.makedirs(parent, exist_ok=True)
    tmp = target + ".tmp"
    with open(tmp, "w", encoding="utf-8") as handle:
        json.dump(catalog, handle, indent=2, ensure_ascii=False)
        handle.write("\n")
    os.replace(tmp, target)          # atomar (ADR-0008)
    return target


def main(argv=None):
    parser = argparse.ArgumentParser(description="BalonixOS Aktions-Katalog")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--out", metavar="PATH",
                        help="Zielpfad für die generierte catalog.json (Standard: state/generated/catalog.json)")
    args = parser.parse_args(argv)

    catalog = build()
    entries = catalog["entries"]
    issues, per_domain = problems(catalog)

    if args.list:
        for entry in entries:
            print(f"{entry['id']:38s} {entry['domain']:24s} {entry['tier']:10s} {entry['zone']:6s} "
                  f"{'/'.join(entry['pages'])}")
        print(f"\n{len(entries)} Aktionen, {len(per_domain)} Domänen")
        return 0

    if args.check:
        if issues:
            print(f"KATALOG: {len(issues)} Problem(e)")
            for issue in issues:
                print("  -", issue)
            return 1
        print(f"KATALOG OK — {len(entries)} Aktionen, {len(per_domain)} Domänen, "
              f"max {max(per_domain.values())} je Domäne")
        return 0

    path = write(catalog, out_path=args.out)
    print(f"Katalog geschrieben: {path}")
    print(f"  {len(entries)} Aktionen · {len(per_domain)} Domänen · "
          f"max {max(per_domain.values())} je Domäne")
    tiers = {}
    for entry in entries:
        tiers[entry["tier"]] = tiers.get(entry["tier"], 0) + 1
    print("  Takte:", ", ".join(f"{k}={v}" for k, v in sorted(tiers.items())))
    if issues:
        print(f"  Achtung: {len(issues)} offene Punkte (siehe --check)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
