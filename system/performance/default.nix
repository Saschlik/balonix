{ config, pkgs, lib, ... }:

{
  # Zram: Komprimierter Swap im RAM
  # Wird mit höherer Priorität als SSD-Swap genutzt.
  # Daten werden mit zstd komprimiert im RAM gehalten – ~200x schneller als NVMe.
  # Die bestehende LUKS-Swap-Partition bleibt als Backup erhalten.
  zramSwap = {
    enable = true;
    algorithm = "zstd";
    memoryPercent = config.balonix.hardware.zram.memoryPercent;
  };

  # ── Kein Disk-Swap (Entscheidung 2026-11-13) ──────────────────────────────
  # Die LUKS-Swap-Partition (nvme0n1p1) war die Ursache der Ruckler:
  # zram lief voll (7,3 G von 7,8 G) -> der Kernel wich auf die NVMe aus und
  # schrieb dort bei vm.swappiness = 100 weiter, obwohl noch ~3 G RAM frei waren.
  # Mit vm.page-cluster = 0 kostet dort jeder Pagefault eine EINZELNE
  # 4K-Random-Read durch dm-crypt (~80 us) statt ~2 us aus zram.
  #
  # Konsequenz: Die Kaskade ist jetzt die von macOS/XNU — komprimieren -> killen.
  # Die Stufe "auf Platte schreiben" existiert nicht mehr und kann deshalb auch
  # nicht versehentlich erreicht werden. Ein zu kleiner zram-Deckel führt damit
  # nicht mehr zu IO-Last, sondern schlimmstenfalls zu einem beendeten Prozess.
  #
  # Die Partition selbst bleibt unangetastet (platform/ = Level 1, unverändert).
  # Sie wird weiterhin per TPM entsperrt, aber nie als Swap benutzt.
  #
  # Zum Zurücknehmen: diese Zeile entfernen und den swapDevices-Eintrag in
  # hosts/desktop/hardware-configuration.nix wieder wirksam lassen.
  # Use 100% compressed ZRAM at runtime unless persistent hibernation is enabled
  # (eliminates slow 4K dm-crypt random-read/write latency spikes on normal NVMe swap).
  swapDevices = lib.mkIf (!(config.balonix.platform.hibernation.enable or false)) (lib.mkForce [ ]);

  # Sicherheitsnetz, das ohne Disk-Swap tatsächlich greift: Ist zram voll und
  # kann nichts mehr komprimiert werden, beendet systemd-oomd die größte
  # cgroup der User-Session — hier die eigene Chrome-Scope
  # (app-niri-google-chrome-*.scope), NICHT niri.service. Das System bleibt
  # bedienbar, ein Tab stirbt. NixOS aktiviert oomd per Default; hier explizit
  # gesetzt, damit die Absicherung nicht unbemerkt verschwinden kann.
  systemd.oomd = {
    enable = lib.mkDefault true;
    enableSystemSlice = lib.mkDefault true;
    enableUserSlices = lib.mkDefault true;
  };

  # Balo Unified Compressed Memory (macOS-Style In-RAM Compression + MGLRU):
  # - vm.swappiness = 100: Da ZRAM (zstd im RAM, ~0.005 ms) ~200x schneller als NVMe ist,
  #   soll der Kernel kalte App-Speicherseiten (z. B. Hintergrund-Tabs in Browser/Chromium)
  #   bevorzugt im RAM komprimieren (Faktor ~3.5:1), anstatt wertvollen Datei-/Shader-/Modell-Cache
  #   (Page Cache) zu verwerfen.
  #
  #   ACHTUNG — Kopplung an zramSwap.memoryPercent:
  #   swappiness = 100 gilt nur, solange zram freie Slots hat. Ist zram voll, bedeutet
  #   "Swap" plötzlich die LUKS-Partition auf der NVMe und dieselbe Einstellung wird
  #   zum Bremsklotz (ausgelagert wird dann trotz freiem RAM). Deshalb muss der zram-Deckel
  #   (balonix.hardware.zram.memoryPercent) deutlich über dem realen Überhang liegen.
  #   Wer memoryPercent senkt, muss swappiness mit senken (~60) — sonst kehrt die NVMe-Last zurück.
  # - vm.page-cluster = 0: Deaktiviert Swap-Readahead (entpackt exakt einzelne 4K-Seiten ohne CPU-Ballast).
  #   Ebenfalls zram-optimiert: bei NVMe-Fallback kostet jeder Pagefault eine einzelne
  #   4K-Random-Read durch dm-crypt (~80 us) statt amortisierter 32K. Ein weiterer Grund,
  #   die NVMe-Swap-Partition gar nicht erst zu erreichen.
  # - vm.watermark_boost_factor = 0 & watermark_scale_factor = 125: Verhindert ruckartige kswapd-Spikes
  #   (Mikroruckler in Spielen wie Cyberpunk) durch sanfte, kontinuierliche Hintergrund-Kompaktierung.
  # - vm.vfs_cache_pressure = 50: Hält Verzeichnis- und Datei-Indizes länger im RAM.
  boot.kernel.sysctl = {
    "vm.swappiness" = lib.mkDefault (if (config.balonix.platform.hibernation.enable or false) then 60 else 100);
    "vm.page-cluster" = lib.mkDefault 0;
    "vm.watermark_boost_factor" = lib.mkDefault 0;
    "vm.watermark_scale_factor" = lib.mkDefault 125;
    "vm.vfs_cache_pressure" = lib.mkDefault 50;
  };

  # CPU-Governor: Dynamisches Frequenz-Scaling
  # Der neue amd-pstate-epp Treiber unterstützt nur 'powersave' (Balanced) und 'performance'.
  # Wir belassen es auf powersave für den Desktop. GameMode schaltet beim Spielen automatisch auf performance.
  powerManagement.cpuFreqGovernor = lib.mkDefault "powersave";

  # Ananicy-cpp: Prozess-Scheduler Optimierung (CachyOS-Style)
  # Priorisiert aktive GUI-Anwendungen dynamisch im RAM und CPU
  services.ananicy = {
    enable = true;
    package = pkgs.ananicy-cpp;
    rulesProvider = pkgs.ananicy-rules-cachyos;
  };
}
