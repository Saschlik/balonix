# 📋 `config-templates/` — Installation Boilerplates (Level 3)

> **Zweck:** Dieser Ordner enthält ausschließlich **unpersonalisierte Vorlagen (`.example`)** für frische Neuinstallationen von BalonixOS.
> **Level:** Level 3 (User Space).

---

## ⚠️ WICHTIGER HINWEIS FÜR AI-AGENTEN

> [!WARNING]
> **BEARBEITE DIESEN ORDNER NICHT FÜR LAUFENDE SYSTEMÄNDERUNGEN!**
> Dateien in diesem Ordner werden vom laufenden System **nicht geladen**. Sie dienen dem Installer (`platform/installer/scripts/balonix-install`) sowie `scripts/install_balonix.sh` als generische Ausgangsvorlage beim Einrichten einer privaten Host-Instanz (`~/balonix-personal/settings/` bzw. `settings/modules/`).

---

## 📂 Inhalt & Zweck der Vorlagen

| Vorlage | Ziel bei Neuinstallation (`~/balonix-personal/settings/`) | Zweck |
|---|---|---|
| [`personal.nix.example`](personal.nix.example) | `settings/personal.nix` / `settings/modules/` | Grundgerüst für Benutzername, Profile, Zeitzone, Shell. |
| [`keybinds.kdl.example`](keybinds.kdl.example) | `settings/keybinds.kdl` | Standard-Tastaturkürzel für Niri. |
| [`monitors.kdl.example`](monitors.kdl.example) | `settings/monitors.kdl` | Beispiel-Monitor-Layout (HDMI, eDP-1, DP). |
| [`input.kdl.example`](input.kdl.example) | `settings/input.kdl` | Standard-Eingabegeräte-Konfiguration. |
| [`ai_persona.json.example`](ai_persona.json.example) | `settings/ai_persona.json` | Standard-Konfiguration für die KI-Persona Balo. |

**Wann fasst ein Agent diesen Ordner an?**
Nur dann, wenn neue System-Features oder Optionen in BalonixOS eingeführt werden, die auch künftig in der Installations-Vorlage für *andere* neue Benutzer dokumentiert sein sollen.
