# BalonixOS Gesamt-Review 2026-12 (Konsolidierung)

Konsolidierte Übersicht der unabhängigen Review-Schwärme t19 (Architektur/Security, 8 Subagenten),
t5 (Spezifikation/Integration: Äquivalenz- & Grenzwerte, Undo-State-Transitions, Schnittstellen-Drift)
und t1b (UX/XP/Tests, 8 Linsen; 2 Linsen mussten wegen Provider-Ausfall ersetzt werden).

Quellen: `balo-review-t19.md`, `balo-review-t5.md`, `balo-review-t1b.md` (nur lesend ausgewertet).
Alle Pfade sind relativ zum BalonixOS-Repo. Befunde sind Agenten-Reviews, keine Laufzeitmessungen;
mit „gefixt" markierte Punkte wurden im Dezember-2026-Sprint umgesetzt und per `cargo test` verifiziert.

Zählung: t19 = 4 P0 · 56 P1 · 106 P2 · t5 = 2 P0 · 19 P1 · 10 P2 · t1b = 8 Querschnitt-P0 plus Einzelbefunde je Linse (nach Zusammenführung von Dubletten).

---

## P0 - sofort beheben

| # | Befund | Quelle | Status |
|---|---|---|---|
| P0-1 | `undo_last()` prüfte nur Zone Schwarz, nicht den deklarativen Write-Fence: Restore konnte beliebige Dateien unter `$HOME` (z. B. `.bashrc`, Autostart) überschreiben. | t19 (undo.rs) | **gefixt**: Fence-Prüfung über `is_allowed_declarative_mutation_target` + Symlink-Checks + Regressionstest |
| P0-2 | Zero-Arg-Katalog-Allowlist enthielt rote/gelbe/fehlende Aktionen (`vpn_toggle` rot, `ai_reindex_now` gelb, `idle_toggle` nicht im Katalog) und `execute_catalog_action` prüfte nur die Allowlist, nie `zone`/`tier`. | t19 (catalog_index.rs, route_semantic/exec.rs) | **gefixt**: drei Einträge entfernt, echte Grün-Zonen-Prüfung vor Ausführung + Test |
| P0-3 | Globaler Mutex um den blockierenden Python-Such-Worker ohne Lese-Timeout: eine hängende Suche blockierte jede weitere Anfrage unbegrenzt. | t19 (layer6_talents/search.rs) | **gefixt**: `poll()`-basierter 3-s-Lese-Timeout, bei Timeout wird der Worker verworfen und neu gespawnt (Recovery) + Test |
| P0-4 | Embedding-Wake blockiert das Routing bis ~6-12 s (Batch-Read bis 20 s), obwohl der eigene Doc-Kommentar „returns Err immediately" verspricht. | t19 (layer2_runtime.rs) | **offen** - braucht kurzen Reachability-Check (≤ 150 ms) statt `wait_for_tcp(…, 24, 250)` und Batch-Timeout 3-5 s |
| P0-5 | Helligkeits-Parsing rät den Prozentwert: `helligkeit 70 für monitor 2` setzte 2 % (letzte Zahl ≤ 100). | t5 + t19 (studio/brightness.rs) | **gefixt**: Zahl nach dem Helligkeits-Cue hat Vorrang + Regressionstests |
| P0-6 | `wecker 7.30 aus` (unparsbares Ziel) deaktivierte ALLE Wecker. | t5 (wave1_slots.rs, clock_app.rs) | **gefixt**: Punkt-Uhrzeiten als Ziel, bei Ziffern ohne Ziel Eskalation statt „alle" + Test |

---

## P1 - Themen-Cluster

### Undo-Subsystem (t5)
- `desktop_undo`: Eintrag wurde VOR dem Restore entfernt - bei Fehlschlag war der Undo-Punkt dauerhaft weg. **gefixt** (peek → restore → pop nur bei Ok) + Test.
- `desktop_undo`: nicht-atomares Speichern (`fs::write`), Schreibfehler verschluckt, Korruption wird als „leer" überschrieben und beim nächsten Push ersetzt. **offen** (tmp+fsync+rename, `.corrupt-<ts>` sichern).
- `desktop_undo`: alle externen Kommandos ohne Timeout (wpctl/niri/nmcli/bluetoothctl können Stufe 0 unbegrenzt blockieren). **offen**.
- Epoch-Gleichstand im Undo-Reflex löst zugunsten des Datei-Stapels; Desktop-Undos landen nicht im FeedbackMemoryStore. **offen** (Millisekunden-Epoch, Tie-Break, Feedback-Ereignis).
- Restore-Pfade (audio/bluetooth/wifi/dnd/nightlight/brightness/step) melden Erfolg, obwohl Kommandos oder Acks scheiterten. **offen** (Ergebnisse sammeln, Teilfehler ehrlich melden).

