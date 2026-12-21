# ── BalonixOS — Boot-Integritätsprüfung nach Systemstart (ADR-0021) ──────
#
# Prüft nach dem Boot (Level 1/2), ob die aktive Generation sauber gestartet ist
# (/etc/balonix, /run/current-system, D-Bus, fehlgeschlagene System-Units) und
# schreibt das Ergebnis atomar nach `/run/balonix-boot-health.json`.

{ config, pkgs, lib, ... }:

let
  bootVerify = pkgs.writeShellApplication {
    name = "balonix-boot-verify";
    runtimeInputs = with pkgs; [ bash coreutils gnugrep jq systemd ];
    text = ''
      set -euo pipefail

      health_file="/run/balonix-boot-health.json"
      tmp_file="/run/.tmp-balonix-boot-health.json"

      status="healthy"
      gen_num="unknown"
      if [ -L /nix/var/nix/profiles/system ]; then
        gen_num=$(readlink /nix/var/nix/profiles/system | grep -o '[0-9]\+' || echo "unknown")
      fi
      kernel_rel=$(uname -r 2>/dev/null || echo "unknown")
      now_iso=$(date -Iseconds)

      if [ ! -e /etc/balonix ] || [ ! -d /run/current-system ]; then
        status="degraded"
      fi

      if ! systemctl is-active --quiet dbus.service 2>/dev/null && ! systemctl is-active --quiet dbus-broker.service 2>/dev/null; then
        status="degraded"
      fi

      failed_raw=$(systemctl --failed --no-legend --plain 2>/dev/null | awk '{print $1}' | grep -E '^(dbus|systemd-journald|systemd-logind|balonix-|NetworkManager)' || true)
      if [ -n "$failed_raw" ]; then
        status="degraded"
      fi

      failed_json=$(printf '%s\n' "$failed_raw" | jq -R . | jq -s 'map(select(length > 0))')

      jq -nc \
        --arg status "$status" \
        --arg generation "$gen_num" \
        --arg kernel "$kernel_rel" \
        --arg at "$now_iso" \
        --argjson failed_units "$failed_json" \
        '{
          status: $status,
          generation: $generation,
          kernel: $kernel,
          at: $at,
          failed_units: $failed_units
        }' > "$tmp_file"
      mv -f "$tmp_file" "$health_file"
      chmod 0644 "$health_file"

      echo "[balonix-boot-verify] status=$status generation=$gen_num kernel=$kernel_rel"
    '';
  };
in
{
  config = lib.mkIf config.balonix.update.bootVerify.enable {
    environment.systemPackages = [ bootVerify ];

    systemd.services.balonix-boot-verify = {
      description = "BalonixOS Boot Health Verification";
      after = [ "multi-user.target" ];
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "${bootVerify}/bin/balonix-boot-verify";
        StandardOutput = "journal";
        StandardError = "journal";
      };
    };
  };
}
