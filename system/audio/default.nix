# ── BalonixOS — Audio (PipeWire) ────────────────────────────────────────
#
# PipeWire audio stack with WirePlumber, bit-perfect clock config,
# and low-latency PulseAudio client settings.

{ config, pkgs, lib, ... }:

{
  # ── PulseAudio disabled, PipeWire takes over ──────────────────────────
  services.pulseaudio.enable = false;
  security.rtkit.enable = true;

  # Expose `pw-jack` wrapper explicitly without deprecated global LD_LIBRARY_PATH impurity
  environment.systemPackages = [ pkgs.pipewire.jack ];

  services.pipewire = {
    enable = true;
    alsa.enable = true;
    alsa.support32Bit = true;
    pulse.enable = true;

    # Session manager for hardware detection
    wireplumber.enable = true;

    # ── Bit-perfect clock config ────────────────────────────────────────
    extraConfig.pipewire."91-bitperfect" = {
      "context.properties" = {
        "default.clock.rate" = 48000;
        "default.clock.allowed-rates" = [ 44100 48000 88200 96000 192000 ];
        "default.clock.quantum" = 512;
        "default.clock.min-quantum" = 128;
        "default.clock.max-quantum" = 2048;
      };
    };

    # ── PulseAudio client low-latency ───────────────────────────────────
    extraConfig.pipewire-pulse."92-low-latency" = {
      "pulse.properties" = {
        "pulse.min.req" = "128/48000";
        "pulse.default.req" = "512/48000";
        "pulse.max.req" = "2048/48000";
        "pulse.min.quantum" = "128/48000";
        "pulse.max.quantum" = "2048/48000";
      };
      "stream.properties" = {
        "node.latency" = "512/48000";
        # Polyphase-Sinc > 100 dB Stopband-Dämpfung (verhindert Hochton-Aliasing & HRTF-Phasenfehler bei 44.1/48 kHz)
        "resample.quality" = 10;
      };
    };
  };
}
