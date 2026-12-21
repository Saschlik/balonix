# 🛡️ BalonixOS — Richtlinie 02: 4-Level-Architektur & NixOS-Standards

> **Status:** Verbindlich für alle Entwickler und AI-Agenten (Antigravity, Claude, Balo)  
> **Gültigkeitsbereich:** Gesamte Zwei-Repo-Architektur (`~/balonixOS` Basis-OS + `~/balonix-personal` Host/Secrets)  
> **Zielgruppe:** Plattform-Ingenieure, System-Entwickler, KI-Subagenten (`balonix_system_agent`, `balonix_rust_agent`, `balonix_qa_agent`, `balonix_architect`)

---

## 1. Das 4-Level-Architekturmodell

BalonixOS ist ein ganzheitliches Betriebssystem, das in **vier strikt voneinander isolierte Ebenen** unterteilt ist. Jede Ebene besitzt klar definierte Rechte, Verantwortlichkeiten und Schutzmechanismen.

### Das eiserne Gesetz der Schichtenarchitektur
> Eine Ebene darf **nur mit der direkt darunterliegenden Ebene** kommunizieren. Eine Ebene darf niemals eine Schicht überspringen.

```mermaid
graph TD
    L3["🎨 Level 3: Experience & User Space<br>(AGS4/Astal GTK4, Settings 2.0, Niri KDL, Matugen)<br><i>Kein sudo · Schnelle UI-Iterationen</i>"]
    L2["⚙️ Level 2: System & Immune Core<br>(NixOS Module, PipeWire, Balo-Orchestrator, balo-immune v0 (experimental))<br><i>Deklarative System-Konfiguration</i>"]
    L1["🛡️ Level 1: Platform & Foundation<br>(Lanzaboote UKI, Disko Btrfs, ZRAM Hibernation, LUKS2, TPM2, Kernel)<br><i>Gesperrt für autonome Agenten</i>"]
    L0["🔒 Level 0: Secrets & Identity<br>(~/balonix-personal/level0-secrets/agenix/*.age, RAM Mounts)<br><i>Niemals Klartext im Repo</i>"]

    L3 -->|Intent an| L2
    L2 -->|Baut auf| L1
    L1 -->|Entschlüsselt| L0
```

---

## 2. Die vier Ebenen im Detail & Zwei-Repo-Split

### 🔒 Level 0 — Secrets & Identity (`~/balonix-personal/level0-secrets/`)
- **Was hier lebt:** Verschlüsselte Passwörter, SSH-Private-Keys, VPN-Anmeldedaten, API-Tokens.
- **Speicherort:** Ausschließlich als verschlüsselte `.age`-Dateien via `agenix` in `~/balonix-personal/level0-secrets/agenix/` (`~/balonixOS/level0-secrets/` ist ein leerer Platzhalter).
- **Laufzeit-Entschlüsselung:** Werden beim Booten flüchtig im RAM unter `/run/agenix/` bereitgestellt.
- **🚫 Verboten:**
  - Niemals Klartext-Secrets in Git oder in `.nix`-Dateien schreiben.
  - Level-3-Apps oder UIs dürfen niemals Geheimnisse direkt auslesen – sie erhalten ausschließlich Dateipfade (z. B. `/run/agenix/nordvpn-creds`).

### 🛡️ Level 1 — Immutable Platform Foundation (`platform/`)
- **Was hier lebt:** Signierte Unified Kernel Images (**Lanzaboote Secure Boot UKI**), `systemd-boot`, Festplattenpartitionierung (`disko`), Btrfs-Subvolumes, **ZRAM-first Hibernation**, LUKS2-Verschlüsselung, `systemd-pcrlock` dynamische TPM2-Policy, `balonix-lock-listener` (ADR-0016), Kernel-Parameter (`linux-zen`).
- **Bedeutung:** Das Fundament des Rechners. Ein Fehler hier verhindert den Bootvorgang.
- **🚫 Verboten:**
  - **Absolute Sperrzone für autonome Agenten!** Kein Agent darf Dateien in `platform/` modifizieren, es sei denn, Balo erteilt dazu eine ausdrückliche Anweisung.

