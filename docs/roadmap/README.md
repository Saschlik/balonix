# BalonixOS Roadmap

> *„Erschaffe dein Lebenswerk auf einer Maschine, die dir zu 100 % gehört, die niemals deine Daten verrät und deren Schutzwall so lautlos und perfekt funktioniert, dass du nur reine Kreativität spürst.“*  
> — **Das BalonixOS-Leitmotiv für souveräne Produktion**

> **Aktueller Kompass:** Die ursprünglichen OS-Fundament-Phasen 1–9 sind vollständig abgeschlossen. Die Weiterentwicklung folgt ab Dezember 2026 dem **[Zero-Text-Tax & Vektor-First Masterplan](architecture/ZERO_TEXT_TAX_ARCHITECTURE.md)**: Vektorraum für Bedeutung, diskrete Rust/Nix-Mathematik für Exaktheit & komplexe Ketten, LLM-Sprache nur noch für echte Sprache.

---

## Teil 1 — BalonixOS 2026/2027: Zero-Text-Tax & Vektor-First Masterplan

| Stufe | Fokus | Ziel & Nutzen | Status |
| :--- | :--- | :--- | :--- |
| **Stufe A** | **1× Vektor & Alltags-Talente** | Single-Pass-Embedding-Garantie (bounded Cache, 1× Tokenizer/Matrix) + ADR-0020 Welle 1 & 2 (`studio`, `clock_app`, `scenes`, `connectivity`, `time_tracker`, `unit_calc`, `calendar_web` in `< 20 ms`, 0 MB VRAM) | ✅ **umgesetzt** |
| **Stufe B** | **Mathematischer Aktions-Graph (DAG)** | Typisierte Multi-Talent-Pipelines (wie ein Node-Editor in Blender/DaVinci: z. B. *Screenshots → Skalieren → EXIF-Strip → Archiv*) komplett in Rust ohne LLM-Code-Generierung | 🚀 **nächster Schritt** |
| **Stufe C** | **BalonixOS Decision-Head (~1–2 MB)** | Winzige Entscheidungsschicht direkt hinter dem *einen* 768-D-Vektor für indirekte Alltagssprache (*„Es blendet“*, *„gleich im Call“*) in `< 1 ms` ohne doppelte Matrix | 📋 **geplant** |
| **Stufe D** | **Multimodaler Raum & Closed-Loop Phase 2** | Text, Bilder (`mmproj-embeddinggemma-2`), Farbpaletten & Niri-Kontext im selben Vektorraum + selbstlernende Vektor-Anpassung aus Korrekturen/Undo (ADR-0019) | 📋 **geplant** |
| **Stufe E** | **GBNF-Fallback, LAN-Offload & Scoreboard** | Constrained Decoding (Grammatik-Zwang) für `gemma-4-e2b`, optionaler Home-Server-Offload für Stufe 3, öffentliches Latenz-/Genauigkeits-Scoreboard | 🔄 **parallel bis v1.0** |

### Bewusst entschlackt (aus älteren Entwürfen gestrichen)
- ⏸️ **`balo-immune` (`fanotify` Kernel-Enforce = true):** Bleibt dauerhaft als experimentelles Archiv pausiert. NixOS-Read-Only-Store, `ProtectHome=tmpfs`, `SafetyCage` und die deklarative Write-Fence sichern das System ohne Desktop-Bremsen ab.
- ❌ **Eigenes großes BalonixOS-LLM vortrainieren:** Unnötig. Ein 1–2 MB **Decision-Head auf dem einen Embedding-Vektor (Stufe C)** liefert im Alltag 10× mehr Latenzgewinn bei minimalem Aufwand, während die Stufe-3-LLM-Modelle austauschbar bleiben.
- ❌ **LLM-Text-/Code-Generierung als Standard-Weg:** Abgelöst durch Single-Pass-Vektor-Routing + diskrete Rust-Ketten (Zero-Text-Tax).

---

## Teil 2 — Abgeschlossenes Fundament (Phasen 1–9)

| Phase | Name | Goal | Status |
|-------|------|------|--------|
| 1 | Architecture | Define the four levels, write the security model and agent spec | ✅ **done** |
| 2 | Level 0 & Platform | Move secrets to agenix, harden LUKS+TPM2, sort kernel | ✅ **done** |
| 3 | Installer & ISO | Build a BalonixOS ISO + `balonix-install` script | ✅ **done** |
| 4 | System layer | Split `system/modules/` into `system/{niri,audio,network,...}/` | ✅ **done** |
| 5 | Agent & Experience | Build the Local Agent orchestrator (Rust) + UI integration | ✅ **done** |
| 6 | Security review | Threat model pass, Two-Repo-Split (ADR-0005), release gates | ✅ **done** |
| 7 | Closed-Loop & Decision-First | Unified Memory Stream, ADR-0019 Feedback Memory & Post-Verify, ADR-0020 Wave 1 + 2 (`decision_pipeline/`), Spatial Niri | ✅ **done** |
| 8 | Consolidation & Settings 2.0 | AGS4/Astal Migration, GTK4 Settings 2.0 (ADR-0007/0010/0012/0013), Quality Ratchet & DoD | ✅ **done** |
| 9 | Hardening & Kernel Primitives | Lanzaboote UKI + `systemd-pcrlock` + ZRAM Hibernation (ADR-0016), `ProtectHome=tmpfs`, `SafetyCage` & Write-Fence | ✅ **done** |

### Zusammenfassung der erreichten Meilensteine
- **Level 0–1 (Sovereign Platform):** `agenix` Secrets isoliert in `~/balonix-personal`, Lanzaboote Secure Boot UKI, `systemd-pcrlock`, LUKS2 + TPM2, ZRAM-first Hibernation, Disko Btrfs + reproduzierbare BalonixOS-ISO.
- **Level 2 (Rust-Orchestrator & Zwei-Repo-Architektur):** Strikte Trennung `~/balonixOS` vs. `~/balonix-personal` (ADR-0005), Write-Fence (`state/` + `settings/modules/**/*.nix`, ADR-0008/0013), Zero-Cost Btrfs/Reflink-Undo (ADR-0011), `balonix-embed-server` (`embeddinggemma-2`, 0 MB VRAM) + `gemma-4-e2b` On-Demand GPU.
- **Level 3 (Experience & Kreativ-Talente):** AGS4/Astal Shell (`Mod+Space` Omni-Bar), GTK4/Libadwaita Settings 2.0 (126 Katalog-Aktionen), Spatial Niri Raster (`G1–G12`), multimodale Medien-/PDF-/Design-/Speicher-/Uhr-/Szenen-/Brücken-Talente und ADR-0019/0020.

---

## Out of Scope & Feature Backlog

Siehe [`feature_backlog.md`](./feature_backlog.md) für detaillierte Hardware-Ideen (z. B. ICC-Farbprofile in Niri) und bewusst ausgeklammerte Bereiche:

- Multi-User Desktop-Sessions (BalonixOS ist konsequent Single-Primary-User).
- Austauschbare Desktop-Environments (fester kuratierter Stack: Niri + AGS4/Astal).
- Cloud-Sync / kommerzielles Kernel-Anti-Cheat / Biometrie.
