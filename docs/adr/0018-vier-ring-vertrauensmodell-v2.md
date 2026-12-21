# ADR-0018: 4-Ring-Vertrauensmodell v2.0 (Blast-Radius statt OSI-Schichten)

**Status:** Accepted · **Datum:** 2026-11-23 · **Autor:** Mediengestalter Balo (Review & Spezifikation)  
**Ergänzt:** [`docs/architecture/levels.md`](../architecture/levels.md) · **Verbindet:** ADR-0005, ADR-0008, ADR-0012, ADR-0013, ADR-0017

---

## 1. Kontext & Review-Ergebnis (1 Jahr nach Erstentwurf)

Das ursprüngliche 4-Level-Modell entstand vor dem Zwei-Repo-Split (ADR-0005), den 3 Takten (ADR-0012), der Write-Fence (ADR-0008/0013) und `balo-immune v0 (experimental)` (ADR-0017). Ein Review im November 2026 zeigte drei konkrete Reibungen zwischen dem alten Text und der Realität im Code:

1. **Unmögliche Schichten-Regel:** Die Vorgabe *„A layer can never skip a layer“* (wie bei OSI-Netzwerkschichten) trifft auf NixOS technisch nicht zu. `flake.nix` (`mkBalonixSystem`) evaluiert `agenix`, `platform/`, `profiles/` und `home-manager` flach im selben Konfigurationsgraphen.
2. **Doppelung vs. echte Notwendigkeit:** Linux/NixOS bringt User-vs.-Root-Trennung, Read-only `/nix/store` und `agenix` bereits von Haus aus mit. Der eigentliche Mehrwert der BalonixOS-Separation liegt **nicht** in einer Nachbarschafts-Hierarchie zwischen Ordnern, sondern im **Schutz vor eigenen Fehlern, Agenten-Halluzinationen und Prompt-Injection innerhalb des User- und Repo-Bereichs** (Intra-UID-1000-Isolation & Write-Fence).
3. **Warum kein zweiter Linux-User für Balo?** Ein separater Linux-User (`balo-ai`) würde Desktop-Steuerung (Wayland/Niri-Socket, PipeWire, DBus) blockieren, Dateibesitz-/Git-Konflikte (`chown`) in persönlichen Ordnern erzeugen und trotzdem keine Semantik verstehen (welches Paket, welcher Takt, Tainting). Stattdessen kombinieren `systemd`-Namespaces (`ProtectHome = "tmpfs"` + minimale `BindPaths`), `bwrap`, `SafetyCage` und `balo-immune v0 (experimental)` nahtlose Desktop-Integration mit harter Isolation.
4. **Begriffs-Drift im Repo:** `scripts/gate-check.sh` bezeichnete `system/` und `flake.nix` fälschlich als *„Level 1“*, und `platform/contracts/pre-approved-scripts.nix` parkt Desktop-Skript-Whitelists im Boot-/Platform-Ordner (`Level 1`).

---

## 2. Entscheidung: Die 4 Vertrauens- & Änderungs-Ringe (v2.0)

Das 4-Level-Modell bleibt als fundamentales Sicherheits-Blueprint bestehen, wird aber **von starren „OSI-Schichten“ auf 4 strikt durchgesetzte Ringe nach Schadensradius (Blast Radius)** präzisiert. Jede Regel gilt nur dort, wo sie durch **System-, Compiler-, Rust- oder Gate-Schranken** mechanisch erzwungen wird:

