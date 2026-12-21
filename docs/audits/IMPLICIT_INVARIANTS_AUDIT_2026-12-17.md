# Implizite Invarianten im BalonixOS-Agenten-Kern

> **TL;DR:** Der Audit findet **rund 60 Invarianten**, davon **1 maschinell bewiesen**, **~25 maschinell widerlegt**, **~20 konstruktiv im Code widerlegt** und **~15 offen**. Die drei schlimmsten Klassen: (1) PID-Dateien werden als Prozess-Identität geglaubt → Caffeine kann Suspend dauerhaft blockieren oder fremde Prozesse per SIGTERM töten; (2) Prüfung und Ausführung sehen unterschiedliche Objekte (String-Pfade, `|`-Splitting, `unwrap_or({})`, TOCTOU) → Gates sind umgehbar; (3) „Erfolg" wird aus Text/Datei-Existenz rekonstruiert statt gemessen.

**Prüfstand:** `HEAD 4b8c4738` (`alpha`), Arbeitsbaum schmutzig. Während der Sitzung wurde `undo.rs` von paralleler Arbeit geändert (Property-Tests + `TX_SEQUENCE`); die hier zitierten Ergebnisse gelten für den Stand mit
`undo.rs sha256 630c39ef…`, `firewall.rs e61d1f86…`, `shm.rs 2cee0d12…`, `niri_idle.sh 8a8713d4…`, `display.py 976bd883…`.

**Grenze dieses Audits:** Trust-Boundary-Kern des lokalen Agenten (`system/llm-agent`: Rust-Orchestrator/Harness, Python-Engine `balo_engine`, `scripts/niri/niri_idle.sh`). Nicht abgedeckt: Nix-Module, ASTAL/AGS-UI, Plattform/Boot, Secrets selbst (siehe Abschnitt 6).

---

## 1. Was hier „implizite Invariante" heißt

Eine **Invariante** ist eine Eigenschaft, die für Korrektheit oder Sicherheit eines Codepfads gelten *muss*.

**Implizit** ist sie, wenn sie an der Stelle weder

- durch das Typensystem erzwungen (Rust-Ownership, Newtypes, `Result`-Pflicht), noch
- durch einen expliziten Guard geprüft (`assert!`, `if !cond { return Err }`), noch
- durch einen Test als Gesetz dokumentiert

wird, sondern vom Aufrufer, vom Betriebssystem, von der Umgebung oder von „das passiert schon nicht gleichzeitig" **angenommen** wird.

Klassische Quellen: angenommene Lock-Ordnung, angenommene PID-Lebensdauer, angenommene Kanonisierung, angenommenes „der Aufrufer hat das validiert", angenommener Parse-Erfolg, angenommene Einzelthreadigkeit, angenommene Dateisystem-Atomarität, angenommene LLM-Ausgabeform, angenommene IPC-Rahmung, angenommenes Cleanup im Fehlerpfad.

## 2. Methode & Prüftiefe

1. **Inventur** der Invarianten-Träger im Code (Asserts, Locks, `unsafe`, Kommentare, Pfad-/Netz-/Prozess-Grenzen).
2. **Breitenscan** aller Module in fünf parallelen Arbeitsströmen (Sicherheitskern, Engine/IPC/Plan 9, Scheduler, Talents, Python/Idle-Skript).
3. **Verifikation jeder übernommenen Aussage** am zitierten Code durch den Hauptagenten (Subagenten-Aussagen sind Selbstberichte).
4. **Maschinelle Entscheidung** wo möglich: eine temporäre Probe-Suite (Anhang A) behauptet für jede Invariante die *gute* Eigenschaft. Grün = bewiesen, rot = Gegenbeispiel.
5. **Live-Proben** ohne Nebenwirkungen (Shell/Python-Funktion mit temporärer PID-Datei, `ss`, Byte-Rechnung, `nix-instantiate --parse`).

Status-Codes:

| Code | Bedeutung |
|---|---|
| ✅ | maschinell bewiesen (Probe grün) |
| ❌ | maschinell widerlegt (Probe rot, echte Ausgabe) |
| ❌* | konstruktiv widerlegt (Codebeweis mit konkreter Eingabe/Situation, nicht ausgeführt) |
| ⚪ | offen (Codeanalyse plausibel, nicht entschieden) |

## 3. Ergebnis auf einen Blick

- **Probe-Suite (Anhang A):** 21 Behauptungen → **1 ✅ · 20 ❌**
- **Live-Proben:** 5 → **5 ❌** (Caffeine-PID ×2, LLM-Port, Content-Length, Nix-Paketname)
- **Konstruktiv bewiesene Gegenbeispiele:** 22
- **Offen:** 14
- **Kandidaten aus dem Breitenscan, die nicht einzeln nachgeprüft wurden:** 18 (Anhang B) — bewusst nicht als Befund gezählt.

---

## 4. Katalog

### 4.1 Pfad- und Level-Grenzen (Schutz von Level 0/1)

