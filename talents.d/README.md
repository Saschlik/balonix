# talents.d — Datengesteuerte Talente

Ein Talent ist hier eine JSON-Datei, kein Rust-Code. Balo lädt beim Laufen:

1. `~/.config/balonix/talents.d/` (Nutzer, überschreibt System-Rezepte)
2. `/etc/balonix/talents.d/` (OS-Bibliothek, im Entwicklermodus `~/balonixOS/talents.d`)

## Schema

| Feld | Pflicht | Bedeutung |
| :--- | :--- | :--- |
| `id` | ja | Eindeutig, z. B. `media.next` (`a-z 0-9 . _ -`) |
| `title_de` | ja | Titel in der Antwort (Deutsch, kanonischer Fallback) |
| `titles` | nein | Übersetzungen des Titels, z. B. `{"en": "Turn Wi-Fi on"}` |
| `anchor` | ja | Ein Satz: wann ist das Talent gemeint? |
| `zone` | ja | `green` (sofort), `yellow`/`red`/`black` (nie automatisch) |
| `read_only` | nein | Lese-Talent: verändert nichts |
| `allow_question` | nein | Darf auf Fragen antworten (nur für Lese-Talente sinnvoll) |
| `program` | ja | Binärname oder absoluter Pfad — **niemals eine Shell** |
| `args` | nein | Argumente; `{value}` wird ersetzt |
| `patterns` | nein | `before` … Wert … `after` — strukturell, multilingual |
| `timeout_ms` | nein | 1..60000, Standard 3000 |

## Sicherheitsmodell

- Argumente gehen als **Liste** an `Command`, nie durch eine Shell.
- Eingefangene Werte: striktes Zeichenalphabet, sonst Ablehnung (keine „Bereinigung").
- `green` läuft sofort. `yellow` läuft erst nach Bestätigung: derselbe Auftrag
  innerhalb von 60 Sekunden nochmal (Einmal-Token in
  `~/.local/share/balonix/state/pending_recipe_confirm.json`) — Bestätigung ist
  Wiederholung, keine Wortliste. `red`/`black` laufen nie über Rezepte.
- Wortgrenzen verhindern Treffer mitten in anderen Wörtern (`wlan aus` ≠ `wlan ausgang`).
- Negation, Verbundaufträge und geplante Aufträge schalten Rezepte komplett stumm;
  im Read-Only-Modus laufen nur `read_only`-Rezepte.

## Grenzen (bewusst)

Muster sind exakte Text-Anker, keine Semantik. Für unklare Formulierungen,
Tippfehler oder freie Sprache bleibt das LLM zuständig. Ein Rezept ist der
deterministische Fallback nach allen kuratierten Talenten, kein Ersatz für sie.
