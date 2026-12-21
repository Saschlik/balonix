#!/usr/bin/env python3
"""Quality Ratchet — Zahlen, die nur in eine Richtung gehen dürfen.

Warum es das gibt
-----------------
Format- und Lint-Abweichungen, ignorierte Tests, tote Zähler und wachsende
Wortlisten sind keine Fehler, die man einmal macht. Sie sind Rückfälle: jede
Sitzung startet ohne Gedächtnis, und der billige Weg (ein Wort hinzufügen,
einen Test ignorieren) gewinnt gegen den richtigen, solange niemand die
Rechnung stellt.

Der Ratchet stellt die Rechnung: jede Zahl hat eine Obergrenze in einer
git-verfolgten Baseline. Steigt sie, ist das Gate rot — auch wenn alle Tests
grün sind. Sinkt sie, wird die Baseline im selben Commit gesenkt, und der
nächste Agent kann sie nicht wieder hochdrehen.

Aufruf
------
    python3 scripts/quality/ratchet.py --status   # nur anzeigen
    python3 scripts/quality/ratchet.py --check    # Gate: 1 bei Regression
    python3 scripts/quality/ratchet.py --update   # Baseline senken (nie heben)
    python3 scripts/quality/ratchet.py --update --force   # heben, bewusst

Regeln: docs/engineering-rules.md
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from datetime import date
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
ORCH = REPO / "system" / "llm-agent" / "orchestrator"
APPS_RS = ORCH / "src" / "harness" / "layer6_talents" / "apps.rs"
BASELINE = Path(__file__).resolve().parent / "ratchet-baseline.json"

# Woher kommen die Zahlen?
#   "worktree" → Arbeitsbaum (für --check während eines Commits)
#   "head"     -> letzter Commit (für eine unverseuchte Baseline)
# Der Unterschied ist wichtig, wenn mehrere Agenten im selben Baum arbeiten:
# dann enthält die Arbeitsdatei fremde, unfertige Änderungen.
SOURCE = "worktree"

GREEN, RED, YELLOW, DIM, NC = "\033[0;32m", "\033[0;31m", "\033[1;33m", "\033[2m", "\033[0m"


def _git(*args: str) -> str:
    """git nur lesend aufrufen (show/ls-files)."""
    result = subprocess.run(
        ["git", "-C", str(REPO), *args], capture_output=True, text=True, check=False
    )
    return result.stdout if result.returncode == 0 else ""


def _rel(path: Path) -> str:
    try:
        return str(path.relative_to(REPO))
    except ValueError:
        return str(path)


# ── Metriken ────────────────────────────────────────────────────────────────
# direction="max"  → Zahl darf nur sinken (Rückfall = steigt)
# direction="min"  → Zahl darf nur steigen (Rückfall = fällt)

def _read(path: Path) -> str:
    if SOURCE == "head":
        return _git("show", f"HEAD:{_rel(path)}")
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _list(prefix: str, suffix: str = ".rs") -> list[Path]:
    if SOURCE == "head":
        out = _git("ls-files", prefix)
        return [REPO / line for line in out.splitlines() if line.endswith(suffix)]
    root = REPO / prefix
    if not root.exists():
        return []
    return sorted(root.rglob(f"*{suffix}"))


def _list_exts(prefix: str, suffixes: tuple[str, ...], skip_parts: tuple[str, ...] = (), skip_names: tuple[str, ...] = ()) -> list[Path]:
    if SOURCE == "head":
        out = _git("ls-files", prefix)
        files = [REPO / line for line in out.splitlines() if line.endswith(suffixes)]
    else:
        root = REPO / prefix
        files = sorted(p for p in root.rglob("*") if p.is_file() and p.suffix in suffixes) if root.exists() else []
    return [
        p for p in files
        if p.name not in skip_names and not any(part in skip_parts for part in p.parts)
    ]


def _src_files() -> list[Path]:
    return _list("system/llm-agent/orchestrator/src")


def _test_files() -> list[Path]:
    return [p for p in _list("system/llm-agent/orchestrator/tests") if p.parent.name == "tests"]


def _count(paths: list[Path], pattern: str) -> int:
    rx = re.compile(pattern, re.MULTILINE)
    return sum(len(rx.findall(_read(p))) for p in paths)


def m_ignored_tests() -> int:
    return _count(_src_files() + _test_files(), r"#\[ignore")


def m_todo_markers() -> int:
    return _count(_src_files(), r"\b(?:TODO|FIXME|XXX)\b")


def m_files_over_1000() -> int:
    return sum(1 for p in _src_files() if len(_read(p).splitlines()) > 1000)


def m_largest_file_lines() -> int:
    sizes = [len(_read(p).splitlines()) for p in _src_files()]
    return max(sizes) if sizes else 0


def m_unsafe_outside_shm() -> int:
    return _count([p for p in _src_files() if p.name != "shm.rs"], r"\bunsafe\b")


def m_protected_app_entries() -> int:
    text = _read(APPS_RS)
    match = re.search(r"pub const PROTECTED_APPS[^=]*=\s*&\[(.*?)\];", text, re.S)
    if not match:
        return -1
    return len(re.findall(r'"[^"]*"', match.group(1)))


def m_app_verb_alias_literals() -> int:
    text = _read(APPS_RS)
    match = re.search(r"impl AppVerb \{(.*?)\n\}", text, re.S)
    if not match:
        return -1
    return len(re.findall(r'"[^"]*"', match.group(1)))


def m_side_effect_calls_in_tests() -> int:
    """Aufrufe von Talent-Pfaden aus Testcode — die dürfen nicht wachsen (R-05)."""
    rx = re.compile(r"\bexecute_(?:app_control|studio_media)\s*\(")
    total = 0
    for path in _src_files():
        text = _read(path)
        marker = text.find("#[cfg(test)]")
        if marker >= 0:
            total += len(rx.findall(text[marker:]))
    for path in _test_files():
        total += len(rx.findall(_read(path)))
    return total


def m_tests_total() -> int:
    return _count(_src_files() + _test_files(), r"#\[test\]")


def _py_files() -> list[Path]:
    return (
        _list_exts("scripts", (".py",), skip_parts=("__pycache__",))
        + _list_exts("experience", (".py",), skip_parts=("__pycache__",))
    )


def _ts_files() -> list[Path]:
    return _list_exts(
        "configs/astal",
        (".ts", ".tsx"),
        skip_parts=("node_modules",),
        skip_names=("bundle.js",),
    )


def m_py_files_over_1000() -> int:
    return sum(1 for p in _py_files() if len(_read(p).splitlines()) > 1000)


def m_ts_files_over_1000() -> int:
    return sum(1 for p in _ts_files() if len(_read(p).splitlines()) > 1000)


def m_py_tests_total() -> int:
    files = _list_exts("tests/python", (".py",), skip_parts=("__pycache__",))
    return _count([p for p in files if p.name.startswith("test_")], r"^\s*def test_")


def m_ts_tests_total() -> int:
    files = _list_exts("tests/astal", (".ts",))
    return _count([p for p in files if p.name.endswith(".test.ts")], r"\btest\s*\(")


METRICS = [
    # name,                         fn,            direction, rule,   label
    ("ignored_tests",              m_ignored_tests,              "max", "R-07", "ignorierte Tests"),
    ("todo_markers",               m_todo_markers,               "max", "R-09", "TODO/FIXME/XXX im Code"),
    ("rs_files_over_1000_lines",   m_files_over_1000,            "max", "R-01", "Rust-Dateien > 1000 Zeilen"),
    ("largest_rs_file_lines",      m_largest_file_lines,         "max", "R-01", "größte Rust-Datei (Zeilen)"),
    ("unsafe_outside_shm",         m_unsafe_outside_shm,         "max", "R-01", "unsafe außerhalb shm.rs"),
    ("protected_app_entries",      m_protected_app_entries,      "max", "R-04", "Einträge in PROTECTED_APPS"),
    ("app_verb_alias_literals",    m_app_verb_alias_literals,    "max", "R-04", "Verb-Alias-Literale"),
    ("side_effect_calls_in_tests", m_side_effect_calls_in_tests, "max", "R-05", "Talent-Aufrufe in Tests"),
    ("tests_total",                m_tests_total,                "min", "R-11", "Tests insgesamt"),
    ("py_files_over_1000_lines",   m_py_files_over_1000,         "max", "R-01", "Python-Dateien > 1000 Zeilen"),
    ("ts_files_over_1000_lines",   m_ts_files_over_1000,         "max", "R-01", "Astal-TS-Dateien > 1000 Zeilen"),
    ("py_tests_total",             m_py_tests_total,             "min", "R-11", "Python-Unit-Tests"),
    ("ts_tests_total",             m_ts_tests_total,             "min", "R-11", "Astal-TS-Unit-Tests"),
]


# ── Baseline I/O ────────────────────────────────────────────────────────────

def load_baseline() -> dict[str, int]:
    if not BASELINE.is_file():
        return {}
    try:
        data = json.loads(BASELINE.read_text(encoding="utf-8"))
    except ValueError:
        return {}
    return {k: int(v) for k, v in data.get("metrics", {}).items() if isinstance(v, (int, float))}


def save_baseline(values: dict[str, int]) -> None:
    payload = {
        "_doc": (
            "Quality-Ratchet. Zahlen dürfen nur sinken (tests_total nur steigen). "
            "Jede Erhöhung ist ein bewusster Review-Moment und braucht eine Begründung "
            "im Commit — siehe docs/engineering-rules.md, R-11."
        ),
        "updated": date.today().isoformat(),
        "metrics": dict(sorted(values.items())),
    }
    BASELINE.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


# ── Kommandos ───────────────────────────────────────────────────────────────

def cmd_check(verbose: bool = True) -> int:
    baseline = load_baseline()
    if not baseline:
        print(f"{RED}✗ Keine Ratchet-Baseline gefunden ({BASELINE}).{NC}")
        print("  Einmalig anlegen: python3 scripts/quality/ratchet.py --update")
        return 1

    regressions, improvements, missing = [], [], []
    if verbose:
        print(f"{DIM}🏛  Quality Ratchet — {len(METRICS)} Metriken gegen Baseline vom "
              f"{json.loads(BASELINE.read_text(encoding='utf-8')).get('updated', '?')}{NC}")

    for name, fn, direction, rule, label in METRICS:
        value = fn()
        limit = baseline.get(name)
        if limit is None:
            missing.append((name, rule, value))
            if verbose:
                print(f"  {YELLOW}•{NC} {rule} {label:<32} {value:>6}  {DIM}(keine Baseline){NC}")
            continue
        if direction == "max":
            if value > limit:
                regressions.append((name, rule, label, value, limit))
                if verbose:
                    print(f"  {RED}✗ {rule}{NC} {label:<32} {value:>6}  "
                          f"{RED}(max {limit} — Regression +{value - limit}){NC}")
            else:
                if value < limit:
                    improvements.append((name, rule, label, value, limit))
                if verbose:
                    marker = f"{GREEN}↓{NC}" if value < limit else f"{GREEN}✓{NC}"
                    print(f"  {marker} {rule} {label:<32} {value:>6}  {DIM}(max {limit}){NC}")
        else:  # min: darf nicht fallen
            if value < limit:
                regressions.append((name, rule, label, value, limit))
                if verbose:
                    print(f"  {RED}✗ {rule}{NC} {label:<32} {value:>6}  "
                          f"{RED}(min {limit} — {limit - value} verloren){NC}")
            else:
                if value > limit:
                    improvements.append((name, rule, label, value, limit))
                if verbose:
                    print(f"  {GREEN}✓{NC} {rule} {label:<32} {value:>6}  {DIM}(min {limit}){NC}")

    if improvements and verbose:
        names = ", ".join(f"{n} {v} (war {l})" for n, _r, _lab, v, l in improvements)
        print(f"\n  {YELLOW}↓ Verbessert:{NC} {names}")
        print(f"    Baseline im selben Commit senken: {DIM}python3 scripts/quality/ratchet.py --update{NC}")

    if regressions:
        print(f"\n{RED}✗ {len(regressions)} Regression(en) — siehe docs/engineering-rules.md:{NC}")
        for name, rule, label, value, limit in regressions:
            print(f"    {rule}: {label} = {value} (erlaubt {limit})")
        return 1

    if missing:
        print(f"{RED}✗ {len(missing)} Metrik(en) ohne Baseline{NC}")
        return 1

    if verbose:
        print(f"\n{GREEN}✓ Ratchet grün — keine Regression{NC}")
    return 0


def cmd_update(force: bool) -> int:
    baseline = load_baseline()
    new_values: dict[str, int] = {}
    raised, lowered, blocked = [], [], []

    for name, fn, direction, rule, label in METRICS:
        value = fn()
        old = baseline.get(name)
        new_values[name] = value
        if old is None:
            continue
        if direction == "max":
            if value > old:
                if force:
                    raised.append((rule, label, old, value))
                else:
                    blocked.append((rule, label, old, value))
                    new_values[name] = old  # Baseline nicht heben
            elif value < old:
                lowered.append((rule, label, old, value))
        else:  # min
            if value < old:
                if force:
                    raised.append((rule, label, old, value))
                else:
                    blocked.append((rule, label, old, value))
                    new_values[name] = old
            elif value > old:
                lowered.append((rule, label, old, value))

    for rule, label, old, new in lowered:
        print(f"  {GREEN}↓{NC} {rule} {label}: {old} → {new}")
    for rule, label, old, new in raised:
        print(f"  {YELLOW}↑{NC} {rule} {label}: {old} → {new}  (erzwungen)")
    for rule, label, old, new in blocked:
        print(f"  {RED}✗{NC} {rule} {label}: {old} → {new}  verschlechtert — Baseline bleibt {old}")

    save_baseline(new_values)
    print(f"\nBaseline geschrieben: {BASELINE.relative_to(REPO)}")
    if blocked:
        print(f"{RED}Mindestens eine Metrik war schlechter als erlaubt — nicht übernommen.{NC}")
        print(f"{DIM}Wenn das wirklich gewollt ist: --force, mit Begründung im Commit.{NC}")
        return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Quality Ratchet für den BalonixOS-Orchestrator")
    parser.add_argument("--check", action="store_true", help="Gate-Modus: 1 bei Regression")
    parser.add_argument("--update", action="store_true", help="Baseline senken (hebt nie)")
    parser.add_argument("--force", action="store_true", help="mit --update: Verschlechterung erlauben")
    parser.add_argument("--status", action="store_true", help="nur anzeigen")
    parser.add_argument(
        "--source",
        choices=["worktree", "head"],
        default="worktree",
        help="Zahlen aus dem Arbeitsbaum (Default) oder aus dem letzten Commit (--update: unverseucht)",
    )
    args = parser.parse_args()

    global SOURCE
    SOURCE = args.source
    if SOURCE == "head":
        print(f"{DIM}Quelle: HEAD (letzter Commit) — fremde Änderungen im Arbeitsbaum zählen nicht{NC}")

    if args.update:
        return cmd_update(force=args.force)
    if args.check or args.status:
        return cmd_check(verbose=True)
    # Default: anzeigen, aber nicht fehlschlagen
    cmd_check(verbose=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
