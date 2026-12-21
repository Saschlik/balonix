# ADR-0022: Plan-9-inspirierte OS-Daemons (`balo-plumber`, `balo-factotum`, `balo-venti`)

**Status:** Accepted · **Datum:** 2026-12-13 · **Autor:** Mediengestalter Balo (Vision) & BalonixOS Engineering  
**Verbindet:** ADR-0014 (Strukturierte Intents), ADR-0015 (Bedeutung ist keine Wortliste), ADR-0017 (`balo-immune`), ADR-0018 (4-Ring-Vertrauensmodell), ADR-0020 (Decision-First 3-Ebenen-Vertrag)

---

## 1. Kontext & Motivation

Plan 9 aus den Bell Labs hat drei zeitlose OS-Daemons hervorgebracht, deren Grundideen moderne Desktop-Systeme bis heute selten sauber zusammenführen:

1. **`plumber`** — Ein einziger universeller Router für markierte Inhalte, Dateien, Links und Meldungen zwischen Anwendungen.
2. **`factotum`** — Ein isolierter Schlüssel- und Authentifizierungs-Broker, bei dem keine Anwendung jemals Geheimnisse im Klartext erhält.
3. **`venti`** — Ein inhaltsadressierter, deduplizierter, unveränderbarer Speicher für automatische Versionierung und Zeitreisen.

BalonixOS besitzt bereits die idealen Bausteine, um diese drei Konzepte nicht als historische 9P-Kopie, sondern als **natives Linux/Wayland/Rust-Update mit lokaler KI** neu zu bauen:
- Deterministische Rust-Mechanik (`balonixos-orchestrator`) mit `SafetyCage` und Level-0..3-Grenzen
- Permanentes CPU-Vektormodell (`embeddinggemma-2`, 0 MB VRAM) für semantische Interpretation ohne Wortlisten
- Deklarative NixOS-Systemd-Units mit strikter Sandbox-Isolation und Level-0-Secrets (`/run/agenix`)

---

## 2. Architektur-Entscheidung

Die Plan-9-Trilogie wird als Modul `src/plan9/` direkt in `balonixos-orchestrator` integriert (keine neuen Cargo-Abhängigkeiten, offline-/hermetisch-Nix-kompatibel) und über drei gehärtete `systemd.user.services` unter `system/services/plan9-daemons.nix` betrieben.

### 2.1 `balo-plumber` — 3-Stufen Semantischer Universal-Router (`$XDG_RUNTIME_DIR/balo-plumber.sock`)

- **Zero-Leak-Firewall (zuerst):** Prüft vor jedem Routing `looks_like_secret`, `SafetyZone::BlackForbidden`, `is_sensitive_user_path` sowie `javascript:`/`data:`-URIs. Geheimnisse und geschützte Pfade werden sofort hart blockiert (`BlockedSecret` / `BlockedForbiddenPath`).
- **Stufe 1 (Deterministische Struktur-Erkennung):**
  - Expliziter Zielport (`dst`)
  - Design-Farbwerte (`#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(...)`, `hsl(...)`) inkl. WCAG-2.1-Luminanz & Kontrastberechnung gegen Dunkel/Hell (`design_color`)
  - `http://`/`https://`-URLs (`web_open`) und `mailto:`/E-Mail-Adressen (`comms`)
  - Lokale Dateipfade sowie `pfad:zeile[:spalte]` mit Traversal-Schutz und struktureller Dateityp-Zuordnung (`image_view`, `pdf_view`, `media_play`, `design_open`, `editor_open`)
- **Stufe 2 (Semantisches Vektor-Routing via `embeddinggemma-2`):**
  - Vergleicht freie Eingaben gegen funktionale Port-Beschreibungen (ADR-0015: keine wachsenden Wortlisten).
  - Bei zu geringer Konfidenz (`< 0.52`) oder zu knappem Abstand zum zweiten Kandidaten (`< 0.04`) wird `Ambiguous` zurückgegeben — niemals geraten.
- **Stufe 3 (Deklarative Nutzer-Ports):**
  - Optional über `~/.config/balonix/plumber.json` konfigurierbar; Ausführung ausschließlich über `Command::new(&cmd[0]).args(&cmd[1..])` ohne Shell (`sh -c` verboten).

