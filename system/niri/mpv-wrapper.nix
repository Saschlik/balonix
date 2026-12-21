# ── BalonixOS — mpv wrapper for OPEN_SUBTITLES_API_KEY ─────────────────
#
# Why this exists: uosc (mpv's UI) reads the OpenSubtitles key from
# $OPEN_SUBTITLES_API_KEY. We don't want that key on disk in cleartext,
# so we load it from /run/agenix/open-subtitles-api-key (decrypted at
# boot by agenix) and pass it to mpv as an environment variable.
#
# Why "balonixos-mpv" (not "mpv")?
#   Overriding the system mpv via NixOS is fragile — it conflicts
#   with other packages (fish-completions, etc.) that derive from
#   pkgs.mpv. We instead provide a wrapper named balonixos-mpv that
#   loads the secret, exports it, then execs the real mpv.
#   Users (and rofi/walker launchers) call balonixos-mpv instead
#   of mpv. The real mpv still works as before (without the env var).
#
# Failure modes (same as before):
#   - /run/agenix/ missing → warn, empty key, still exec mpv
#   - File unreadable → warn, empty key, still exec mpv
#   - File readable, non-empty → export the key

{ config, pkgs, lib, ... }:

let
  # Path to the decrypted secret. Symlink: easy to find, easy to
  # change in one place if the secret path ever changes.
  secretPath = "/run/agenix/open-subtitles-api-key";

  # The wrapper script content (no shebang — writeShellScriptBin adds one).
  # Uses single-quotes for SECRET_FILE to prevent shell interpolation.
  wrapperScript = ''
    set -e

    # BalonixOS mpv wrapper — loads OPEN_SUBTITLES_API_KEY from
    # /run/agenix/ at RUNTIME, then execs the real mpv.

    SECRET_FILE='${secretPath}'

    if [ -r "$SECRET_FILE" ]; then
      KEY=$(head -1 "$SECRET_FILE" | tr -d '[:space:]')
      if [ -n "$KEY" ]; then
        OPEN_SUBTITLES_API_KEY="$KEY"
        export OPEN_SUBTITLES_API_KEY
      else
        echo "[balonixos-mpv] WARN: $SECRET_FILE is empty" >&2
        OPEN_SUBTITLES_API_KEY=""
        export OPEN_SUBTITLES_API_KEY
      fi
    else
      echo "[balonixos-mpv] WARN: $SECRET_FILE not readable" >&2
      echo "[balonixos-mpv] (agenix not ready? or outside BalonixOS?)" >&2
      echo "[balonixos-mpv] OpenSubtitles feature disabled in mpv" >&2
      OPEN_SUBTITLES_API_KEY=""
      export OPEN_SUBTITLES_API_KEY
    fi

    # Hand off to real mpv. exec replaces this process — mpv becomes
    # the foreground program with our env var inherited.
    exec ${pkgs.mpv}/bin/mpv "$@"
  '';

  wrapperPackage = pkgs.writeShellScriptBin "balonixos-mpv" wrapperScript;
in
{
  # Install the wrapper. Available as balonixos-mpv from PATH.
  environment.systemPackages = [ wrapperPackage ];

  # Add a system-wide alias so typing "mpv" also works.
  # The alias only applies to interactive shells (where PS1 is set).
  environment.etc."profile.d/balonixos-mpv-alias.sh".text = ''
    # BalonixOS: alias mpv to balonixos-mpv
    if [ -n "$PS1" ]; then
      alias mpv=balonixos-mpv
    fi
  '';
}