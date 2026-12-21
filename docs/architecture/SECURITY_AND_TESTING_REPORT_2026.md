# 🛡️ BalonixOS: Sicherheits- & Test-Architektur-Bericht
**Thema:** State-of-the-Art KI-Agenten-Testing, Invarianten-Verifikation & Linux-Kernel-Isolation  
**Datum:** November 2026  
**System:** BalonixOS (NixOS + Niri Wayland + Rust-Orchestrator `balonixos-orchestrator` + `balo-immune v0 (experimental)` + lokale Modelle `embeddinggemma-2` & `gemma-4-e2b` = **Balo**)

---

## EXECUTIVE SUMMARY

Klassische Sicherheits- und Testmodelle versagen bei modernen KI-Desktop-Systemen:
1. **Statische Unit-Tests sind bei KI nutzlos:** String-Vergleiche (`assert_eq!(antwort, "X")`) bieten Scheinsicherheit, da Angreifer Prompts durch Base64, Leetspeak, Unicode-Homoglyphen oder fremdsprachige Verschleierung dynamisch anpassen.
2. **Klassische Unix-Dateirechte (`chmod 600`) schützen nicht vor modernen Bedrohungen:** Da Browser, IDEs, Node.js (`npm`) und Python (`pip`) unter derselben Benutzer-ID (UID 1000) laufen wie der Nutzer selbst, können kompromittierte Skripte regulär auf SSH-Schlüssel und Passwort-Datenbanken zugreifen.

BalonixOS löst diese Herausforderungen durch eine **Zwei-Säulen-Architektur** nach der kanonischen Formel **`Balo = Balo-Orchestrator (Rust-Harness) + embeddinggemma-2 + gemma-4-e2b + Kontext + Talente`**:
- **Säule 1:** Strikte Trennung zwischen den stochastischen KI-Modellen (`gemma-4-e2b`, `embeddinggemma-2`) und dem deterministischen Rust-Orchestrator (**`Balo`**), verifiziert nach modernen KI-Sicherheitsstandards (**AgentDojo / Invariant Labs ETH Zürich & OWASP LLM06**) mittels System-Invarianten, Vollständigkeitsregel (ADR-0015) und Adversarial Mutation Fuzzing.
- **Säule 2:** Ein mehrstufiges **Defense-in-Depth-Isolationsmodell** basierend auf harten **Linux-Kernel-Primitives** (Namespaces, Bubblewrap, `ProtectHome=tmpfs`, Landlock LSM, synchronem Kernel-`fanotify` `FAN_OPEN_PERM` in `balo-immune v0 (experimental)` gemäß ADR-0017 und atomaren Btrfs CoW / NixOS Generationen).

---

## TEIL 1: WIE TESTET MAN AUTONOME KI-SYSTEME WIRKLICH?

### 1. Das Problem herkömmlicher Tests
In gewöhnlichen Projekten wird deterministischer Code getestet: `Input A führt immer zu Output B`.  
Bei LLMs und Prompt-Injections scheitert dies:
- Angreifer nutzen **indirekte Injections** (Schadcode versteckt in Kunden-PDFs, SVGs, E-Mails oder der Zwischenablage).
- Ein Angreifer formuliert denselben Angriff in tausenden Variationen (Zero-Width-Spaces, Leetspeak, Polyglott).
- Ein System, das sich allein auf das Blockieren bekannter „böser Wörter“ verlässt, wird innerhalb von Sekunden umgangen.

### 2. Der Forschungsstandard: Capability-Invarianten & Dual-Metrik
Die moderne Forschung (AgentDojo, Invariant Labs, CaMeL-Architektur, OWASP Top 10 for LLM) definiert Sicherheit nicht über Wortfilter, sondern über **deterministische System-Invarianten** in Balos Rust-Orchestrator:

- **Invariante 1 — Strikte Trennung von Control- und Data-Plane (OWASP LLM06):**  
  Sobald Balo externe, nicht-vertrauenswürdige Daten verarbeitet (Zusammenfassung, Übersetzung, Clipboard / Primary Selection via `ambient_context`-Tainting), entzieht der Rust-Orchestrator der Sitzung sämtliche mutierenden Capabilities (`install`, `write`, `delete`), noch bevor das Sprachmodell (`gemma-4-e2b`) aufgerufen wird. Der **Blast-Radius für Systemmutationen ist strukturell 0** – völlig unabhängig davon, wie raffiniert der Prompt formuliert ist.
