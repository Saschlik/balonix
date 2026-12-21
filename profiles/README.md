# 📦 `profiles/` — System-Ebenen (Level 2)

> **Zweck:** Definiert die **System-Schichten** von BalonixOS (`base.nix` als Fundament und `desktop.nix` für die komplette Arbeitsumgebung).
> **Hinweis:** Vorgefertigte App-Bündel (`creator`, `developer`, `gaming`) wurden entfernt. Nutzer wählen ihren Browser und ihre Programme direkt im **Erststart-Onboarding (`balonix-onboarding`)**, in **Settings 2.0 → Apps** oder deklarativ über `balonix.personal.packages`.

---

## 🧱 Verfügbare System-Ebenen

| Ebene | Datei | Was ist enthalten? |
|---|---|---|
| **Base** | [`base.nix`](base.nix) | Minimales Headless-Fundament (CLI, Sicherheit, Grundschriftarten, Optionen). |
| **Desktop** | [`desktop.nix`](desktop.nix) | Grafische Desktop-Umgebung (Niri, Wayland, PipeWire Audio, Theming, Greetd, Onboarding). |

*(Die Dateien `creator.nix`, `developer.nix` und `gaming.nix` bleiben lediglich als leere Kompatibilitäts-Stubs erhalten, damit ältere Host-Imports nicht brechen.)*

---

## 🧭 Leitfaden für AI-Agenten
* Maschinen-Targets (`hosts/example/` bzw. `~/balonix-personal/hosts/<target>/default.nix`) importieren `desktop.nix` (oder `base.nix`).
* Persönliche Programme gehören ausschließlich in `~/balonix-personal/settings/modules/06-apps/02-packages.nix` (`balonix.personal.packages`) bzw. `settings/personal.nix` (ADR-0013).
