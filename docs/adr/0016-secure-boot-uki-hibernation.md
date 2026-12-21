# ADR-0016: Sicheres Secure Boot (Lanzaboote UKI), Measured Boot & ZRAM-isolierte Hibernation

**Status:** Accepted (Umgesetzt in Level 1 & Level 2; produktiv aktivierbar über Opt-in) · **Datum:** 2026-11-14 · **Autor:** Cheff (mit Mediengestalter Balo)

---

## 1. Kontext & Warum reines TPM2 + Hibernation bisher unsicher war

Im bisherigen BalonixOS-Setup waren zwei Bausteine bewusst konservativ belassen:

1. **Kein Secure Boot / unsignierter Bootloader:** `systemd-boot` startete Kernel, Initrd und Kommandozeile unsigniert vom unverschlüsselten `/boot` (FAT32). TPM2 entsperrte LUKS2 statisch gegen PCR `0+2+4+7` (ohne Kernel/Initrd/Cmdline-Signaturprüfung).
2. **Hibernation deaktiviert (`swapDevices = mkForce []`):**
   - Ohne `Lock-before-Sleep` und ohne geschützte Boot-Kette erlaubt Tiefschlaf (Hibernation) physischen Angreifern zwei Dinge:
     - **Wake-without-Login:** Beim Aufwecken stünde eine ungesperrte Desktop-Sitzung sofort offen.
     - **Boot-Tampering:** Da `/boot` unverschlüsselt ist, könnte ein Angreifer im ausgeschalteten Zustand ohne Secure Boot / UKI-Verifikation ein manipuliertes Kernel-/Initrd-Image hinterlegen, um beim nächsten TPM2-Auto-Unlock Root-Shell-Zugriff zu erlangen.
   - Außerdem verursachte früher ein niedriger ZRAM-Anteil (`50 %`) zusammen mit aktivem NVMe-Swap spürbare 4K-dm-crypt-Mikroruckler im Alltag.

---

## 2. Vergleich mit Windows (BitLocker + `hiberfil.sys`)

Windows 11 schafft automatisches Entsperren **und** sichere Hibernation ohne Passwort-Prompt beim Booten durch exakt vier Bausteine, die zusammengreifen müssen:

1. **Secure Boot + signierter Bootloader:** Die UEFI-Firmware prüft kryptografisch, dass nur Microsoft-signierte `bootmgfw.efi` + `winload.efi` + Kernel starten dürfen. Ein manipulierter Bootloader bricht die Startkette ab.
2. **Measured Boot (TPM2 PCR 7 / 11 + BitLocker):** Die TPM2 gibt den Festplattenschlüssel nur frei, wenn Secure-Boot-Zustand (PCR 7) und erwartete Startmessungen unverändert sind. (Mit aktivierter Start-PIN noch stärker als reines TPM.)
3. **Verschlüsselte Auslagerung (`hiberfil.sys`):** Das Arbeitsspeicher-Abbild liegt innerhalb der BitLocker-verschlüsselten Systempartition — niemand kann den RAM-Dump offline auslesen.
4. **Sitzungssperre vor dem Einschlafen:** Beim Auslösen von Ruhezustand/Energiesparen sperrt Windows den Desktop, bevor der Kernel den RAM auf Platte schreibt. Beim Aufwecken begrüßt immer der Sperrbildschirm.

---

## 3. Entscheidung: BalonixOS 4-Stufen-Architektur (Option-Driven & Dual-Boot-Sicher)

BalonixOS überträgt exakt dieses Sicherheitsmodell nativ und deterministisch in NixOS — strikt getrennt nach Level 1 (`platform/`) und Level 2 (`system/`), ohne Hardcodings:

### Stufe 1 — Signiertes Unified Kernel Image (UKI) via Lanzaboote (`platform/boot/secure-boot.nix`)
* **`lanzaboote` v1.2.0** ergänzt `flake.nix` (`inputs.nixpkgs.follows = "nixpkgs"`).
* Kernel + Initrd + Kernel-Cmdline (`root=`, `resume=`, NVIDIA-KMS-Flags) werden zu einer signierten `.efi`-Datei gebündelt (`Unified Kernel Image`).
* **Sicherheits-Default (`balonix.platform.secureBoot.enable = false`):** Verhindert, dass ein System ohne erzeugte Schlüssel in `/var/lib/sbctl` den Rebuild abbricht oder ein Dual-Boot-UEFI aussperrt.
* Das Tool **`sudo balonix-setup-secureboot`** erzeugt Schlüssel, prüft UEFI Setup Mode vs. User Mode und registriert Schlüssel explizit mit `--microsoft` (sodass Windows Boot Manager und GPU-/NVMe-OptionROMs weiter booten).

