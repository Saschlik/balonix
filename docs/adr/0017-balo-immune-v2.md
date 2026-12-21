# ADR-0017: `balo-immune` (Konzeptnotiz / Zukunftsvision)

**Status:** Vision / Idea Only (Kein aktiver Code im Repository — früherer Prototyp am 2026-11-28 entfernt) · **Datum:** 2026-11-28 · **Autor:** Mediengestalter Balo

---

## Warum nur als Vision notiert

Die bestehende BalonixOS-Architektur ist durch **Linux-Rechte, NixOS-Immutability (`/nix/store`), LUKS2/TPM2, atomare Generationen, `SafetyCage` (Post-LLM-Gate), Write-Fence (`state/` / `settings/modules/`) und unprivilegiertes Landlock-Sandboxing** im Alltag bereits sauber abgesichert.

Ein separater Kernel-Daemon (`balo-immune`) entstand ursprünglich aus der biologischen Analogie (*„Wenn Balo ein Nervensystem ist, braucht es auch ein Immunsystem“*), hatte jedoch im aktuellen Aufbau keinen zwingenden praktischen Mehrwert gegenüber dem Pflegeaufwand. Um keinen toten Code mitzuschleppen, wurde der Prototyp vollständig aus dem Code entfernt und bleibt hier ausschließlich als **Idee für eine mögliche spätere Ausbaustufe („Tag X“)** festgehalten.

---

## Grundidee für die Zukunft (falls irgendwann benötigt)

Falls ein späterer Ausbau von BalonixOS (z. B. bei dauerhaft autonomen Hintergrund-Agenten oder breiter Drittanbieter-Ausführung) wieder feingranulare Intra-User-Isolation erfordert, skizziert diese Notiz die möglichen Bausteine:

1. **Synchroner Kernel-Schutz für Tresore (`fanotify FAN_OPEN_PERM`):**
   - Verifikation von `/proc/<pid>/exe` gegen `/nix/store`-Allowlists statt `/proc`-Polling oder `SIGSTOP`-Einfrieren von Wayland-Fenstern.
2. **Proaktives Sandboxing (`Landlock LSM`):**
   - Bereits heute leichtgewichtig direkt im Rust-Orchestrator für externe Datei-Werkzeuge (`ffmpeg`, `pdftotext`, `magick`) aktiv (`src/harness/layer5_safety/landlock.rs`).
3. **Semantischer Vektor-Schild (`embeddinggemma-2`):**
   - Nutzung bestehender lokaler Embeddings zur Einordnung unbekannter Inhalte und Vorfälle (0 MB VRAM im Leerlauf).
