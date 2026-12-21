# ── BalonixOS — AGS/Astal Desktop Shell Wrapper (Level 3) ──────────────
#
# Wraps the upstream `ags` CLI (built with all Astal libraries via `agsFull`)
# and exposes the matching Astal GJS bindings through `ASTAL_GJS`.
#
# The shell source stays in the repository so it can be edited live. The
# wrapper only provides a stable, declarative runtime environment:
#   - `ags` + all Astal typelibs / GIR data (from the AGS flake)
#   - `astal` GJS bindings (from the Astal flake's `lang/gjs`)
#   - `BALONIX_REPO` for repo-relative paths in the TypeScript widgets
#   - `glib-networking` as GIO TLS backend (see below)
#
# `configs/astal/astal-env.sh` uses `--print-astal-gjs` to obtain the
# `--alias astal=...` path before invoking the AGS bundler.
#
# Why glib-networking: AstalMpris downloads remote `mpris:artUrl` images
# (e.g. Spotify's `https://i.scdn.co/...`) through libsoup. libsoup gets its
# TLS support from GIO's `libgiognutls.so` module, which only exists in
# `glib-networking`. Without it every HTTPS cover download fails with
# "TLS support is not available", `cover_art` stays empty and the media card
# falls back to the generic note glyph — while players that expose a local
# `file://` artwork (Firefox/Zen) keep working. That asymmetry is what made
# Spotify look broken and Firefox fine.

{ lib, stdenv, ags, astal-gjs, glib-networking, repoPath ? "" }:

stdenv.mkDerivation {
  pname = "balonix-shell";
  version = "0.1.0";

  dontUnpack = true;

  installPhase = ''
    runHook preInstall

    mkdir -p $out/bin
    cat > $out/bin/balonix-shell <<EOF
#!/bin/sh
export ASTAL_GJS="${astal-gjs}/share/astal/gjs"
export BALONIX_REPO="${repoPath}"

# GIO TLS backend for libsoup (AstalMpris cover art downloads). Keep any
# modules the session already provides (dconf, gvfs, …) and append ours.
if [ -n "''${GIO_EXTRA_MODULES:-}" ]; then
    export GIO_EXTRA_MODULES="${glib-networking}/lib/gio/modules:''${GIO_EXTRA_MODULES}"
else
    export GIO_EXTRA_MODULES="${glib-networking}/lib/gio/modules"
fi

if [ "\$1" = "--print-astal-gjs" ]; then
    printf '%s\n' "\$ASTAL_GJS"
    exit 0
fi

exec "${ags}/bin/ags" "\$@"
EOF
    chmod +x $out/bin/balonix-shell

    runHook postInstall
  '';

  meta = {
    description = "BalonixOS AGS/Astal desktop shell runtime";
    homepage = "https://github.com/Aylur/ags";
    license = lib.licenses.gpl3Plus;
    mainProgram = "balonix-shell";
    platforms = lib.platforms.linux;
  };
}
