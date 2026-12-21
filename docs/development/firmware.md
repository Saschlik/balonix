# Firmware-Updates (fwupd & GNOME Firmware)

> *Wie BalonixOS Hardware-Firmware aktualisiert — und warum UEFI-/BIOS-Updates
> bewusst getrennt behandelt werden.*

---

## Was ist die „Firmware"-App?

**GNOME Firmware** ist nur die grafische Oberfläche. Die eigentliche Arbeit macht
der Dienst **`fwupd`**: Er erkennt Firmware-fähige Geräte, lädt signierte
Hersteller-Firmware über **LVFS** herunter und flasht sie nach Bestätigung.

In BalonixOS liefert das Modul [`system/services/firmware.nix`](../../system/services/firmware.nix)
beides gemeinsam: `fwupd` als Dienst und GNOME Firmware als GUI.

## Was kann aktualisiert werden?

| Geräteklasse | über fwupd | Standard in BalonixOS |
|---|---|---|
| NVMe-/SATA-SSDs, USB-Hubs, Dockingstations, Thunderbolt, Fingerprint-Reader, Webcams, Tastaturen/Mäuse | ✅ | **an** |
| UEFI-/BIOS (Mainboard-Firmware) | ⚠️ nur via Capsule | **aus** (Opt-in, siehe unten) |

Hersteller-Firmware ist signiert; `fwupd` prüft die Signatur gegen eingebaute
Trusted Keys, bevor geflasht wird. Nichtsdestotrotz gilt: **Ein Firmware-Flash
kann fehlschlagen** (Stromausfall, fehlerhafte Hersteller-Version). Vor Updates:
Daten-Backup und Hersteller-Hinweise lesen.

## Warum sind UEFI-/BIOS-Updates standardmäßig aus?

Ein `uefi_capsule`-Update schreibt die neue Firmware auf die EFI-Partition und das
UEFI verarbeitet sie beim nächsten Neustart. Auf BalonixOS kollidiert das mit drei
Sicherheitseigenschaften:

1. **TPM2 + LUKS-Auto-Unlock bröselt:** Ein BIOS-Update ändert TPM2 PCR 0/1/2/3.
   `systemd-pcrlock` (bzw. die statische PCR-Policy) erkennt das als
   Manipulationsversuch und gibt den Datenträger nicht mehr frei
   (Passphrase-Fallback). Danach muss die Policy neu erzeugt und der TPM2-Slot
   neu gebunden werden.
2. **Secure Boot (Lanzaboote):** Mit eigenen sbctl-Schlüsseln muss auch der
   UEFI-Capsule-Updater (`fwupdx64.efi`) signiert sein, sonst kann das UEFI ihn
   nicht ausführen. Dieses EFI-Binary ist kein UKI und wird von Lanzaboote nicht
   automatisch signiert.
3. **Brick-Risiko:** Ein abgebrochenes/fehlerhaftes Mainboard-Update kann das
   Gerät unbrauchbar machen.

Für Geräte-Firmware (SSD, Dock, USB …) gelten diese Risiken **nicht** — deshalb
sind sie standardmäßig erlaubt.

## UEFI-Capsule-Updates bewusst aktivieren (Opt-in)

In der Host- oder Profil-Konfiguration:

```nix
balonix.firmware.uefiCapsule.enable = true;
```

Danach `sudo nixos-rebuild switch` und neu starten.

### Checkliste vor dem ersten UEFI-Update

1. **LUKS-Wiederherstellungs-Passphrase** (oder `systemd-cryptenroll --recovery-key`)
   sicher außerhalb des Rechners verfügbar haben.
2. **Netzteil angeschlossen**, Akku > 50 %.
3. Aktuelle BIOS-Version und Hersteller-Checksummen prüfen; kein Update auf
   Versionen ohne Changelog-Hinweis „critical".
4. **Secure Boot:** `fwupdx64.efi` mit den eigenen Schlüsseln signieren
   (`sudo sbctl sign -s /run/current-system/sw/libexec/fwupd/efi/fwupdx64.efi`
   nach dem ersten Boot mit aktiviertem Plugin; Pfad via `whereis fwupdx64.efi`).
5. **pcrlock entschärfen** (falls `systemd-pcrlock` aktiv ist):
   ```bash
   sudo systemd-pcrlock unlock-firmware-code   # Policy temporär für das Update öffnen
   ```
6. Update in **GNOME Firmware** ausführen und Neustart bestätigen.

### Nach dem Update: TPM2 neu binden

Falls der Boot die LUKS-Passphrase verlangt (normal!):

```bash
# 1. Neue pcrlock-Policy aus dem aktuellen Boot-Zustand erzeugen
sudo systemd-pcrlock make-policy

# 2. TPM2-Slot mit der neuen Policy neu binden (Passphrase bleibt erhalten)
sudo balonix-enroll-tpm2 /dev/nvme0n1p2 --pcrlock --wipe-tpm2
#    bitte den tatsächlichen LUKS-Datenträger einsetzen (lsblk)

# 3. Prüfen, ob der neue Slot beim nächsten Boot öffnet
systemd-cryptenroll --list /dev/nvme0n1p2 2>/dev/null || sudo cryptsetup luksDump /dev/nvme0n1p2
```

Wer das automatisch möchte: `balonix.platform.secureBoot.measuredBoot.autoCryptenroll.enable = true`
mit gesetztem `device` aktualisiert das TPM2-Binding beim Booten mit der neuen
pcrlock-Policy (Details: ADR-0016, `platform/storage/luks-tpm2.md`).

## Optionen auf einen Blick

| Option | Default | Bedeutung |
|---|---|---|
| `balonix.firmware.enable` | `false` (Desktop-Profil: `true`) | fwupd + GNOME Firmware aktiv |
| `balonix.firmware.uefiCapsule.enable` | `false` | UEFI-/BIOS-Capsule-Updates erlaubt |
| `services.fwupd.extraRemotes` | `[]` | LVFS ist bereits standardmäßig aktiv; z. B. `[ "lvfs-testing" ]` für Vorabversionen |

## CLI-Alternative zur GUI

```bash
fwupdmgr get-devices          # erkannte Geräte
fwupdmgr get-updates          # verfügbare Updates (von LVFS)
fwupdmgr refresh             # Metadaten aktualisieren
fwupdmgr update              # Updates installieren (mit Bestätigung)
```

## Referenzen

- `system/services/firmware.nix` — NixOS-Modul (Optionen & Sicherheitsprofil)
- `docs/adr/0016-secure-boot-uki-hibernation.md` — Secure Boot, UKI & Measured Boot
- `platform/storage/luks-tpm2.md` — LUKS2 + TPM2 + `balonix-enroll-tpm2`
- `man fwupd.conf`, `man systemd-pcrlock`, `man fwupdmgr`
