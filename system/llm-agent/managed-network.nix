# ── BalonixOS — Agent-Managed Network & Firewall ─────────────────────────
#
# Ports and network options declared by Balo (NetworkSentinel Begabung).
# Automatically merged with system/network/default.nix by NixOS module system.
# Managed by the agent — safe to edit declaratively.

{ config, pkgs, lib, ... }:

{
  networking.firewall = {
    # ── Agent-managed TCP Ports (start) ────────────────────────────────
    allowedTCPPorts = [
    ];
    # ── Agent-managed TCP Ports (end) ──────────────────────────────────

    # ── Agent-managed UDP Ports (start) ────────────────────────────────
    allowedUDPPorts = [
    ];
    # ── Agent-managed UDP Ports (end) ──────────────────────────────────
  };
}
