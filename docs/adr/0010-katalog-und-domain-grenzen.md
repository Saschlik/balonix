# ADR-0010: Katalog als einzige Metadatenquelle — mit Domain-Grenze

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch zwischen „101 Aktionen abbilden" und „lokale Modelle halluzinieren ab 6–8 Tools"

---

## Context

Zwei Zahlen stehen sich gegenüber:

- Die Einstellungs-App ruft **~101 Aktionen** in 20 Domänen auf (`settings_modules/`).
- `agentic-os-mcp-strategy.md` hält fest: **lokale Modelle über 6–8 Tools** verwechseln
  Parameter und rufen falsche Werkzeuge auf; 15–20 MCPs verbrauchen 8.000–15.000 Tokens
  Kontext, **bevor** der Nutzer etwas tippt.

Beides ist wahr. Ein Katalog mit 101 Einträgen im Prompt ist genau der Fehler, den BalonixOS
in seinem eigenen MCP-Strategiepapier beschreibt. Gleichzeitig braucht der `reflex`- und
`match`-Pfad aus ADR-0006 sehr wohl eine vollständige Liste — nur darf sie **nicht** ins
Modell.

Dazu kommt: Die UI-Spezifikation (`experience/settings/pages/*.py`) enthält bereits alles,
was ein Katalog-Eintrag braucht (Titel-Keys, Beschreibung, `action`, `args`, min/max,
Optionen) — sie wird aber nur zum Zeichnen benutzt. `settings/agent-tools/registry.json`
enthält dagegen **4 Tools ohne Beschreibungen** und ist als Policy-Registry unbrauchbar als
Katalog.

## Decision

**1. Drei Ebenen, nicht zwei:**

```
Talent (5)          → Domain (3)              → Action (101)
NetworkSentinel     → desktop.audio           → audio_set_volume(70)
CreativeDirector    → desktop.display         → display_set_scale("DP-1", 1.25)
BinauralArtisan     → system.packages         → install_packages(["obs"])
SpaceShaper
ConfigSmith
```

Ein **Talent** ist die Erzähl-Ebene (Nutzerverständnis, Disclaimer-Pflicht).
Eine **Domain** ist die Prompt-Grenze (max. 8 Aktionen je Domäne).
Eine **Action** ist die ausführbare Einheit (Metadaten-Träger).

**2. Der Katalog wird generiert, nicht gepflegt.**
Quelle ist der UI-Spec-Baum (`pages/*.py`) plus eine Pflicht-Metadaten-Datei. Pro Eintrag:

```json
{
  "id": "audio_set_volume",
  "domain": "desktop.audio",
  "talent": "BinauralArtisan",
  "title": {"en": "Volume", "de": "Lautstärke"},
  "description": {"en": "Set the output volume", "de": "Ausgangslautstärke setzen"},
  "tier": "live",              // ADR-0012: live | session | generation
  "zone": "green",             // 4-Zonen-Modell: green | yellow | red | black
  "args": [{"name": "percent", "type": "int", "min": 0, "max": 100, "unit": "%"}],
  "phrases": ["lauter", "leiser", "ton", "volume", "sound"]
}
```

Regel: **Keine Action ohne Katalog-Eintrag.** Eine UI-Zeile ohne Metadaten ist ein
Build-Fehler (Gate in `scripts/gate-check.sh` bzw. eigenes `check_catalog.py`).

**3. Prompt-Grenze ist technisch erzwungen.**
Der `planner`/`llm`-Pfad bekommt **immer nur eine Domäne** (max. 8 Aktionen) übergeben —
nie den Gesamtkatalog. Die Domäne wird in `reflex`/`match` bestimmt. Damit gilt die
6–8-Tool-Regel aus dem MCP-Papier automatisch, ohne dass jemand daran denken muss.

**4. Ein Katalog, drei Nutznießer:**
UI (baut Zeilen), Router (Kandidaten), Audit (was ist möglich, was ist passiert).
Die drei können nicht auseinanderlaufen, weil sie dieselbe Quelle lesen.

## Consequences

- `settings/agent-tools/registry.json` bleibt Policy-Registry; der Aktions-Katalog liegt
  generiert unter `state/generated/catalog.json` (ADR-0008: schreibbare Zone).
- Bestehende Aktionen ohne `tier`/`zone`/`phrases` werden nachgezogen — das ist der
  eigentliche Aufwand (101 Einträge, ca. 1–2 Tage).
- Der Katalog ist die Voraussetzung für die Takt-Matrix (ADR-0012) und für die
  Intent-Leiter (ADR-0006, Stufen `reflex` + `match`).
- Tests: `check_catalog.py` prüft Vollständigkeit (jede Action der UI vorhanden), Eindeutigkeit
  der IDs, `tier`/`zone` gesetzt, Domänen ≤ 8 Aktionen.
