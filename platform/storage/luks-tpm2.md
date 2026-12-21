# BalonixOS — LUKS2 + TPM2 & Measured Boot

> *Wie Festplattenverschlüsselung, automatisches TPM2-Entsperren, Hibernation-Swap und gehärtetes Measured Boot (`systemd-pcrlock`) in BalonixOS zusammenspielen.*

---

## Zwei Sicherheitsstufen

| Modus | Boot-Kette | TPM2-Bindung | Geeignet für |
|---|---|---|---|
| **Basis-Modus (Standard nach Erstinstallation)** | `systemd-boot` (unsigniert) | Statische PCRs (`0+4+7` bzw. `0+2+4+7`) | Schneller Einstieg vor Secure-Boot-Aktivierung |
| **Gehärteter Distro-Standard (Lanzaboote UKI)** | Signiertes Unified Kernel Image (`boot.lanzaboote`) | Dynamische Policy via `systemd-pcrlock` (PCR `0+4+7+11`) + optional `--pin` | Dual-Boot, Laptops & **sichere Hibernation** |

### Warum `0+4+7` + `systemd-pcrlock`?

* **PCR 0:** UEFI-Firmware-Code (erkennt manipulierte Firmware / BIOS-Updates).
* **PCR 4:** Bootloader + signiertes Unified Kernel Image (**UKI**). Da das UKI Kernel, Initrd (`cryptsetup`/LVM/Btrfs) und Kernel-Kommandozeile (`resume=`, `root=`) in einer signierten Datei bündelt, deckt PCR 4 in Verbindung mit Secure Boot die gesamte Startkette ab — ganz ohne manuelles Neu-Enrollen bei NixOS-Generationenwechseln.
* **PCR 7:** Secure-Boot-Zertifikate & Policy-Status (verhindert Manipulationen außerhalb des signierten Vertrauenspfads).
* **PCR 11 (via `systemd-pcrlock`):** Trennt Initrd-Bootphase von späteren Betriebssystem-Phasen, sodass Schlüssel nur in genau erwarteten frühen Boot-Zuständen freigegeben werden.

---

## Wichtige Grundregel: Wiederherstellungsschlüssel zuerst!

Der TPM2-Chip ist ein **Komfort-Schloss**, niemals Ihr einziger Schlüssel. Bei Firmware-Updates, Mainboard-Tausch oder UEFI-Schlüsseländerungen verweigert TPM2 die Freigabe (genau dafür existiert es) und fällt automatisch auf die LUKS-Passphrase zurück.

Bewahren Sie Ihre starke LUKS-Passphrase (oder einen zusätzlich erzeugten `systemd-cryptenroll --recovery-key`) immer sicher außerhalb des Rechners auf.

---

## Bestehende Volumes härten oder neu binden (`balonix-enroll-tpm2`)

BalonixOS bringt das Hilfswerkzeug `balonix-enroll-tpm2` sowohl auf der Live-ISO als auch direkt im installierten System mit:

### 1. Empfohlen (sobald `balonix.platform.secureBoot.enable = true` gebootet ist)

```bash
# Prüfen, ob systemd-pcrlock Policy auf Ihrem System aktiv ist:
ls -l /var/lib/systemd/pcrlock.json

# Alte unsignierte TPM2-Slots sauber durch die gehärtete pcrlock-Policy ersetzen
# (Wiederherstellungs-Passphrase bleibt erhalten!):
sudo balonix-enroll-tpm2 /dev/nvme0n1p2 --pcrlock --wipe-tpm2
```

Wenn Sie auch eine **verschlüsselte Hibernation-Swap-Partition** verwenden, binden Sie beide LUKS-Partitionen identisch, damit beim Resume nach Tiefschlaf ebenfalls keine Abfrage oder Inkonsistenz entsteht:

```bash
sudo balonix-enroll-tpm2 /dev/nvme0n1p1 --pcrlock --wipe-tpm2
```

### 2. Laptop-Maximalschutz (TPM2 + Start-PIN)

Wie bei BitLocker „TPM + PIN“ fragt Initrd vor dem Entsperren eine kurze PIN ab — selbst bei Diebstahl im Ruhezustand oder physischem Zugriff auf TPM-Pins hat ein Angreifer keine Chance ohne die PIN:

```bash
sudo balonix-enroll-tpm2 /dev/nvme0n1p2 --pcrlock --pin --wipe-tpm2
```

### 3. Klassischer Fallback ohne UKI / Secure Boot

```bash
sudo balonix-enroll-tpm2 /dev/nvme0n1pX --pcrs=0+4+7
```

---

## Referenzen

* `platform/boot/secure-boot.nix` — Lanzaboote UKI & `balonix-setup-secureboot`
* `platform/storage/hibernation.nix` — Hibernation mit ZRAM-First-Isolation
* `docs/adr/0016-secure-boot-uki-hibernation.md` — Vollständige Sicherheitsarchitektur & Dual-Boot-Leitfaden