### Routing & Parser (t5 + t19)
- Uhrzeit-Reflex kapert mutierende Aufträge (`stelle die uhrzeit auf 8:30`, `trag das datum in den kalender ein`).
- Multi-Clause: Teilausführung ohne Rollback/Rückmeldung, Prompt geht danach erneut an den LLM.
- `mach den 10 minuten timer aus` startete wegen der Ziffern einen NEUEN Timer.
- Helligkeit: Dezimalkomma (`12,5%` → 5 %), 0 %/negative Werte ohne Guard (Vorzeichen geht verloren).
- `notiere: monitor aus dem schrank holen` schaltete DPMS aus (Display-Nomen + „aus" irgendwo im Satz).
- `hintergrundbild dunkler` löste Helligkeit UND Theme-Randomisierung aus (mehrere Studio-Zweige).
- Timer still auf 24 h geklemmt; `1,5 stunden` parst nicht.
- `welche fenster sind auf monitor 2 offen` wurde von der Monitor-Specs-Reflex gekapert.
- Einzelwort `an`/`aus` löst den A/B-Paket-Dialog aus.

### Sicherheit (t19)
- `file_io` (`engine/tools.rs`) umgeht die Zonen-/Sensitivitätsprüfung von `file read`; das Post-LLM-Gate deckt `file_io` nicht ab.
- Taint endet nach der ersten LLM-Runde (Fremdinhalt aus Runde 1 wird in Runde 2 nicht mehr als solcher behandelt).
- `env -S` umgeht das Semantic-Launch-Gate (`apps_desktop/semantic.rs`).
- Write-Fence ist weiter als ADR-0008/0013 (erlaubt ganz `configs/`, `settings/personal.nix`).
- Power-Confirm-Token ist fälschbar/nicht atomar (gewöhnliche State-Datei, TOCTOU).
- SSRF-Schutz prüft den Hostnamen, nicht die aufgelöste IP (DNS-Rebinding, Redirects).
- Landlock ist fail-open; Workdir kann Tresore einschließen.
- Firewall-Default ist „allow"; Taint-Erkennung heuristisch.
- Multi-Action-Plan ist keine gemeinsame Undo-Transaktion (ADR-0011).
- `toggle_idle_inhibit` killt per gespeicherter PID blind SIGTERM (PID-Reuse nach Reboot).

### Latenz & Ressourcen (t19)
- Katalog-Index pro Prozessstart komplett gelesen/gehasht/geklont (~60-80 ms).
- `resolve_balonix_root` startet `git rev-parse` bei jedem Aufruf (34 Stellen).
- Niri-Spawn bei jeder Anfrage, doppelt in Stage 3.
- Perzeptuelle Suche läuft am Ende jedes Routing-Pfads, auch wenn sie nicht gebraucht wird.
- Anchor-Cache: 1,2-MB-JSON-Parse pro Prozess, Schreiben unter globalem Mutex.
- Stage-3-Ambient: 6-10 Prozess-Spawns pro LLM-Anfrage.
- Bis zu 4 LLM-Roundtrips à 120 s ohne Gesamt-Deadline.
- Socket-Daemon: Thread pro Verbindung ohne Cap/Read-Timeout/Zeilenlimit.
- SHM-Spinlock blockiert bis 4,5 s mitten im Tokio-Task.

### NixOS / Runtime (t19)
- `IPAddressAllow` blockiert LAN-Offload (stiller Timeout).
- `voice.nix` liefert das Orchestrator-Binary nicht mit, das seine Skripte per PATH rufen.
- Embedding-Server dauerresident wegen `BALONIX_IDLE_TIMEOUT = "0"`.
- Rerank-`ExecStart` interpoliert den Modellpfad unquotiert und ohne Existenzprüfung.
- `nix run`-Fallback in sandboxed Units wirkungslos.
- `Restart=on-failure` ohne StartLimit-Tuning → Unit bleibt dauerhaft `failed`.

### Korrektheit & stille Fehler (t19)
- `spatial.rs`: `narrower` verbreitert statt verschmälert; Arrange ignoriert Niri-Status und meldet Erfolg; `?` in der Fenster-Schleife bricht die Suche ab.
- `scenes.rs`: Parse-Fehler wird zu „leer", nächster Save überschreibt alle Szenen.
- `vector_os/exec.rs`: `unwrap_or(0)` + Inkrement überspringt das erste PipeWire-Gerät.
- Theme-/DND-Umschaltung meldet Erfolg unabhängig vom Ergebnis.
- `apps.rs`: Schutzliste wird pro Prozess hunderte Male von der Platte gelesen.
- `route_llm.rs`: toter Parameter `is_question_or_chat`.
- `helpers.rs`: Byte-Index-Slicing auf `to_lowercase()` (falsche Extraktion, Panik-Risiko).

### Doku-/ADR-Drift & Katalog (t19)
- fanotify/`balo-immune` wird in 6 Architektur-Docs als aktiver Schutz beschrieben, existiert aber nicht (ADR-0017: kein aktiver Code).
- `validator.rs`: `ModifyDeclarativeConfig` erzwingt keine Write-Fence-Pfadgrenze.
- ADR-0014: Migrationsschritte als offen markiert, obwohl umgesetzt; Zielpfad-Drift.
- Settings-`catalog.py` verwirft `args` (nur 5/138 Einträge haben welche).
- Talent-Taxonomie driftet (Katalog kennt 5 historische Namen, Laufzeit 31 Talente).
- Katalog-Beschreibungsqualität: 4 Einträge ohne Titel, 37 exakte Phrasen-Kollisionen, 446/679 Ein-Wort-Phrasen.
- 19 Backend-Handler sind über den Katalog nicht erreichbar.

---

## P2 - Cluster (Detail in den Einzelreports)

- Layer 1-4: toter `Talent`-Trait, `"bild"`-Sonderfall gegen ADR-0015, verworfenes Anchor-Cache-Schreiben, `unwrap` beim JSON-Print.
- Layer 6A: IPC-Fehler als „keine Fenster", `is_fullscreen()` ignoriert `windowed`, unbekannter Zustand als „aktiv", Byte-Slice-Panik in `spatial.rs`.
- Layer 6B: Niri-/LocalLlm-Reads ohne Timeout, neue Dateien 0666/0777 statt 0600, `..`-Substring blockt `notizen..md`.
- Security: Substring-Zonenprüfung, Privacy-Guard case-sensitiv/symlink-blind, Desktop-Undo-JSON als untrusted Quelle (Protokoll-Injection beim Restore), Gate validiert nur das erste `|`-Segment.
- Latenz: O(n²)-Lowercase beim Klausel-Splitten, doppeltes Szenen-Laden, `core_talents()` baut Strings pro Aufruf.
- Runtime: `ExecStop` ohne `-` → Unit nach Stop `failed`, Vulkan-Overlay auch auf GPU-losem VPS.
- Doku/Katalog: Titel-Kollision „Linkshänder", `internal:*`-Domänen mit Doppelpunkt, `$extra`-Overlay wirkungslos.

---

## t1b-Nachtrag - UX/XP/Tests (8 Linsen)

Kurzüberblick der t1b-Ergebnisse mit heutigem Bearbeitungsstand. Details: `balo-review-t1b.md`.
Zwei Linsen (Dialog- & Sprach-UX, Multimodalität) wurden wegen Provider-Ausfall durch Partial-Output + Kurz-Review ersetzt.

### Querschnitt-P0
1. **Undo lügt (Datenverlust-Risiko)** - `engine/tools.rs` (neu angelegte Dateien ohne Undo-Punkt, UI zeigte trotzdem Strg+Z), `layer5_safety/undo.rs` (fehlende Backups still übersprungen, Abbruch mitten in der Schleife), `layer5_safety/desktop_undo.rs` (run()-Ergebnisse ignoriert, Eintrag vor Restore entfernt).
   **Status: Kern gefixt** - created-Marker + Löschen beim Undo, zweiphasige Validierung vor dem Anwenden, atomares Speichern der History, Eintrag erst nach erfolgreichem Restore entfernt, fehlgeschlagene Kommandos werden als Fehler gemeldet. **Offen**: flock gegen parallele Schreiber, Stale-Capture.
2. **Prüfnetz hat Löcher** - `scripts/gate-check.sh` lief nur mit `--lib` + `engine_tests`; `ratchet.py --check` war nirgends verdrahtet.
   **Status: teilweise gefixt** - das Gate fährt jetzt `cargo test --lib --tests` (alle nicht-ignorierten Integrationstests). **Ratchet bleibt abgeschaltet**, weil `ratchet.py --check` aktuell 4 Regressionen meldet (R-01: Rust-Dateien > 1000 Zeilen, größte Datei 1028 Zeilen, unsafe außerhalb shm.rs 13 statt 10, Astal-TS-Datei > 1000 Zeilen) - es muss erst aufgeräumt oder die Baseline bewusst angehoben werden. **Offen**: scoreboard.py-Zählfehler und fehlende Schwellen.
3. **Gedächtnis löscht nicht alles (Datenschutz)** - `layer7_memory.rs` lässt recent_context.json, undo_stack, desktop_undo.json, privacy_blockout.json liegen; `feedback_memory` erkennt Freitext-Geheimnisse nicht; TTL blendet nur aus. **Offen**.
4. **Architektur driftet** - 6+ kopierte On/Off-Wortlisten, Modulzyklen, route.rs-Monolithen. **Offen** (Vorschlag: zentrales `layer4_intent/polarity.rs`).
5. **0-ms-Alltag fehlt, obwohl Logik existiert** - App-Start-Slot, Clipboard-Verlauf, Live-OCR, Kontrast/Farbtools.
   **Status: teilweise** - Weltzeit ist jetzt verdrahtet (`UnitCalcIntent::Timezone` über `parse_unit_calc_clause`; Stufe 0 überlässt Orts-Zeitzonen der Pipeline). **Offen**: app open, Clipboard, OCR, Kontrast/Farb-Slot.
6. **A/B-Rückfrage nennt keine Optionen** (`route_ab.rs`). **Offen**.
7. **Tests vermitteln falsche Sicherheit (ADR-0015)** - z. B. `deep_reasoning_tests.rs` prüft `action_calls` statt `readonly_calls`; `golden_intents.rs`-Fälle ohne Assertion oder hinter `if exists`. **Offen**.
8. **Pill verschluckt Inhalt** - Auto-Collapse 450 ms nach Pointer-Leave, Klick auf Benachrichtigung löscht aus der Historie, Undo-Restzeit unsichtbar. **Offen**.

### Weitere wichtige t1b-Punkte (Auszug)
- **P1**: Flow-Schutz-/Firewall-Meldungen zu technisch; `undo.rs`-Leermeldung ohne Handlungsoption; `react_loop`-Sackgasse ohne Anschlussoptionen; `doctor`-Shell-Befehle statt 1-Klick-Aktion; Telemetrie-„rhetorische Fragen"; `spatial`-Missverständnis-Meldungen; Power-Bestätigung per Syntax-Eingabe statt Buttons; gemischte EN-Fehlertexte (`validator.rs`, `engine/error.rs`).
- **P1**: Test-Härtungen (`deep_reasoning_tests`, `golden_intents` test_17/31/34/48/36/64, `decision_pipeline_tests` A/B-Kontrollfall); Python-/TS-Testlücken (`balo_engine/{intent,match,router}.py`); `ratchet.py`-Regex-Zählung.
- **P2**: Astal-Feinschliff (Tooltip „(Strg+Z)" ohne Shortcut, Kopier-Haken ohne Erfolgsprüfung), `main.rs`-Meldungen, IPC-Logs, `typesafe.rs`-Rückfrage bei gesperrter Aktion, `dev-check.sh`/`dod.sh`.

---

## Was solide ist

- `resolve_safe_user_path` mit NUL-/`..`-/Tresor-Checks vor und nach `canonicalize`.
- IPC: 0700-Staging, Socket 0600, `SO_PEERCRED`, 16-MiB-Frame-Limit, 64-Client-Semaphore.
- Plan-9-Daemons mit `ProtectSystem=strict`, `IPAddressDeny=any`, `UMask=0077`; LLM-Units gehärtet, nur Loopback-Binds.
- x86_64- und aarch64-Evaluation des LLM-Agent-Moduls; CPU-Fallback ohne GPU bestätigt.
- Katalog/Intent-Indizes SHA-synchron, keine Domänen-Überläufe; Decision-Pipeline-Tests für Negation/Komplement; Feedback-Memory begrenzt und 0600.
- Keine `TODO|FIXME|XXX|HACK`-Marker in `src/harness`; kein `std::sync::Mutex` über einem `.await`.

---

## Offene Lücken dieser Konsolidierung

- t1b: 2 von 8 Linsen wurden ersetzt (Provider-Ausfall), Multimodalität ist nur ein Kurz-Review.
- `ratchet.py --check` ist bewusst NICHT im Gate: aktuell 4 Regressionen (R-01: Dateigrößen, unsafe-Zahl, Astal-TS). Erst aufräumen oder Baseline bewusst anheben, dann scharfschalten.
- Kein `cargo check/test`/`nix build` in den Review-Läufen → Befunde sind Quelltext-Lesung, alle Zeitangaben Schätzungen.
- `route.rs` wurde nicht in allen Teilen vollständig nachvollzogen; Python-Backends nur ausschnittsweise gelesen.
- Das zweite persönliche Repo (`balonix-personal`) wurde nicht geprüft.
- Einzelbefunde sind umgebungsabhängig (`BALONIX_ROOT` gesetzt entschärft den git-Spawn; ohne `index.sqlite` entfällt der Search-Worker).
- Bei unterschiedlichen Einstufungen zweier Kinder wurde die höhere Stufe übernommen.
