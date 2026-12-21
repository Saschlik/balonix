# ── BalonixOS — ClickClick (Level 3) ────────────────────────────────────
#
# Low-latency keyboard & mouse acoustic feedback daemon (evdev + PipeWire).
# Packaged declaratively so the running system never depends on a mutable
# `target/release` artifact inside the repository.

{ lib, rustPlatform, pkg-config, alsa-lib }:

rustPlatform.buildRustPackage {
  pname = "clickclick";
  version = "1.0.0";

  src = ../../scripts/clickclick/clickclick_rs;

  cargoLock.lockFile = ../../scripts/clickclick/clickclick_rs/Cargo.lock;

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ alsa-lib ];

  postInstall = ''
    mkdir -p "$out/share/clickclick"
    cp -r ${../../scripts/clickclick/presets} "$out/share/clickclick/presets"
    cp -r ${../../scripts/clickclick/events} "$out/share/clickclick/events"
    cp ${../../scripts/clickclick/LICENSE} "$out/share/clickclick/LICENSE"
    cp ${../../scripts/clickclick/AUDIO_LICENSES.md} "$out/share/clickclick/AUDIO_LICENSES.md"
  '';

  meta = {
    description = "Low-latency keyboard, mouse & desktop UI event acoustic feedback daemon (evdev + PipeWire)";
    license = lib.licenses.mpl20;
    mainProgram = "clickclickd";
    platforms = lib.platforms.linux;
  };
}
