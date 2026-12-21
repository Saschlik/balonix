# 🖼️ `experience/` — Graphical Applications & UI Frontends (Level 3)

> **Zweck:** Enthält **grafische Desktop-Anwendungen** und GTK4/Libadwaita-Frontends von BalonixOS.
> **Level:** Level 3 (User Space / Experience — kein `sudo`).

---

## 📂 Enthaltene Anwendungen

* **[`settings/`](settings/):**  
  Die offizielle modulare Einstellungs-App von BalonixOS (Settings 2.0 nach ADR-0010 & ADR-0013, GTK4 + Libadwaita).
  * `pages/`: Modulare UI-Seiten (Display, Audio, Netzwerk, Lokale KI, Region & Sprache, System).
  * `main.py`: Anwendungs-Einstiegspunkt (`org.balonix.Settings2`).
  * `nix_sections.py`: Deklarative Nix-Schnittstelle zu `~/balonix-personal/settings/modules/` (ADR-0013).
  * **Wichtig:** Diese App kommuniziert über JSON-CLI/IPC mit dem Daemon in `scripts/desktop_apps/settings_backend.py`.

* **[`clock/`](clock/):**  
  Balonix Uhr (GTK4 + Libadwaita — Timer, Fokus-Pomodoro, Wecker, Stoppuhr, Weltuhr, `org.balonix.Clock`).

* **[`onboarding/`](onboarding/):**  
  Geführte Post-ISO Erst-Einrichtung (GTK4 + Libadwaita, `org.balonix.Onboarding`, `balonix-onboarding`): Sprache & Matugen-Atmosphäre, Desktop-Überblick, neutrale Browser-Auswahl und freie nixpkgs-App-Suche statt starrer App-Bündel.

---

## 🧭 Leitfaden für AI-Agenten
* UI-Layouts, Design und Libadwaita-Seiten gehören hierher nach `experience/settings/`.
* Die Systembefehle, DDC-Helligkeitslogik und IPC-Funktionen werden im Backend unter `scripts/desktop_apps/settings_backend.py` ausgeführt.
* **UI-Designregel:** Der Benutzer ist Mediengestalter — **niemals Umrandungen oder Borders (`border: none; outline: none;`)** verwenden!
