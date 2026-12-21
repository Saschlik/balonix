# BalonixOS — Agentic Desktop Engine (`balo-engine`)

> **Stack-Hinweis (ADR-0009):** Der aktuelle Shell-Stack ist **AGS4 / Astal (GTK4)** (`configs/astal/`).

> *Architektur-Spezifikation für die interaktive, kontextsensitive Desktop-KI-Engine von BalonixOS (v0.2).*

---

## 1. Vision & Leitgedanke

BalonixOS transformiert den bisherigen System-Harness (v0.1 – der rein deklarative NixOS-Mechaniker) in eine **ganzheitliche, interaktive Desktop-Engine (`balo-engine`)**.

Im Gegensatz zu monolithischen Cloud-Assistenten (wie Microsoft Copilot oder Apple Intelligence) basiert `balo-engine` auf vier unverrückbaren Säulen:
1. **Semantischer Röntgenblick statt Pixel-Raten:**  
   Die Engine nutzt die native Wayland JSON-IPC von Niri (`niri msg --json focused-window`), Linux Accessibility (AT-SPI) und Wayland Selections, um den semantischen Kontext in < 5 ms zu verstehen – ohne ressourcenfressende OCR oder blinde Mausklicks.
2. **App-Steuerung via Model Context Protocol (MCP):**  
   Kreativ- und Fachanwendungen (wie Blender, Inkscape, Kdenlive) werden über standardisierte MCP-Connectors (z. B. Blenders native Python-API `bpy`) gesteuert. Aktionen gelingen deterministisch in Millisekunden.
3. **Wayland Text-Injektion („Type-into-Focus“):**  
   Antworten, Übersetzungen, Code-Snippets oder kreative Texte werden direkt an die Cursor-Position des aktiven Eingabefeldes übergeben.
4. **Hardware-Unabhängigkeit & Privatsphäre:**  
   Funktioniert extrem ressourcensparend auf kleineren GPUs (z. B. Pascal GTX 1080 via schneller Text-Modelle) und skaliert nahtlos auf lokale Vision-Modelle oder optionale Cloud-Backends.

---

## 2. Das 4-Ebenen-Sicherheitsmodell (Level 0 – 3)

| Ebene | Komponente | Sicherheitsgarantie & Invariante |
|---|---|---|
| **Level 0 (Secrets & Identity)** | Agenix Secret Vault, `SecretShield` | **Absolutes Mitleseverbot:** Wenn das aktive Fenster ein Passwortmanager (`keepassxc`, `bitwarden`, `1password`) ist, verweigert die Engine strikt das Auslesen von Zwischenablage und Kontext. |
| **Level 1 (Platform & Sandbox)** | Bubblewrap, `wlr-virtual-keyboard` | **Isolierte Ausführung:** Externe MCP-Server laufen in unprivilegierten `bwrap`-Sandboxes ohne Root- oder unberechtigte Dateisystem-Rechte. |
| **Level 2 (System Capabilities)** | `balo_engine` Core, Niri IPC, `llama-server` | **Deterministische Vermittlung:** Kommunikation mit den lokalen Modellen erfolgt ausschließlich über lokale Ports (`127.0.0.1:8089` Chat, `127.0.0.1:8090` Embeddings) unter `ProtectHome=tmpfs`. |
| **Level 3 (Experience & Input)** | **AGS4 / Astal Overlays**, Niri Keybinds | **Terminal-Schutzschild:** In aktiven Terminal-Emulatoren (`ghostty`, `foot`) ist die automatische Textinjektion gesperrt, um unbeabsichtigte Shell-Befehle auszuschließen. |

---

## 3. Modulare Modul-Architektur von `balo-engine`

Die Engine ist als sauberes, modulares Python-Paket unter `system/llm-agent/balo_engine/` strukturiert:

```
system/llm-agent/balo_engine/
├── __init__.py           # Paket-Metadaten und Versionskennung
├── config.py             # Pfade, Whitelists, SecretShield- und Terminal-Listen
├── context.py            # ContextEngine: Niri IPC, opt-in Selection/Clipboard, SecretShield
├── actions.py            # ActionEngine: Wayland Type-into-Focus, TerminalShield, Notifications
├── intent.py             # Intent-Normalisierung & geschlossene Klassen (ADR-0015)
├── embed.py & match.py   # Semantischer Vektor-Abgleich via embeddinggemma-2 (:8090)
├── web.py (+ sites.json) # Lokale Web-Suche
├── mcp_hub.py            # MCP-Gateway: JSON-RPC 2.0 Host für standardisierte MCP-Tools
├── domains/              # Domänen-Logik (apps, audio, display, files, niri, settings, system, theme, voice)
├── connectors/
│   ├── blender.py        # Blender IPC & bpy Scripting Connector
│   └── system.py         # Balonix OS System- & Diagnose-Tools
├── router.py             # LLM-Transport: Anbindung an llama-server (:8089)
└── cli.py                # Einheitlicher CLI-Einstiegspunkt (`balo-engine`)
```

---

## 4. Workflows

### Workflow 1: Der Quick-Reply („Chat lesen & antworten“)
1. Der Nutzer drückt das Niri-Kürzel `Mod+Ctrl+Return`.
2. `ContextEngine` ermittelt in < 5 ms (explizit mit `include_selection=True` beim Hotkey, Standard bleibt `False`):
   * Fokussierte App: `vesktop` (Discord) oder `zen` (Browser)
   * Selektierter / markierter Text: Die Frage des Chatpartners.
3. `SecretShield` prüft, ob die App freigegeben ist.
4. Der **LLM-Transport (`router.py`)** sendet den Kontext an den lokalen `llama-server` (`gemma-4-e2b` auf Port `8089`).
5. `ActionEngine` prüft das `TerminalShield` und injiziert den fertigen Text über Wayland (`wtype` / Paste) direkt ins Eingabefeld.

### Workflow 2: Blender Steuerung via MCP
1. Der Nutzer öffnet Blender und sagt im Omni-Bar/Agent: *„Erstelle ein 3-Punkt-Studio-Licht mit Key-, Fill- und Rim-Light.“*
2. Der Router erkennt die Absicht und ruft das MCP-Tool `blender_exec_python` auf.
3. Der `BlenderConnector` sendet den Python-Befehl via Socket direkt an Blenders `bpy`-Laufzeitumgebung.
4. Die Lichter werden in der 3D-Szene exakt positioniert – ohne Mausklicks, ohne Fehltreffer.

---

## 5. CLI-Schnittstelle (`balo-engine`)

* `balo-engine context` — Gibt den aktuellen Desktop- und Fensterkontext als JSON aus.
* `balo-engine quick-reply` — Liest die aktive Markierung, fragt das lokale LLM und tippt die Antwort ein.
* `balo-engine type-focus "<text>"` — Schreibt Text sicher ins aktive Wayland-Fenster.
* `balo-engine mcp list` — Listet alle registrierten MCP-Server und deren Tools auf.
* `balo-engine mcp call <server> <tool> '<json-args>'` — Führt ein MCP-Tool aus.
