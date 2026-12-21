# 🖥️ `hosts/` — Machine Target Configurations (Level 2)

> **Zweck:** Enthält die **Rechner-spezifischen Zielkonfigurationen**, die Hardware-Erkennung, Disko-Partitionierung und Profile zu einer lauffähigen Maschine verbinden.
> **Level:** Level 2 (System Core).

---

> **Zwei-Repo-Split:** Im öffentlichen OS-Repo (`~/balonixOS`) liegt hier ausschließlich der generische CI-/Beispiel-Host [`hosts/example/`](example/). Echte, maschinenspezifische Workstations (wie `hosts/desktop/`) leben im privaten Host-Repo `~/balonix-personal/hosts/`.

## 🎯 Aufbau eines Hosts

Ein Host (z. B. `hosts/example/` als Vorlage oder `~/balonix-personal/hosts/desktop/`) bindet über `inputs.balonix.lib.mkBalonixSystem` folgende Schichten zusammen:
1. `hardware.nix` — Kernel-Module, CPU-Microcode, Sensor-Treiber (`nixos-generate-config`).
2. `platform/disko/` & `platform/` — Btrfs-Subvolumes, LUKS2/TPM2, Lanzaboote UKI, ZRAM-first Hibernation.
3. `profiles/` — Gewünschte Systemrollen (`desktop.nix`, `creator.nix`, etc.).
4. `~/balonix-personal/settings/` — Persönliche Benutzeranpassungen (`personal.nix`, `modules/**/*.nix`).

---

## 🧭 Leitfaden für AI-Agenten
* `hosts/example/` dient `nix flake check ~/balonixOS` als universelles, geheimnisfreies CI-Ziel — hier niemals persönliche Hardware-UUIDs eintragen!
* Maschinenspezifische Hardware-Anpassungen gehören ausschließlich ins private Host-Repo (`~/balonix-personal/hosts/`).
