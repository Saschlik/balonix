# BalonixOS — Platform (Level 1)

> *Das unveränderliche Fundament: Bootloader, Kernel, Festplattenverschlüsselung, Secure Boot & Hibernation.*

---

## Architektur & Module

* [`boot/systemd-boot.nix`](boot/systemd-boot.nix) — Standard-UEFI-Bootloader (`systemd-boot`) inkl. NVIDIA-Early-KMS & GTX-1080-Plymouth-Schutz (`plymouth.enable = false`).
* [`boot/secure-boot.nix`](boot/secure-boot.nix) — Option-gesteuertes Secure Boot via **Lanzaboote** (`balonix.platform.secureBoot.enable`) mit signierten Unified Kernel Images (UKI), `systemd-pcrlock` Measured Boot und Einrichtungsassistent `balonix-setup-secureboot`. Standardmäßig `false`, bis Schlüssel via `sbctl` erstellt und im UEFI Setup Mode (inkl. Microsoft-Schlüsseln für Dual-Boot/OptionROMs) registriert sind.
* [`kernel/zen.nix`](kernel/zen.nix) / [`kernel/cachyos.nix`](kernel/cachyos.nix) — Desktop-/Gaming-optimierte Kernel-Auswahl.
* [`storage/luks-tpm2.nix`](storage/luks-tpm2.nix) & [`storage/luks-tpm2.md`](storage/luks-tpm2.md) — TPM2-Unterstützung & automatisches LUKS2-Entsperren in der systemd-Initrd.
* [`storage/hibernation.nix`](storage/hibernation.nix) — Sichere, ZRAM-isolierte Hibernation (`balonix.platform.hibernation.enable`): ZRAM behält höchste Swap-Priorität (`100` vs. `-2`), sodass im Alltag 0 Byte auf NVMe ausgelagert werden, während beim Tiefschlaf verschlüsselt in den LUKS-Swap gesichert wird (gepaart mit `balonix-lock-listener` aus [`system/security/lockscreen.nix`](../system/security/lockscreen.nix)).
* [`contracts/pre-approved-scripts.nix`](contracts/pre-approved-scripts.nix) — Unveränderliche Whitelist vorab geprüfter System-Skripte.
* [`installer/`](installer/) — Live-ISO & Zero-Jargon-Assistent (`balonix-install`, `balonix-enroll-tpm2`).

---

## Boot-Kette mit aktivem Secure Boot & Hibernation

```text
Power On → UEFI (Secure Boot User Mode: eigene DB + Microsoft CA)
             ↓ (prüft Signatur von systemd-boot & UKI)
           Lanzaboote UKI stub (.linux + .initrd + .cmdline signiert)
             ↓ (misst in TPM2 PCR 0, 4, 7 & Phase PCR 11)
           systemd-initrd entsperrt LUKS2-Root & LUKS2-Swap per TPM2
             ↓ (beim Resume aus Tiefschlaf: systemd-hibernate-resume)
           Kernel stellt Arbeitsspeicher wieder her → Wayland erscheint GESPERRT (swaylock)
```

Weitere Details und die schrittweise Umstellung inkl. Windows-Dual-Boot stehen in [`docs/adr/0016-secure-boot-uki-hibernation.md`](../docs/adr/0016-secure-boot-uki-hibernation.md).