### ⚙️ Level 2 — System & Immune Core (`system/`, `profiles/`, `hosts/example/` bzw. `~/balonix-personal/hosts/`)
- **Was hier lebt:** Deklarative NixOS-Module, PipeWire Spatial Audio, Systemd-Dienste, Netzwerk/Firewall, `balo-immune v0 (experimental)` (`fanotify` + Landlock LSM), Polkit `balonix-rebuild`/`balonix-rollback`, der Balo Rust-Orchestrator (`balonixos-orchestrator`) und `llama-server` Runtime.
- **Regeln:**
  - Alle Systemfähigkeiten müssen als saubere NixOS-Module deklariert sein.
  - Keine „fliegenden“ Imperativ-Skripte oder undokumentierte Cronjobs.
  - Vor jedem Commit ist eine strikte Validierung Pflicht (`nix flake check`).

### 🎨 Level 3 — Experience & User Space (`experience/`, `configs/`, `state/` & `~/balonix-personal/settings/`)
- **Was hier lebt:** AGS4/Astal GTK4 (`configs/astal/`), Settings 2.0 Libadwaita (`experience/settings/`), Niri KDL-Dateien (`configs/niri/`), Matugen Theming, Anwender-Skripte (`scripts/`), Laufzeit- & KDL-Schreibzone `state/` (ADR-0008) sowie persönliche Overrides in `~/balonix-personal/settings/` (inkl. Takt-3-Fragmente `settings/modules/**/*.nix` gemäß ADR-0013).
- **Besonderheit:** **Kein `sudo` erforderlich!** 
- **Regeln:**
  - Strikte Einhaltung von [Richtlinie 01: UI/UX & Design-Standards](01-ui-ux-design.md) (No-Border-Dogma, Matugen-Tokens).
  - Niemals `configs/niri/source/{keybinds,monitors,input}.kdl` (Symlinks) direkt im OS-Repo bearbeiten!

---

## 3. Flake-Disziplin & Reine Evaluation (Pure Flakes)

BalonixOS nutzt die moderne Flake-Architektur von Nix. Für KI-Agenten gelten dabei fundamentale Prinzipien:

### ⚠️ Die Git-Staging-Pflicht (Lektion aus der Praxis)
Nix Flakes evaluieren im hermetischen Modus ("Pure Mode"). Das bedeutet:
> **Neu angelegte `.nix`-Dateien existieren für Nix nicht, solange sie nicht von Git getrackt werden!**

Wird eine neue Datei (z. B. ein neues Recipe oder Modul) erstellt, bricht `nix flake check` sofort mit `Path '...' is not tracked by Git` ab.
- **Handlungspflicht für Agenten:** Jede neu erstellte `.nix`-Datei muss **sofort** mit `git add <pfad>` bereitgestellt werden, bevor irgendein Test- oder Build-Befehl ausgeführt wird.

### Keine unsauberen Pfade (No Impure Paths)
In NixOS-Modulen dürfen keine absoluten Benutzerpfade wie `/home/<user>/...` hardcodiert werden. Nutze stattdessen relative Bezüge oder übergebe sie dynamisch über `config.users.users.${targetUser}.home`.

---

## 4. Der 3-Stufen-Rebuild-Lebenszyklus

Um maximale Stabilität zu garantieren und das System vor Fehlkonfigurationen zu schützen, gilt für alle System-Updates die **3-Stufen-Leiter**:

```mermaid
graph LR
    Step1["1. Syntax- & Typprüfung<br><code>nix flake check</code>"] --> Step2["2. RAM-Testaktivierung<br><code>sudo nixos-rebuild test</code>"]
    Step2 --> Step3["3. Bootloader-Aktivierung<br><code>sudo nixos-rebuild switch</code><br><b>⚠️ Nur mit Erlaubnis!</b>"]
```