### 2.2 `balo-factotum` — 100 % Deterministischer Zero-Trust-Key-Broker (`$XDG_RUNTIME_DIR/balo-factotum.sock`)

- **Strikte Invariante:** **Kein LLM, keine KI, kein `unsafe`, kein Klartext-Export-RPC** im gesamten Krypto- und Entscheidungspfad.
- **Speichersicherheit:** Schlüssel werden in `SecretBytes` gehalten und beim `Drop` mit Nullen überschrieben; `Debug`/`Display` geben stets `"[REDACTED]"` aus.
- **Level-0-Brücke:** Liest nur reguläre Dateien (keine Symlinks) mit strengen Berechtigungen `(mode & 0o077) == 0` (`0o400`/`0o600`), z. B. aus `/run/agenix`. Gruppen- oder weltlesbare Dateien werden abgewiesen.
- **Kernel-Peer-Authentifizierung:** Prüft bei jeder Socket-Anfrage via `SO_PEERCRED` die UID sowie `/proc/<pid>/exe` und `/proc/<pid>/comm`.
- **Default-Deny-Policy (`~/.config/balonix/factotum-policy.json`):** Standardmäßig `default_deny = true`. Unautorisierte Prozesse können weder `sign_hmac` noch `derive_scoped_token` aufrufen.
- **Kryptografische Operationen:** `HMAC-SHA256` Signatur & Konstantzeit-Verifikation (`ct_eq`), zeitlich/bereichsgebundene Scoped Tokens (`derive_scoped_token`), sowie ein begrenzter, bereinigter Audit-Ringpuffer (ohne Secret- oder Nachrichten-Klartext).
- **Systemd-Isolation:** `RestrictAddressFamilies = [ "AF_UNIX" ]`, `IPAddressDeny = "any"` (null Netzwerkzugriff).

### 2.3 `balo-venti` — Inhaltsadressierte Semantische Zeitmaschine (`$XDG_RUNTIME_DIR/balo-venti.sock`)

- **Inhaltsadressierter Blob-Speicher (`~/.local/share/balonix/venti/`):**
  - Unveränderbare Blobs unter `scores/<aa>/<sha256>` (`0o600`, atomar über Temp-Datei + `rename`). Gleiche Inhalte werden bit-exakt dedupliziert (0 doppelte Bytes).
  - Zeitgestempelte Baum-Snapshots unter `snapshots/<id>.json` mit `tree_score`, Dateiliste, Zusammenfassung und optionalem Embedding-Vektor.
- **Sicherheits-Wächter bei Aufnahme & Wiederherstellung:**
  - Blockiert `..`-Traversal, Symlinks, `BlackForbidden`-/sensitive Pfade sowie kleine Textdateien mit erkannten Secrets (`looks_like_secret`).
  - `verify` prüft jeden gespeicherten Blob gegen seinen SHA-256-Dateinamen auf Bit-Rot.
  - `restore` verifiziert den Blob-Hash **vor** dem Schreiben und stellt Dateien strikt nicht-überschreibend (`*_restored.<ext>`) wieder her.
- **Semantische Zeitreise:**
  - `search` kombiniert `embeddinggemma-2`-Kosinus-Ähnlichkeit (`0.75`) mit lexikalischem Token-Overlap (`0.25`) und fällt ohne laufenden Embedding-Server sauber auf rein deterministische Suche zurück.
  - Zusätzlich listet `status`/`list` read-only Btrfs-Snapshot-Wurzeln (`/.snapshots`, `/home/.snapshots`, `~/.snapshots`, `~/balonix-backups`).

---

## 3. Konsequenzen & Abnahme

- Alle drei Daemons sind über das gemeinsame Modul `src/plan9/` testbar, ohne Seiteneffekte in Unit-/Integrationstests (R-05) und ohne neue Crate-Abhängigkeiten.
- Balo erhält drei neue strukturierte Talente (`[ACTION:plumber ...]`, `[ACTION:factotum ...]`, `[ACTION:venti ...]`), sodass Sprachbefehle direkt mit den Daemons zusammenspielen.
- Sicherheits-Invarianten (`ratchet.py`, `secret_scan.sh`, `cargo clippy -- -D warnings`, `nix flake check`) bleiben vollständig eingehalten.
