# ── BalonixOS — Graphics Tablet Support (Level 2) ────────────────────────
#
# Generic support for pen tablets / pen displays from any vendor. Provides
# the libinput/udev plumbing plus a selectable driver backend:
#
#   driver = "kernel"            → in-kernel drivers + libinput (default)
#   driver = "opentabletdriver"  → OpenTabletDriver userspace daemon
#
# Kernel mode loads both `wacom` (Wacom devices) and `hid-uclogic`
# (UC-Logic-based devices such as XP-Pen, Huion, Ugee, Gaomon, Veikk).
# Brands that are not covered by the kernel can use OpenTabletDriver.
#
# Both backends are mutually exclusive: OpenTabletDriver blacklists the
# kernel `wacom` and `hid-uclogic` modules, so enabling both would leave the
# tablet without a working driver. The module enforces exactly one backend.
#
# Wayland compositors (Niri) talk to tablets through libinput, so no X11
# driver is required. Native Wayland apps (Krita, GIMP, Blender, Inkscape)
# and XWayland apps (via xwayland-satellite) receive pressure, tilt and pen
# buttons through the Wayland tablet protocol.
#
# The screen mapping, handedness and calibration live in the user-level
# Niri config: settings/input.kdl → input { tablet { … } }.

{ config, lib, pkgs, ... }:

let
  cfg = config.balonix.hardware.tablet;
in
{
  config = lib.mkIf cfg.enable {
    # libwacom ships the Wacom device database and 65-libwacom.rules. It is
    # harmless for other vendors and provides stable /dev/input/by-id
    # symlinks plus tablet metadata for libinput/apps.
    services.udev.packages = [ pkgs.libwacom ];
    environment.systemPackages = [ pkgs.libwacom ];

    # ── Driver backend (exactly one) ────────────────────────────────────
    hardware.opentabletdriver.enable = cfg.driver == "opentabletdriver";

    # Kernel mode: load the in-kernel tablet drivers. In OTD mode they stay
    # blacklisted (OTD handles the device through hidraw).
    boot.kernelModules = lib.mkIf (cfg.driver == "kernel") [
      "wacom"       # Wacom (CTL, Intuos, Cintiq, …)
      "hid-uclogic" # UC-Logic based: XP-Pen, Huion, Ugee, Gaomon, Veikk, …
    ];
  };
}