### Stufe 1: Trockenlauf & Flake Check
```bash
nix flake check ~/balonixOS
```
Prüft alle Modul-Deklarationen, Typen und Abhängigkeiten der generischen OS-Basis (`example`). Bricht bei Syntaxfehlern sofort ab, ohne das laufende System zu berühren.

### Stufe 2: Sichere RAM-Test-Aktivierung (`test`)
```bash
nix flake update balonix --flake ~/balonix-personal   # nach Commits in ~/balonixOS
sudo nixos-rebuild test --flake ~/balonix-personal#desktop
```
Aktiviert die neue Systemkonfiguration temporär im laufenden Betrieb:
- **Der Bootloader wird NICHT angetastet.**
- Bei einem System-Neustart bootet der Rechner automatisch wieder in die bewährte, funktionierende Vorversion.
- Ideal, um neue Daemons, PipeWire-Filter oder Pakete risikofrei im Live-System zu erproben.

### Stufe 3: Permanente Übernahme (`switch`)
```bash
sudo nixos-rebuild switch --flake ~/balonix-personal#desktop
```
> [!CAUTION]
> **Autonome `switch`-Sperre:** Kein AI-Agent darf selbstständig `nixos-rebuild switch` ausführen. Ein Agent darf lediglich Stufe 1 und 2 testen und Balo das Ergebnis vorlegen. Der finale `switch` erfordert immer das explizite "Go" von Balo.

---

## 5. Rollback-Garantie & Immunsystem

Dank der atomaren Natur von NixOS ist BalonixOS gegen Systemschäden immun:

1. **Sofortiger Rollback im laufenden Betrieb:**  
   Sollte nach einer Test-Aktivierung ein Problem auftreten, stellt folgender Befehl in Sekundenschnelle den vorherigen Zustand wieder her:
   ```bash
   sudo nixos-rebuild --rollback
   ```
2. **Bootloader-Auswahl:**  
   Jeder `nixos-rebuild switch` erzeugt eine neue Generation. Sollte das System jemals nicht hochfahren, kann im Bootloader-Menü (`systemd-boot`) mit den Pfeiltasten einfach Generation $N-1$ ausgewählt werden.

---

## 6. Systemd & Agenix Best Practices

Beim Erstellen neuer Hintergrunddienste (Systemd Units) in Level 2 muss eine häufige Fehlerquelle vermieden werden:

### ⏱️ Vermeidung von Boot-Mount Race Conditions
Wenn ein Dienst auf ein Geheimnis unter `/run/agenix/` zugreift, muss sichergestellt sein, dass die Agenix-RAM-Disk beim Systemstart bereits eingehängt ist:

```nix
# ✅ KORREKT: Saubere Abhängigkeit auf Agenix-Mount
systemd.services.mein-dienst = {
  description = "Balonix Hintergrund-Dienst";
  after = [ "network.target" "run-agenix.d.mount" ];
  wants = [ "run-agenix.d.mount" ];
  serviceConfig = {
    ExecStart = "${pkgs.mein-dienst}/bin/start --secret /run/agenix/token";
  };
};
```

---

## 7. Checkliste für KI-Agenten vor jedem System- & Nix-Commit

- [ ] **1. Level-Boundary Check:** Liegt jede modifizierte Datei in der erlaubten Ebene? (Keine unerlaubten Änderungen an `platform/` oder `level0-secrets/`?)
- [ ] **2. Secret-Scan:** Wurde `bash scripts/gate-check.sh` ausgeführt und bestätigt, dass 0 Klartext-Schlüssel im Repo liegen?
- [ ] **3. Git-Tracking:** Wurden alle neu angelegten `.nix`-Dateien via `git add` gestuft?
- [ ] **4. Flake-Evaluation:** Wurde `nix flake check` fehlerfrei durchlaufen?
- [ ] **5. Test-Aktivierung:** Wurde `sudo nixos-rebuild test` erfolgreich ausgeführt (oder als sauber simuliert protokolliert)?
- [ ] **6. Autonomie-Grenze:** Wurde `nixos-rebuild switch` **nicht** eigenmächtig ausgeführt, sondern Balo zur Bestätigung vorgelegt?
