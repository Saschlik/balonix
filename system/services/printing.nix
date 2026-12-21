# ── BalonixOS — Printing & Discovery Service ──────────────────────────────
#
# Enables CUPS printing with broad driver support (Gutenprint, HPLIP) and
# Avahi mDNS for zero-config automatic discovery of network/WiFi printers (AirPrint/Mopria).

{ config, pkgs, lib, ... }:

{
  # ── Printing (CUPS) ───────────────────────────────────────────────────────
  services.printing = {
    enable = true;
    browsed.enable = false; # Deaktiviert cups-browsed (verhindert fehlerhafte implicitclass-Warteschlangen und CVEs)
    drivers = with pkgs; [
      gutenprint
      hplip
    ];
  };

  # ── Network Printer & Service Discovery (Avahi / Zero-Config) ───────────
  services.avahi = {
    enable = true;
    nssmdns4 = true;
    openFirewall = true;
  };
}