- **INV-P01 ❌ `classify_path_zone` ist eine Substring-Heuristik.**
  `layer5_safety/mod.rs:87-114`. Probe: `~/diskothek/urlaub.jpg` → `BlackForbidden` (falsch positiv, weil „disko" enthalten ist). Probe: `~/balonixOS/platform` (das Verzeichnis selbst) → `GreenInstant`, weil weder `/platform/` noch `starts_with("platform/")` zutrifft. Die Schwarzliste prüft case-sensitiv, während `is_sensitive_user_path` kleinschreibt.

- **INV-P02 ❌ `resolve_safe_user_path` hat ein TOCTOU-Fenster.**
  `mod.rs:203-235`. Es wird kanonisiert und dann der *Pfad* zurückgegeben, nicht ein Filedescriptor. Zwischen Prüfung und Nutzung kann ein Zwischenverzeichnis durch einen Symlink ersetzt werden. Zusätzlich fällt `canonical_home` bei fehlendem Home still auf den unaufgelösten String zurück. ❌*

- **INV-P03 ❌ Das Gate prüft den Pfad-String, bevor irgendetwas kanonisiert ist.**
  `firewall.rs:427-445` prüft `classify_path_zone`/`is_sensitive_user_path` auf dem rohen Argument; die eigentliche Öffnung passiert später im Talent. ❌*

- **INV-P04 ❌ `validator::validate` akzeptiert absolute Level-0-Pfade.**
  `validator.rs:248-268`. Probe: `file = "~/balonixOS/level0-secrets/agenix/x.nix"` → gültig, weil erst `'/'` entfernt wird und dann `starts_with("level0-secrets")` nicht mehr greift. Die echte Grenze liegt später (`declarative.rs:190`), also antworten zwei Stellen auf dieselbe Sicherheitsfrage (R-01).

- **INV-P05 ❌ Validator und Schreib-Fence sind sich uneins.**
  Probe: `ModifyDeclarativeConfig file="flake.nix"` → `validate` sagt gültig, `is_allowed_declarative_mutation_target` lehnt ab. Fail-closed, aber die Invariante „Validator ist die Grenze" gilt nicht.

- **INV-P06 ❌ `file_io` hat keinen Pfad-Fence.**
  `engine/tools.rs:576-686`. Probe: `verify_safety_gate("file_io", {path: "~/.bashrc"})` → Ok; ebenso `~/.config/autostart/evil.desktop` und `~/.config/systemd/user/evil.service`. Ein einzelner LLM-Tool-Aufruf kann damit Persistenz als Benutzer schreiben. Neue Dateien erhalten `0666 & umask` (`tools.rs:391-395`).

- **INV-P07 ❌ `O_NOFOLLOW` schützt nur die letzte Komponente.**
  `tools.rs:311-333, 500-559`. `assert_no_symlink` läuft vor dem Öffnen; ein Ancestor-Symlink-Wechsel danach wird beim Öffnen verfolgt (TOCTOU). ❌*

- **INV-P08 ❌ Undo schreibt durch Zwischen-Symlinks in Persistenz-Zonen.**
  `undo.rs` Phase 1 prüft nur die letzte Komponente (`orig.is_symlink()`), Phase 2 ruft `cp -f`. Probe: Zielpfad `…/Dokumente/proj/note.md` mit `proj → ~/.config/autostart` → Undo stellt die Datei in `~/.config/autostart` wieder her, obwohl `is_forbidden_undo_target` genau diese Zone schützen soll.

- **INV-P09 ❌ `create_snapshot` prüft seine Ziele nicht.**
  Probe: `create_snapshot("…", [~/.ssh/id_dummy])` kopiert die Vault-Datei in den Undo-Store; erst `undo_last` verweigert später. Führt zu einem dauerhaft festhängenden Undo-Eintrag.

- **INV-P10 ❌ `xdg-open`-Ziele werden nur lexikalisch geprüft.**
  `plan9/plumber/mod.rs:541-583` (Breitenscan): `~/Pictures/link/id_ed25519` mit `link → ~/.ssh` besteht die String-Prüfung und wird an `xdg-open` übergeben. ⚪ Nicht nachgeprüft (Anhang B).

### 4.2 Prozess- und PID-Identität

- **INV-I01 ❌ Die Caffeine-PID-Datei identifiziert keinen Caffeine-Prozess.**
  `scripts/niri/niri_idle.sh:31-37`. Live-Probe: PID eines fremden `sleep` in die Datei geschrieben → `--run-if-awake` führt die Aktion **nicht** aus (Idle-Aktionen dauerhaft unterdrückt), ohne PID-Datei läuft sie. Nach Crash/Reboot + PID-Reuse schläft der Rechner nie wieder ein. ❌

- **INV-I02 ❌ `toggle_idle_inhibit` tötet fremde Prozesse.**
  `balo_engine/domains/display.py:727-747`. Live-Probe gegen die echte Funktion (temporäre PID-Datei, gestubbte Notification): Ergebnis `{'success': True, 'idle_inhibited': False}` und der fremde `sleep`-Prozess war danach **tot** (SIGTERM). Dieselbe Annahme nutzt `system_inspect.rs:178` (`kill -0` → `is_on`). ❌

- **INV-I03 ❌ PID-Reuse zwischen Planung und Signal.**
  `apps_exec.rs:304` (`kill -TERM <pid>`), `voice/runtime.rs:31` (`SIGTERM`/`SIGKILL` auf gespeicherte PID). Kein pidfd, keine Startzeit-Prüfung. ❌*

- **INV-I04 ❌ `comm`-Prüfung ist fail-open.**
  `apps_exec.rs:90`: `!read_to_string(…).map(is_protected_comm).unwrap_or(false)` → ein Lesefehler wird als „nicht geschützt" gewertet und die PID darf terminiert werden. ❌*

### 4.3 Persistenz und Schreibziele

- **INV-F01 ❌ `tar`-Extraktion ist nicht auf das Zielverzeichnis begrenzt.**
  `storage_detective.rs:475` prüft nur die gelisteten Namen. Ein Archiv mit `link → ~/.ssh` gefolgt von `link/authorized_keys` schreibt durch den Symlink. ❌* (nicht ausgeführt, weil es echte Dateien träfe).

- **INV-F02 ❌ Dateiname mit `-` wird zur tar-Option.**
  `storage_detective.rs:399`: `tar --zstd -cf out <name>` ohne `--`. Ein Verzeichnis `-T/etc/passwd` wird als Option interpretiert. ❌*

- **INV-F03 ❌ „Non-clobbering" ist ein `exists()`-Check vor `fs::copy`/`fs::write`.**
  `btrfs_timetravel.rs:188`, `media_tools.rs:183-203`, `venti/mod.rs:595-605`. Ein Dangling-Symlink hat `exists() == false`; der anschließende Kopiervorgang folgt ihm. ❌*

- **INV-F04 ❌ IPC-`peer_cred` ist fail-open.**
  `engine/ipc.rs:331-344`: nur `if let Ok(ucred) = …`; bei Fehler wird die Verbindung trotzdem bedient. Die Socket-Rechte (0600) bleiben als zweite Schicht, aber die UID-Prüfung ist nicht garantiert. ❌*

- **INV-F05 ❌ SHM-Segment-Lebensdauer ist nicht an Clients gekoppelt.**
  `shm.rs:637-651` (Owner unlinkt bei Drop), `engine/mod.rs:62-66` + `shm.rs:233-300` (jede Engine-Instanz öffnet als Owner und initialisiert Header neu). Ein zweiter Start setzt `head`/`tail`/Lock der laufenden Instanz zurück; ein Client an einem alten Mapping spricht mit dem neuen Ring oder liest Nullen. ❌*

### 4.4 Zustandskonsistenz (Memory, Undo-Historie, Feedback, Venti)

- **INV-S01 ❌ A/B-Präferenz-IDs sind nicht eindeutig.**
  `layer7_memory.rs:173-184`. Probe: 3 Einträge (ab_1..ab_3), `ab_2` löschen, neu anlegen → wieder `ab_3`. `delete_ab_preference("ab_3")` löscht danach beide.

- **INV-S02 ❌ State-Dateien überleben keinen Crash.**
  `layer7_memory.rs:120-142`: `fs::write` ohne tmp+rename; ein Parse-Fehler beim Laden wird als „leerer Zustand" interpretiert und beim nächsten Speichern überschrieben. Gleiches Muster in `calendar_notes.py:110-118` und `mcp_hub.py:104-125`.

- **INV-S03 ❌ Fertige Jobs werden nicht garantiert genau einmal ausgeliefert.**
  `layer7_memory.rs:215-231`: load → mark → save ohne Lock; zwei Konsumenten liefern denselben Job doppelt.

- **INV-S04 ❌ Feedback-Memory hat einen festen tmp-Pfad ohne Lock.**
  `feedback_memory/mod.rs:382-391`: `feedback_memory.json.tmp` ist für alle Writer derselbe; parallele Write/Rename-Sequenzen können einen korrupten tmp über die gute Datei rennen. `save_entries` verwirft alle Fehler und der Aufrufer meldet trotzdem `Some(entry)`.

- **INV-S05 ❌ Undo-Historie verliert Einträge bei parallelen Snapshots.**
  `undo.rs:96-108`: load → push → save ohne Lock (der tmp+rename macht nur den einzelnen Save atomar).

- **INV-S06 ✅ Tx-IDs sind eindeutig** (aktueller Stand).
  Während der Sitzung wurde `TX_SEQUENCE` ergänzt; vorher kollidierten zwei Snapshots in derselben Millisekunde. Der Fix ist im Arbeitsbaum, nicht committet.

- **INV-S07 ❌ `monitors.kdl` wird ohne Lock und ohne tmp+rename gelesen/geschrieben.**
  `display.py:772-790`: zwei schnelle Aufrufe überschreiben sich; ein Abbruch nach `open("w")` hinterlässt eine leere Datei.

- **INV-S08 ❌ Existenz einer Datei wird als Erfolg des *aktuellen* Laufs gewertet.**
  `vision.py:54-85` (`focused_window.jpg`), `voice.py:168-177` (`mic_<n>s.wav`): alte Datei bleibt liegen, zweiter Lauf schlägt fehl, `success: True` mit altem Inhalt.

- „OK"-Acks: **INV-S09 ❌** `studio/brightness.rs:15` behandelt `Ok(0)` (EOF) als Erfolg; **INV-S10 ❌** `audio.py:166-167` ignoriert den Returncode von `wpctl` und meldet immer `success: True`.

- **INV-S11 ❌ Venti: parallele Seals kollidieren auf tmp-Namen.**
  `plan9/venti/mod.rs:145-159, 343-364` (Breitenscan): tmp = `…tmp.<pid>` bzw. konstant `json.tmp`; Snapshot-IDs per check-then-use. ⚪ Nicht nachgeprüft (Anhang B).

### 4.5 IPC und Shared Memory

- **INV-M01 ✅ `ShmHeader` ist exakt 64 Byte** (`SHM_HEADER_SIZE`). Probe grün; es fehlt aber ein `const assert!`, das die Annahme bei künftigen Feldänderungen bricht.

- **INV-M02 ❌ Kapazität des Segments wird beim Öffnen nicht geprüft.**
  Probe: Owner 1 MiB, Client öffnet mit 2 MiB → erfolgreich gemappt; Zugriff jenseits des Segments wäre SIGBUS. `validate_header` (`shm.rs:303-322`) prüft nur Magic/Version, nicht `capacity`.

- **INV-M03 ❌ Der Write-Lock ist von einem lebenden Besitzer stehlbar.**
  `shm.rs:108-121`: `age >= 3` Sekunden genügt, unabhängig von Liveness. Der Besitzer merkt es erst bei der nächsten Ownership-Prüfung zwischen Kopier-Chunks. ❌*

- **INV-M04 ❌ Lock-Identität ist eine PID.**
  `shm.rs:71-154`: Nach PID-Reuse kann `release_write_lock` den Lock eines anderen Besitzers freigeben; ein verschachtelter Acquire im selben Prozess läuft in einen Timeout statt in einen klaren Fehler. ❌*

- **INV-M05 ❌ Reader vs. Writer ist ein Datenrennen (UB).**
  `shm.rs:479-597`: `read_slot` liest Header-Bytes mit `ptr::read` (nicht-atomar), während ein Writer sie schreibt. `unsafe impl Send/Sync` behauptet das Gegenteil. ⚪/UB (nicht als Test entscheidbar, Sprachmodell-Verstoß).

- **INV-M06 ❌ Ein abgebrochener Write hinterlässt einen unfertigen Slot im lesbaren Fenster.**
  `shm.rs:386-470`: `head` wird per `fetch_add` reserviert, alle Abbrüche kehren ohne Rollback zurück. Leser sehen `Invalid slot magic: 0x0`; der Tail bleibt stehen, bis das Sliding-Window ihn überrollt. ⚪ (Erholung möglich, aber verzögert).

- **INV-M07 ❌ `read_slot_and_advance` setzt einen einzigen Consumer voraus.**
  `shm.rs:601-613` + `ipc.rs:490`: mehrere Verbindungs-Tasks teilen sich einen globalen Tail. Ein Consumer verliert Frames, sobald ein anderer den Tail weiterzieht. ❌*

- **INV-M08 ❌ `tail`-Überlauf durch verschränkte Updates.**
  `shm.rs:380, 616-634` (Breitenscan): Writer-Drop-Fenster und Consumer berechnen `next` aus unterschiedlich gelesenen Tail-Werten. ⚪ Nicht nachgeprüft (Anhang B).

- **INV-M09 ❌ Wire-Format und `repr(C)`-Struct divergieren.**
  Probe: `size_of::<IpcFrameHeader>() = 24`, `IpcFrameHeader::SIZE = 20` (Padding). Heute wird Feld für Feld serialisiert; ein künftiges `ptr::read` des Headers würde `shm_offset` verschieben. ❌

- **INV-M10 ❌ `shm_offset` wird nach dem Konsum weitergereicht.**
  `ipc.rs:488-508, 564-570` (Breitenscan): Payload wurde bereits in einen Vec kopiert und `tail` vorgerückt, aber das Paket trägt den Offset weiter. Downstream-Re-Reads laufen ins Leere oder lesen (ABA) einen anderen Slot. ⚪ Nicht nachgeprüft (Anhang B).

### 4.6 Divergenz zwischen Validierung und Ausführung

- **INV-G01 ❌ Ungültige Tool-Parameter werden still zu `{}` und dann ausgeführt.**
  `engine/react.rs:212-216`. Probe: `[ACTION:undo_last {broken]` → `Some(("undo_last", {}))`; `undo_last` würde das letzte File-Undo ausführen. Das Gate prüft danach die leeren Parameter.

- **INV-G02 ❌ Das Gate inspiziert nur „erkennbare" Pfad-Kandidaten.**
  `react.rs:424-480`: Strings werden nur bei Präfix `/ ~ ./ ../` oder in einer festen Key-Liste geprüft. Ein künftiges Talent mit `input_path`/`output_dir` fällt durch. Für die heutigen 4 Registry-Tools latent, nicht akut. ❌*

- **INV-G03 ❌ Gate und Talent sehen unterschiedliche Argumente bei `|`.**
  `firewall.rs:427-445` prüft nur den Teil vor `|`; das Talent erhält den vollen String. Heute scheitert z. B. `file read /tmp/x|~/.ssh/id` anschließend an `must_exist` (fail-closed), aber die Invariante „geprüftes Objekt = ausgeführtes Objekt" ist falsch. Dazu inkonsistent: der `web read`-Zweig splittet nicht. ❌*

- **INV-G04 ❌ KDL-Snippet-Blockliste ist unvollständig.**
  Probe: `Mod+X { spawn "rm" "-rf" "~/Dokumente"; }` ist laut Validator gültig. Geschützte Keybinds werden per Substring verglichen (`"mod+return"` mit Leerzeichen umgeht sie). `validator.rs:154-211`.

- **INV-G05 ❌ Falscher JSON-Typ gilt als gültig.**
  Probe: `ConfigureAudio profile = 5` → `validate` gültig, weil jeder Regelkörper `as_str()` mit `if let` prüft. `validator.rs:64-68, 116-125`.

- **INV-G06 ❌ `to_intent` baut KDL durch ungeschützte Interpolation.**
  `typesafe.rs:236-263`: `key`/`command`/`app_id` werden unescaped in KDL-Text gesetzt. Die Pfade sind heute unerreichbar (`classify` erzeugt nur Install/Uninstall/QueryStatus/SecurityViolation) → latent. ❌*

- **INV-G07 ❌ `is_readonly_tool` und der Dispatcher können auseinanderlaufen.**
  `helpers.rs:38-60` entscheidet über Erlaubnis, `dispatch_llm_tool_call` entscheidet über Ausführung. Beispiel `system foo`: als read-only erlaubt, fällt im Dispatcher in die mutierende Fallback-Kette. ⚪ Nicht nachgeprüft (Anhang B).

- **INV-G08 ❌ Erfolg wird aus Emoji-Präfixen rekonstruiert.**
  `react_loop.rs:620-623`, `dispatch/extended.rs:44-52`: `ok = !starts_with("⚠️"|"🚨"|"🛡️")`. Talents mit anderen Fehlertexten gelten als erfolgreich; multi-action stoppt ggf. nicht beim ersten Fehler. ⚪ Nicht nachgeprüft (Anhang B).

- **INV-G09 ❌ `install <pkg>` verwirft alles nach dem ersten Token.**
  `dispatch/mod.rs:136-144`: `[ACTION:install firefox thunderbird]` installiert nur firefox, die Antwort kann aber beide behaupten. ⚪

### 4.7 LLM-Ausgabe → Aktion

- **INV-L01 ❌ Unvollständige `[ACTION:`-Tags leaken in die UI und werden still verworfen.**
  Probe: `[ACTION:file_io {"path": "x"` → finale Antwort enthält den rohen Tag. `react.rs:170-230`.

- **INV-L02 ❌ Tags werden nur in Großschreibung erkannt.**
  Probe: `[action:undo_last]` wird nicht extrahiert und bleibt sichtbar. `helpers::parse_action_tags` (`helpers.rs:14-35`) ist ebenfalls case-sensitiv.

- **INV-L03 ❌ `parse_action_tags` bricht bei fehlendem `]` still ab und verschluckt den Rest.**
  `helpers.rs:19-23`: `[ACTION:app open foo [ACTION:media pause` → ein korrupter Befehl, die zweite Aktion verschwindet; `]` innerhalb von Argumenten (`bericht [2024].pdf`) zerschneidet den Befehl ebenfalls.

- **INV-L04 ❌ ReAct-Engine zielt auf Port 8080, laufend ist 8089.**
  `engine/react.rs:44` (`LocalLlmBridge::new(8080)`); `ss -ltn` zeigt nur 8089 (Chat) und 8090 (Embeddings). Jede `UserQuery` über den IPC-ReAct-Pfad (`engine/mod.rs:137-155`, `engine/ipc.rs:537-563`) läuft damit ins Connection-Refused, solange kein Proxy auf 8080 existiert. ❌

- **INV-L05 ❌ Context-Pruning paniced bei Nicht-ASCII an der Byte-Grenze.**
  Probe: 101×`a` + `ä` + … mit Budget 6144 → Panic `start byte index 102 is not a char boundary` (`engine/context.rs:111`). Der Panic reißt den `execute_loop`-Task ab.

- **INV-L06 ❌ Farbparser paniced bei Nicht-ASCII.**
  Probe: `parse_color("#aä")` → Panic `end byte index 2 is not a char boundary` (`plan9/plumber/color.rs:25`). Erreichbar über beliebige geroutete Nutzereingabe.

- **INV-L07 ❌ `to_lowercase()`-Offsets werden auf den Originalstring angewandt.**
  `helpers.rs:268-281`: bei `ẞ` (3 Byte) → `ß` (2 Byte) verschieben sich die gefundenen Positionen; `&query[..links_pos]` paniced oder zerschneidet falsch. ❌*

- **INV-L08 ⚪ `sanitize_llm_response` ist idempotent und erzeugt kein unbalanciertes Markdown.** Die Bold-/Backtick-Reparatur ist heuristisch; nicht entschieden.

### 4.8 Netz und SSRF

- **INV-N01 ❌ `validate_public_web_url` ist reine Stringprüfung.**
  `layer5_safety/mod.rs:292-340`: keine DNS-Auflösung, kein Pinning. Ein Angreifer-Domainname mit A-Record `127.0.0.1` (oder Rebinding TTL 0) besteht die Prüfung; erst der HTTP-Client löst auf. ❌*

- **INV-N02 ❌ Die WebRead-Prüfung bindet die Verbindung nicht.**
  `calendar_web.rs:489-526`: Das Python-Snippet prüft `getaddrinfo` einmal, danach löst `urllib` erneut auf (DNS-Rebinding); zudem gelten Proxy-Umgebungsvariablen. Redirects sind korrekt blockiert. ❌*

- **INV-N03 ⚪ `xdg-open` für geprüfte URLs:** Der String-Check schützt den Agenten, nicht den Browser vor einer Redirect-Kette. Bewusste Grenze, niedrige Schwere.

### 4.9 Undo, Rollback und Teil-Ausführung

- **INV-U01 ❌ „Bei Fehler vollständig zurückgerollt" ist nicht garantiert.**
  `declarative.rs:233-242`: Bei Schreibfehler wird `undo_last()` mit `let _ =` aufgerufen und trotzdem „vollständig zurückgerollt" gemeldet. Neu angelegte Dateien haben kein Backup und kein `created`-Flag (`create_snapshot` überspringt sie), sind also nicht undo-bar. Zwischen Prüfung und `fs::write` liegt ein TOCTOU-Fenster (Symlink-Austausch). ❌*

- **INV-U02 ❌ Snapshot-Fehler wird vor einer echten Mutation ignoriert.**
  `route_semantic/exec.rs:51-63`: `let _ = create_snapshot(...)`, danach läuft `settings_backend.py action` unbedingt. Bei voller Platte / Read-only-History gibt es keine Undo-Möglichkeit, aber die Aktion wird ausgeführt.

- **INV-U03 ❌ Decision-Pipeline: All-or-Escalate gilt nur beim Planen, nicht beim Ausführen.**
  `decision_pipeline/mod.rs:390-445` nutzt `?`/`.ok()?` mitten in der Ausführungsschleife. Scheitert Schritt 2 nach erfolgreichem Schritt 1, gibt die Funktion `None` zurück; `route.rs:649-660` fährt mit der nächsten Kaskadenstufe fort (LLM wendet denselben Prompt erneut an). Teilergebnis bleibt, Antwort behauptet nichts davon. ❌*

- **INV-U04 ❌ Observe-Turn kann mutierende Aktionen ausführen.**
  `react_loop.rs:441-476` + `can_execute_mutating` (`react_loop.rs:328-330`): Mutierende Aufrufe werden „deferred", aber wenn in derselben Runde keine neue Read-only-Aktion lief, werden die deferred Mutations ausgeführt. Der Systemprompt definiert Observe als „NUR Lese-Werkzeuge". ❌*

- **INV-U05 ⚪ Undo-Zuordnung in `route.rs:29-43`:** Die Antwort hängt die zuletzt aufgetauchte Transaktion an, ohne zu prüfen, ob sie von diesem Aufruf stammt (paralleler Writer).

### 4.10 Desktop-Fokus, Zwischenablage, Kontext

- **INV-D01 ❌ TerminalShield prüft den Fokus vor, tippt aber danach.**
  `actions.py:53-74`: Fokus wird gelesen, dann `wtype` gestartet. Fokuswechsel in diesem Fenster tippt Shell-Kommandos ins Terminal, genau was der Shield verhindern soll. `--force` umgeht ihn explizit.

- **INV-D02 ❌ Der LLM-Snapshot liest Schlüssel, die `get_full_context` nicht liefert.**
  `system_info.py:570,621-625` liest `focused_app_id`, `window_title`, `open_windows`; `context.py:156-165` liefert `window`, `selection`, `is_terminal`. Alle drei Zugriffe fallen immer auf Defaults (`desktop`, `""`, `[]`).

- **INV-D03 ❌ SecretShield prüft Fokus, nicht die Quelle der Zwischenablage.**
  `context.py:81-139`: Ist der Passwortmanager nicht mehr fokussiert, wird die zuvor kopierte Zwischenablage gelesen. Zusätzlich TOCTOU zwischen Fokus-Abfrage und `wl-paste` (`0.5 s` Timeout).

- **INV-D04 ❌ `looks_like_secret` ist eine offene Denylist als Gate.**
  `layer3_perception/mod.rs:208-218`: Kreditkarte mit Leerzeichen oder 20-Zeichen-Passwort ohne Sonderzeichen passiert und geht an das LLM. (AGENTS.md §12.5 verbietet genau dieses Muster.)

- **INV-D05 ❌ Vision: Screenshot-Schutz gilt dem fokussierten Fenster, `grim` fotografiert den Monitor.**
  `vision.py:40-68`; TOCTOU bis zur Aufnahme; `get_base64_image` prüft `real_path.startswith(real_dir)` ohne Verzeichnisgrenze (`/run/user/1000/vision-backup/…` passiert).

### 4.11 Caffeine / Idle (die aktuell offenen Änderungen)

- **INV-C01 ❌ PID-Identität** (siehe INV-I01/I02): stale PID + Reuse → Suspend blockiert oder fremder Prozess getötet. Maschinell bestätigt.
- **INV-C02 ❌ Producer und Consumer einigen sich nicht auf den Pfad.** `niri_idle.sh:12` liest `BALONIX_CAFFEINE_PID_FILE` **vor** dem Sourcen von `niri_idle.env`; `display.py:37` kennt die Variable gar nicht und nutzt immer `~/.cache/balonix/idle_inhibit.pid`.
- **INV-C03 ❌ Ein Timeout nach dem Start hinterlässt einen verwaisten Inhibitor.** `display.py:749-766`: `niri … power-on-monitors` hat `timeout=1.5`; `TimeoutExpired` ist nicht gefangen. Der Inhibitor läuft und die PID-Datei ist geschrieben, der Aufrufer sieht aber einen Fehler. Ein Retry startet einen zweiten Inhibitor und überschreibt die PID-Datei → der erste ist nie mehr abschaltbar. ❌*
- **INV-C04 ❌ Check und Aktion sind nicht atomar.** `niri_idle.sh:40-44`: zwischen `kill -0` und `exec` kann Caffeine starten; ein bereits ausgelöster `systemctl suspend` wird durch einen Idle-Inhibitor nicht angehalten.
- **INV-C05 ❌ `SELF_QUOTED` verschluckt einen `cd`-Fehler.** `niri_idle.sh:47` hat nur `set -u`, nicht `-e`; `pwd` liefert bei fehlgeschlagenem `cd` das aktuelle Verzeichnis → Idle-Aktionen rufen ein falsches Skript. Niedrig.

### 4.12 Sandboxing (Landlock)

- **INV-SB01 ❌ Der Doc-Kommentar verspricht Vault-Schutz, der Code grantet ihn.** `landlock.rs:60-69` nimmt `cwd` als Workdir; `add_rw_excluding_git_hooks` (`164-203`) erteilt vollem RW auf *alle* Kinder außer `.git/hooks|config`. Läuft die Engine mit `cwd=$HOME` oder `extra_rw=[$HOME]`, sind `~/.ssh`, `~/.gnupg`, `/run/agenix` lesbar/schreibbar. ❌*

- **INV-SB02 ❌ `pre_exec` führt Allokationen/Stat/`read_dir` nach dem Fork aus.** `landlock.rs:320-333` → `apply()`; zwischen Fork und Exec sind nur async-signal-sichere Operationen zulässig. In einem Multithread-Prozess kann das Kind am malloc-Lock hängen. ❌* (plausibel, nicht reproduziert)

- **INV-SB03 ❌ Landlock ist Dateisystem-only.** `landlock.rs:244-246, 309`: kein Netzwerk- oder Signal-Scope (ABI 4+). Ein confined Parser kann Daten per TCP exfiltrieren.

---

## 5. Top-Risiken (empfohlene Reihenfolge)

1. **PID-Dateien als Identität** (Caffeine, Voice, App-Kill): pidfd oder `/proc/<pid>/stat`-Startzeit speichern; vor jedem Signal erneut vergleichen. Heute kann der Agent fremde Prozesse beenden.
2. **`file_io` ohne Pfad-Fence**: Der Tool-Harness kann Persistenzpfade (`.bashrc`, Autostart, systemd-user) schreiben. Fence auf erlaubte Zonen oder völlig aus dem LLM-Toolset entfernen.
3. **Malformed Tool-Call → `{}` → Ausführung**: Parse-Fehler müssen den Aufruf verwerfen, nicht mit Defaults ausführen.
4. **Validator ≠ Ausführung** (Nix-Pfad, KDL-Blocklist, Param-Typ): die eine Sicherheitsfrage an genau einer Stelle beantworten (R-01); Blocklisten durch strukturelle Prüfung ersetzen (ADR-0015).
5. **Teil-Ausführung ohne Rollback** (Decision-Pipeline, declarative apply, Catalog-Snapshot): vor jeder Mutation prüfen oder ehrlich „teilweise ausgeführt" melden.
6. **`validate_nix_syntax` ist kein Nix-Parser**: `nix-instantiate --parse` verwenden; `{ a = ; }` passiert derzeit jedes Gate.
7. **ReAct-Port 8080**: toter Produktionspfad, sobald keine Proxy-Weiterleitung existiert.
8. **SHM**: Kapazitätsprüfung, Ownership-Modell, Reader-Synchronisation; mindestens `const assert!` auf die Header-Größe.

## 6. Was dieses Audit nicht abdeckt

- NixOS-Module, Boot/Plattform/LUKS/TPM2 (Level 1), Secrets selbst (Level 0).
- ASTAL/AGS-UI (Level 3), Niri-KDL-Semantik, PipeWire/HRTF.
- Das Verhalten des Modells (Prompt-Injection-Widerstand des LLM selbst) — nur die Gates um es herum.
- Kryptografie der Plan-9-Dienste (Venti/Factotum) im Detail.

## 7. Reproduzierbarkeit

```bash
# Probe-Suite (temporär, Quelle in Anhang A; nach dem Lauf entfernt)
nix develop ~/balonixOS --command bash -c \
  'cd ~/balonixOS/system/llm-agent/orchestrator && cargo test --test zz_invariants_probe -- --test-threads=1'

# Live-Port
ss -ltn | grep -E ':(808[0-9]|809[0-9])'

# Content-Length (Zeichen vs. Bytes)
python3 -c 'body="{\"prompt\":\"läuft\"}"; print(len(body), len(body.encode()))'

# Nix-Identität
printf '{ x = [ 7zip ]; }' > /tmp/inv.nix && nix-instantiate --parse /tmp/inv.nix
```

---

## Anhang A: Probe-Suite (Quelle)

> Temporär als `tests/zz_invariants_probe.rs` angelegt, mit der echten Crate ausgeführt (Ergebnis: **1 passed, 20 failed**), danach entfernt. Jeder Test behauptet die *gute* Invariante; ein roter Test ist das Gegenbeispiel. Die hier abgedruckte Fassung ist kompakt nachgebildet (Logik identisch, Kommentare und Fehlertexte gekürzt).

```rust
use balonixos_orchestrator::engine::react::ReActEngine;
use balonixos_orchestrator::engine::shm::{SharedMemoryRing, ShmHeader, SHM_HEADER_SIZE};
use balonixos_orchestrator::harness::layer5_safety::{SafetyCage, SafetyZone};
use balonixos_orchestrator::harness::layer6_talents::schedule::ScheduleIntent;
use balonixos_orchestrator::harness::layer7_memory::MemoryStore;
use balonixos_orchestrator::intent::Intent;
use balonixos_orchestrator::validator;
use serde_json::json;
use std::collections::HashMap;

fn intent(skill: &str, params: &[(&str, serde_json::Value)]) -> Intent {
    let mut map = HashMap::new();
    for (k, v) in params { map.insert((*k).to_string(), v.clone()); }
    Intent { skill: skill.to_string(), version: "1".to_string(), params: map }
}

#[test] fn inv_shm_header_is_exactly_64_bytes() {
    assert_eq!(std::mem::size_of::<ShmHeader>(), SHM_HEADER_SIZE);
}

#[test] fn inv_shm_client_capacity_must_match_owner() {
    let name = format!("/balonix_probe_{}", std::process::id());
    let owner = SharedMemoryRing::create_or_open(&name, 1 << 20, true).expect("owner");
    let client = SharedMemoryRing::create_or_open(&name, 2 << 20, false);
    assert!(client.is_err(), "client mapped {} bytes onto a {} byte segment",
        2 << 20, 1 << 20);
    drop(client); drop(owner);
}

#[test] fn inv_nix_syntax_validator_rejects_invalid_nix() {
    let d = SafetyCage::validate_nix_syntax("x.nix", "{ a = ; }");
    assert!(!d.valid, "invalid Nix `{{ a = ; }}` was reported as valid");
}

#[test] fn inv_nix_syntax_validator_accepts_valid_nix() {
    let d = SafetyCage::validate_nix_syntax("x.nix", "x = ''{'';");
    assert!(d.valid, "valid Nix indented string containing a brace was rejected");
}

#[test] fn inv_path_zone_does_not_block_harmless_paths() {
    let z = SafetyCage::classify_path_zone("~/diskothek/urlaub.jpg");
    assert_eq!(z, SafetyZone::GreenInstant, "harmless path classified as {:?}", z);
}

#[test] fn inv_platform_directory_itself_is_black() {
    let z = SafetyCage::classify_path_zone("~/balonixOS/platform");
    assert_eq!(z, SafetyZone::BlackForbidden, "platform dir itself classified {:?}", z);
}

#[test] fn inv_unclosed_action_never_leaks_to_ui() {
    let (clean, _) = ReActEngine::extract_action_and_clean_thought("[ACTION:file_io {\"path\": \"x\"");
    assert!(!clean.contains("[ACTION:"), "unclosed action tag leaked: {clean:?}");
}

#[test] fn inv_action_tag_is_recognised_case_insensitively() {
    let (clean, act) = ReActEngine::extract_action_and_clean_thought("[action:undo_last]");
    assert!(act.is_some() || !clean.contains("[action:"), "lowercase tag leaked: {clean:?}");
}

#[test] fn inv_malformed_params_never_execute_a_tool() {
    let (_, act) = ReActEngine::extract_action_and_clean_thought("[ACTION:undo_last {broken]");
    assert!(act.is_none(), "malformed JSON became params {{}} and would execute: {:?}", act);
}

#[test] fn inv_file_io_gate_blocks_persistence_targets() {
    for p in ["~/.bashrc", "~/.config/autostart/evil.desktop", "~/.config/systemd/user/evil.service"] {
        let r = ReActEngine::verify_safety_gate("file_io",
            &json!({"action": "write", "path": p, "content": "x"}));
        assert!(r.is_err(), "gate allowed persistence write to {p}");
    }
}

#[test] fn inv_validator_agrees_with_the_mutation_fence() {
    let i = intent("ModifyDeclarativeConfig", &[
        ("file", json!("flake.nix")), ("action", json!("set")),
        ("snippet", json!("services.printing.enable = true;"))]);
    let v = validator::validate(&i);
    assert!(!v.valid, "validator accepted flake.nix although the writer fence rejects it: {:?}", v.errors);
}

#[test] fn inv_validator_blocks_level0_even_for_absolute_paths() {
    let i = intent("ModifyDeclarativeConfig", &[
        ("file", json!("~/balonixOS/level0-secrets/agenix/x.nix")),
        ("action", json!("set")), ("snippet", json!("{}"))]);
    assert!(!validator::validate(&i).valid, "validator accepted an absolute Level-0 path");
}

#[test] fn inv_kdl_snippet_cannot_spawn_arbitrary_programs() {
    let i = intent("ConfigureNiriKdl", &[
        ("target", json!("keybinds")), ("action", json!("add")),
        ("kdl_snippet", json!("Mod+X { spawn \"rm\" \"-rf\" \"~/Dokumente\"; }"))]);
    assert!(!validator::validate(&i).valid, "validator accepted spawn rm -rf");
}

#[test] fn inv_ab_preference_ids_are_unique() {
    let home = std::env::temp_dir().join(format!("inv-ab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home); std::fs::create_dir_all(&home).unwrap();
    let store = MemoryStore::new(home.to_str().unwrap());
    let a = store.record_ab_choice("eins", "t1", "L1");
    let b = store.record_ab_choice("zwei", "t2", "L2");
    let c = store.record_ab_choice("drei", "t3", "L3");
    assert_eq!((a.id, b.id, c.id), ("ab_1".into(), "ab_2".into(), "ab_3".into()));
    store.delete_ab_preference("ab_2");
    let d = store.record_ab_choice("vier", "t4", "L4");
    assert_ne!(d.id, "ab_3", "new entry reused existing id ab_3");
    let _ = std::fs::remove_dir_all(&home);
}

#[test] fn inv_scheduled_power_needs_the_confirm_token_too() {
    let parsed = ScheduleIntent::parse_tool("schedule add \"in 1m\" | power poweroff");
    assert!(parsed.is_err(), "scheduled poweroff reachable without token: {:?}", parsed);
}

// ── zweiter Block ──
use balonixos_orchestrator::engine::context::{ContextSlice, SliceKind};
use balonixos_orchestrator::engine::ipc::IpcFrameHeader;
use balonixos_orchestrator::harness::layer5_safety::ZeroCostUndoManager;
use balonixos_orchestrator::plan9::plumber::color::parse_color;
use std::borrow::Cow;

#[test] fn inv_undo_refuses_target_resolving_into_persistence_zone() {
    let home = std::env::temp_dir().join(format!("inv-undo-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".config/autostart")).unwrap();
    std::fs::create_dir_all(home.join("Dokumente")).unwrap();
    std::os::unix::fs::symlink(home.join(".config/autostart"), home.join("Dokumente/proj")).unwrap();
    let target = home.join("Dokumente/proj/note.md");
    std::fs::write(&target, "alt").unwrap();
    let mgr = ZeroCostUndoManager::new(home.to_str().unwrap());
    mgr.create_snapshot("probe", std::slice::from_ref(&target)).unwrap();
    std::fs::write(&target, "neu").unwrap();
    assert!(mgr.undo_last().is_err(), "undo wrote through an intermediate symlink");
    let _ = std::fs::remove_dir_all(&home);
}

#[test] fn inv_snapshot_refuses_sensitive_target() {
    let home = std::env::temp_dir().join(format!("inv-snap-vault-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let fake_key = home.join(".ssh/id_dummy");
    std::fs::write(&fake_key, "dummy").unwrap();
    let mgr = ZeroCostUndoManager::new(home.to_str().unwrap());
    assert!(mgr.create_snapshot("probe", std::slice::from_ref(&fake_key)).is_err(),
        "create_snapshot copied a vault file into the undo store");
    let _ = std::fs::remove_dir_all(&home);
}

#[test] fn inv_validator_rejects_wrong_param_type() {
    let i = intent("ConfigureAudio", &[("profile", json!(5))]);
    let v = validator::validate(&i);
    assert!(!v.valid, "string param given as number passed validation: {:?}", v.errors);
}

#[test] fn inv_ipc_wire_header_matches_struct() {
    assert_eq!(std::mem::size_of::<IpcFrameHeader>(), IpcFrameHeader::SIZE);
}

#[test] fn inv_color_parser_handles_non_ascii() {
    let _ = parse_color("#aä");
}

#[test] fn inv_context_prune_no_panic() {
    let content = format!("{}ä{}", "a".repeat(101), "b".repeat(6143));
    let mut slice = ContextSlice::new(SliceKind::ReActHistory, Cow::Owned(content), 1536);
    slice.prune_fifo_to_budget();
}
```

## Anhang B: Kandidaten aus dem Breitenscan, nicht einzeln nachgeprüft

Diese Einträge stammen aus der Modul-Inventur, wurden aber nicht vom Hauptagenten am Code verifiziert. Sie sind **Hinweise**, keine Befunde im Sinne des Katalogs:

- `shm.rs`: Tail-Überlauf durch verschränkte Writer/Consumer-Updates; `shm_offset` nach Konsum weitergereicht; `read_slot` vertraut `payload_len`/`crc32 == 0`.
- `ipc.rs`: `shm_offset`-ABA; `.bs_<pid>`-Staging-Cleanup über PID-Namespace-Grenzen.
- `catalog_index.rs`: Meta/Item-Vektor-Paarung nur positionsbasiert, wenn `bin_sha256` fehlt.
- `route.rs`: Undo-Zuordnung zur Antwort über „letzte Transaktion" ohne Lock.
- `helpers.rs`/`extended.rs`: `is_readonly_tool` vs. Dispatcher-Divergenz; Emoji-Präfix als Erfolgs-Signal; `install` nur erstes Token.
- `route.rs`: explizite Suche mit 0 Treffern → endgültige Antwort ohne LLM, obwohl der Index fehlen kann.
- `plumber`: Pfad-Zonencheck ohne Kanonisierung; semantische Ports mit Interpreter-Allowlist (`bash -c`, `python3 -c`, `awk BEGIN{system}`).
- `venti`: tmp-Namenskollisionen, Snapshot-ID check-then-use, Restore-non-clobber-Race.
- `storage_detective`/`btrfs`/`media_tools`: tar-Symlink-Escape, `-`-Dateinamen, dangling-Symlink beim Kopieren.
- `voice`: PID-Dateien, unvollständiges WAV nach SIGKILL, `recv(4096)` bei Blender.
- `vision`: grim-/magick-Kinderleak bei Timeout; SecretShield vor Monitoraufnahme.
- `calendar_notes`/`mcp_hub`: Parse-Fehler → Defaults → Überschreiben.
- `match.py`: Index-Paar und Query-Dimension nicht geprüft.
- `post_verify.rs`: `Verified` ohne Vorher-Messung.
- `factotum`: dokumentierte Zero-Trust-Invarianten (kein LLM im Krypto-Pfad) nur per Review, nicht per Test.