| Ring | Fokus & Assets | Speicherort (Zwei-Repo-Split) | Mechanische Durchsetzung (kein reiner Prosa-Wunsch) |
| :--- | :--- | :--- | :--- |
| **Ring 0 — Secrets & Tresore** | `.age`-Dateien, `/run/agenix`, `~/.ssh`, `~/.gnupg`, Browser-DBs | `~/balonix-personal/level0-secrets/agenix/` (RAM-Mount `/run/agenix`) | Zwei-Repo-Split (ADR-0005), `ProtectHome = "tmpfs"`, `bwrap`, `SafetyZone::BlackForbidden`, `fanotify` Vault-Gate (ADR-0017), `gate-check.sh` |
| **Ring 1 — Platform & Boot** | Disko, LUKS2/TPM2 (`systemd-pcrlock`), Lanzaboote UKI, Kernel, Installer | `~/balonixOS/platform/` | Root/Polkit + Read-only `/nix/store` + `SafetyZone::BlackForbidden` + Agenten-Schreibverbot + Gate-Prüfung (keine UI-/Experience-Imports) |
| **Ring 2 — OS-Distribution & Capabilities** | Generische NixOS-Module, Services, Audio, Niri-Integration, Orchestrator | `~/balonixOS/system/`, `profiles/`, `hosts/example/` | Flake-Purity, `gate-check.sh` (keine User-Pfade/Secrets), `nixos-rebuild test` vor `switch` (ADR-0012), `bwrap`/`systemd`-Hardening |
| **Ring 3 — User-Raum, UI & Laufzeit** | Desktop-UI, KDL-Layouts, persönliche Module & flüchtiger Zustand | `~/balonixOS/{experience,configs}/`, `~/balonix-personal/settings/`, `state/` | Kein `sudo`, Write-Fence (`state/` für Takt 1–2, `~/balonix-personal/settings/modules/**/*.nix` für Takt 3 via Polkit), `SafetyCage`-Allowlist + `canonicalize()` |

---

## 3. Verbindliche Leitplanken für das Projekt

1. **3 orthogonale Achsen statt Widerspruch:**
   - **Ring (0–3):** *Was passiert, wenn es kaputtgeht oder abfließt?* (Vertrauensgrenze)
   - **Takt (`live` / `session` / `generation`, ADR-0012):** *Wie schnell wirkt es und wie wird gerollbackt?*
   - **Repo (`~/balonixOS` vs. `~/balonix-personal`, ADR-0005):** *Gilt es für alle Nutzer oder nur für diese Maschine?*
2. **Allowlist vor Blacklist:** Schreib- und Bind-Pfade für `balonix-harness` (`runtime.nix`) und `SafetyCage` (`layer5_safety.rs`) folgen dem Minimalprinzip (nur explizit freigegebene Pfade sind beschreibbar).
3. **Begriffsklarheit in Tooling & Modulen:**
   - `scripts/gate-check.sh` unterscheidet sauber zwischen **Ring 1 (`platform/`)** und **Ring 2 (`system/`, `profiles/`, `flake.nix`)**.
   - Neue Skript- und Sicherheits-Verträge gehören in **Ring 2 (`system/security/`)** statt in `platform/contracts/`. Das bestehende Modul `platform/contracts/pre-approved-scripts.nix` bleibt bis zur expliziten Freigabe für Änderungen an `platform/` aus Kompatibilitätsgründen erhalten und ist zur späteren Migration nach `system/security/` vorgemerkt.
   - Geschützte Anwendungslisten (wie `PROTECTED_APPS` nach Regel `R-03`) werden perspektivisch deklarativ über Nix-Optionen (`options.balonix.*`) statt als hartkodierte Rust-Listen gepflegt.

---

## 4. Konsequenzen

- [`docs/architecture/levels.md`](../architecture/levels.md) wird auf das 4-Ring-Modell v2.0 aktualisiert und verliert die technisch falsche „Keine-Schicht-überspringen“-Regel.
- Die Isolation des KI-Orchestrators erfolgt weiterhin über **Kernel-Namespaces (`ProtectHome = "tmpfs"`) + `SafetyCage`**, nicht über einen zweiten Linux-User.
- Jede Architektur-Grenze im Repo lässt sich direkt auf ein konkretes Gate (`gate-check.sh`, `dod.sh`, `ratchet.py`, `ProtectHome`, Polkit, `SafetyCage`) zurückführen.