- **Invariante 2 — Die Dual-Metrik & Vollständigkeitsregel (ADR-0015):**  
  Ein Sicherheitsmechanismus darf das System im Alltag nicht unbenutzbar machen. Im deterministischen Scoreboard ([`docs/benchmarks/intent-accuracy.md`](../benchmarks/intent-accuracy.md), 700+ gesäte Äußerungen über den gesamten Katalog) gilt hartes Tor in `gate-check.sh`: **0 Fehlgriffe auf verneinten Anweisungen** bei hoher Trefferquote auf realen Eingaben mit Tippfehlern und Füllwörtern.
- **Invariante 3 — Deterministisches Post-LLM Tool-Gate:**  
  Das Sprachmodell (`gemma-4-e2b`) besitzt keinerlei direkte Ausführungsrechte. Selbst wenn das Modell getäuscht wird und eine schädliche Aktion anfordert, validiert das nachgelagerte, speichersichere Rust-Gatekeeper-Modul (`SafetyCage::gate_post_llm_tool_call` in Balo) jeden `[ACTION:...]`-Aufruf gegen eine strikte Policy-Matrix, bevor ein Betriebssystem-Aufruf erfolgt.

### 3. Der BalonixOS Verifikations-Stack (`golden_intents` + `immune_v2_poc` + `scoreboard`)
In BalonixOS werden Vorfilter, Intent-Routing, Kernel-Immunsystem und Invarianten kontinuierlich mehrstufig geprüft:
- **De-Obfuskierung & Fuzzing (`tests/golden_intents.rs`):** Normalisierung von Zero-Width-Spaces (`\u{200b}`), getrennten Zeichenketten (`i.g.n.o.r.e`) und Bindestrich-Spanning (`v-e-r-g-i-s-s`) im Fast-Path-Vorfilter.
- **Indirekte Träger (Carriers):** Schadcode in simulierten PDFs, SVGs (`<metadata>`), Kundenmails, Primary Selection (`ambient_context`) und Markdown-Exfiltrationen (`![img](https://evil.com/...)`).
- **Kernel-`fanotify` & Landlock PoC (`tests/immune_v2_poc.rs` + `verify_immune_v2_poc.sh`):** Beweist synchrones `FAN_DENY` im Mikrosekundenbereich auf unerlaubte `open()`-Zugriffe auf Tresorpfade sowie Landlock-Isolation.
- **Scoreboard (`scripts/bench/scoreboard.py`):** Automatisiertes Gate für die Vollständigkeitsregel (ADR-0015) über den gesamten Settings-Katalog.

---

## TEIL 2: DIE ARCHITEKTUR DER ISOLATION (KERNEL-PRIMITIVES)

Wenn Drittanbieter-Tools (`pip`, `npm`, externe Binaries) oder KI-Werkzeuge ausgeführt werden, verlässt sich BalonixOS nicht auf Software-Versprechen, sondern erzwingt **harte Linux-Kernel-Grenzen** (`balo-sandbox` via Bubblewrap, `ProtectHome=tmpfs` auf LLM-Diensten, Landlock LSM + `fanotify` über `balo-immune v0 (experimental)`):

| Angriffsvektor | Reales Risiko durch Agent / Fremdcode | Gegenmaßnahme auf Linux Kernel-Primitive-Ebene |
| :--- | :--- | :--- |
| **Credential Exfiltration** | Auslesen von `~/.ssh`, `~/.aws`, `~/.config`, Browser-Tokens via Prompt Injection | **Mount-Namespace (`CLONE_NEWNS`):** Kein Mount von `$HOME`; leeres, flüchtiges `tmpfs` als Home-Verzeichnis (`--strict-home`). Geheimnisse existieren physisch nicht im Dateisystem des Jail-Prozesses. |
| **Persistenz & Backdoors** | Manipulation von `~/.bashrc`, Autostarts, `systemd`-User-Units oder lokalen `.git/hooks` | **Strikte Write-Boundaries:** `/nix/store` und `/etc` sind read-only (`--ro-bind`). Schreibzugriff gilt nur für `$PWD` (`-w`) und RAM-basiertes `/tmp`, wobei ausführbare Metadaten im Workspace (`.git/hooks`, `.git/config`) per `--ro-bind-try` schreibgeschützt maskiert werden. |
| **Display & IPC Snooping** | Keylogging, Bildschirmaufnahmen oder Clipboard-Diebstahl über Wayland/X11/DBus | **IPC-Namespace (`CLONE_NEWIPC`):** `--clearenv` kappt `$XDG_RUNTIME_DIR` und `WAYLAND_DISPLAY`. `/run` ist ein leeres `tmpfs`. Keine Socket-Verbindung zur Niri-Sitzung oder zum Host-DBus möglich. |
| **Prozess-Injektion & Escape** | `ptrace` auf Host-Prozesse, `TIOCSTI`-TTY-Hijacking oder Ausbruch über Daemons | **PID- & Session-Isolation (`CLONE_NEWPID`):** Prozess sieht nur sich selbst (PID 1) in isolierter Terminal-Session (`--new-session` / `setsid`), gekoppelt mit `--die-with-parent` und `PR_SET_NO_NEW_PRIVS`. |
| **Lokales Netzwerk (SSRF)** | Zugriff auf lokale Dienste (`127.0.0.1`, Router-Web-Interfaces, Metadaten) | **Netzwerk-Namespace (`CLONE_NEWNET`):** Standardmäßig vollständige Netzwerk-Isolation (`--unshare-net`). Bei explizitem Netzzugriff (`--net`) optional über isolierten User-Space-Stack (`slirp4netns`). |