### Stufe 2 — Gehärtetes TPM2-Enrollment (`systemd-pcrlock` + `--pin`)
* Aktiviert Lanzaboote `measuredBoot` (`pcrs = [ 0 4 7 ]` + dynamische Phase PCR 11 via `systemd-pcrlock`, automatisch begrenzt auf `configurationLimit = 4`).
* **`platform/installer/scripts/balonix-enroll-tpm2`** unterstützt jetzt `--pcrlock`, `--pin` (Two-Factor TPM+PIN) und `--wipe-tpm2`, um alte statische TPM2-Slots gefahrlos auf die gehärtete UKI-Policy umzustellen — ohne Recovery-Passphrasen zu löschen.

### Stufe 3 — ZRAM-isolierte Hibernation (`platform/storage/hibernation.nix` & `system/performance/default.nix`)
* **Warum `85 %` ZRAM in `settings/modules/09-system/01-memory-zram.nix` goldrichtig ist:**
  Bei 15,5 GiB physischem RAM entspricht `85 %` einer **logischen, unkomprimierten Obergrenze** von ~13,2 GiB. Dank `zstd`-Kompression (~3,5:1) verbrauchen selbst ~8–12,8 GiB ausgelagerte Daten real nur ~2,2–3,8 GiB RAM, sodass rund 8 GiB Page-Cache für flüssige Bedienung frei bleiben. (`swapDevices = []` allein verhinderte jedoch Hibernation, weil ZRAM beim Ausschalten verloren geht.)
* **Lösung bei `balonix.platform.hibernation.enable = true`:**
  * `system/performance/default.nix` hebt `swapDevices = mkForce []` nur dann auf, wenn Hibernation aktiv ist.
  * `platform/storage/hibernation.nix` hebt **`zramSwap.priority = 100`** deutlich über den LUKS-Disk-Swap (`null` → `-2`) und setzt `boot.resumeDevice` automatisch aus den Host-`swapDevices` (bzw. optional mit `resumeOffset` für Btrfs-Swapfiles).
  * **Ergebnis:** Im Alltag schreibt Linux zuerst bis zur vollen ZRAM-Grenze (13,2 GiB) **0 Byte** auf die NVMe (keine 4K-Mikroruckler!). Erst bei `systemctl hibernate` landet das Abbild verschlüsselt im LUKS2-Swap (`nvme0n1p1`, 16,6 GiB > 15,5 GiB RAM).

### Stufe 4 — Lock-before-Sleep (`system/security/lockscreen.nix` & `settings/modules/09-system/02-hibernation.nix`)
* Ein eigener User-Daemon (`balonix-lock-listener.service`) lauscht via `swayidle` ausschließlich auf **`lock`** (`Super+L` / `loginctl lock-session`) und **`before-sleep`** (`PrepareForSleep` vor Suspend **und** Hibernate).
* **Kein ungewolltes Idle-Auto-Lock beim Arbeiten:** Da nur explizite Sperr-Signale und Schlafübergänge abgefangen werden — unabhängig von `niri_idle.sh` / Caffeine-Modus — wird beim Arbeiten am Schreibtisch nie ungewollt gesperrt, während jeder Tiefschlaf/Standby zwingend auf einem gesperrten Bildschirm aufwacht (`swaylock` über `security.pam.services.swaylock`, gestylt nach Matugen & No-Border-Prinzip).

---

## 4. Aktivierungs-Checkliste (Dual-Boot-sicher)

1. **Windows-BitLocker-Recovery-Key sichern** (falls unter Windows BitLocker aktiv ist: Microsoft-Konto oder `manage-bde -protectors -get C:`).
2. **In BIOS/UEFI in den Setup Mode wechseln:**
   `systemctl reboot --firmware-setup` → Secure Boot:
   - Auf ASUS/Desktop-Mainboards `OS Type` auf **`Windows UEFI Mode`** setzen (nicht `Other OS`).
   - Platform Key (`PK`) löschen bzw. **`Reset to Setup Mode`** wählen (NICHT „Clear All Keys“, falls dadurch `dbx` verloren geht!).
   - Speichern (`F10`) und BalonixOS starten.
3. **Schlüssel erzeugen & mit Microsoft CA registrieren:**
   `sudo balonix-setup-secureboot`
4. **Lanzaboote & (optional) Hibernation aktivieren:**
   - In `hosts/desktop/default.nix` (oder eigenem Host-Modul): `balonix.platform.secureBoot.enable = true;`
   - In `settings/modules/09-system/02-hibernation.nix` (oder UI Settings): `balonix.platform.hibernation.enable = true;`
   - Danach `sudo nixos-rebuild switch --flake ~/balonixOS#desktop` und Signaturen mit `sudo sbctl verify` prüfen.
5. **Neustart mit aktivem Secure Boot & TPM2-Policy aktualisieren:**
   Nach erfolgreichem Secure-Boot-Start (`bootctl status` zeigt `Secure Boot: enabled (user)`):
   `sudo balonix-enroll-tpm2 /dev/nvme0n1p2 --pcrlock --wipe-tpm2`
   (und bei aktiver Hibernation ebenso für die verschlüsselte Swap-Partition `/dev/nvme0n1p1`; für Laptop-Maximalsicherheit `--pin` ergänzen).