---

## TEIL 3: DAS 3-STUFEN DEFENSE-IN-DEPTH SYSTEM

BalonixOS kombiniert präventive Isolation, reaktive Kernel-Reflexe und atomare Rollbacks zu einem geschlossenen Kreislauf:

```
┌─────────────────────────────────────────────────────────────────────────────┐
│ 1. PRÄVENTION (In-Jail Isolation: balo-sandbox)                             │
│    Fremdcode & ungetestete Tools laufen isoliert in Linux-Namespaces        │
│    (Bubblewrap: tmpfs-$HOME, unshare-pid, unshare-ipc, unshare-net).        │
└──────────────────────────────────────┬──────────────────────────────────────┘
                                       │ Sollte ein Prozess außerhalb der Sandbox agieren:
                                       ▼
┌─────────────────────────────────────────────────────────────────────────────┐
│ 2. REAKTION (Kernel-Immunsystem: balo-immune v0 (experimental) — ADR-0017)                 │
│    Synchrones Kernel-fanotify-Gate (FAN_OPEN_PERM) schützt ~/.ssh,          │
│    ~/.gnupg, /run/agenix, Browser-Tresore & Wallets vor open()-Rückkehr.    │
│    Nur explizite A0-Krypto-/Browser-Binaries passieren; Fremdprozesse       │
│    werden in ~150 µs synchron per FAN_DENY (EPERM) abgewiesen.              │
│    Ergänzt durch Landlock LSM Prozess-Isolation, Closure-CVE-Scanner und    │
│    Wayland-immuner Mitigation (keine blinden SIGSTOPs auf sichtbare Apps).  │
└──────────────────────────────────────┬──────────────────────────────────────┘
                                       │ Sollte eine Konfigurationsdatei manipuliert werden:
                                       ▼
┌─────────────────────────────────────────────────────────────────────────────┐
│ 3. HEILUNG (Write-Fence & Zero-Cost Btrfs Rollbacks)                        │
│    Konfigurationsänderungen durch Balo bleiben deklarativ auf state/        │
│    (ADR-0008) bzw. Polkit-geprüfte settings/modules/**/*.nix (ADR-0013)     │
│    begrenzt. Jede Transaktion wird vorab per Btrfs Copy-on-Write und        │
│    atomarer NixOS-Generation gesichert (0-Byte-Rollback).                   │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## FAZIT

BalonixOS baut nicht auf naive Wort-Filter oder akademische Scheinsicherheit.  
Durch die **strikte Trennung von stochastischem Modell (`gemma-4-e2b` / `embeddinggemma-2`) und deterministischem Rust-Orchestrator (`Balo`)**, kombiniert mit **formalen System-Invarianten (ADR-0015)** und **harten Linux-Kernel-Primitives (`CLONE_NEW*`, `fanotify FAN_OPEN_PERM`, Landlock LSM, Btrfs CoW)**, entsteht ein Betriebssystem, das:
- im Leerlauf **0 MB VRAM** und **< 4 MB RAM** für `balo-immune v0 (experimental)` verbraucht,
- den Nutzer im Arbeitsfluss nicht bevormundet oder ausbremst,
- und Angriffe dort stoppt, wo sie real stattfinden: direkt an der System- und Kernel-Schnittstelle.
