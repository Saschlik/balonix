# ── BalonixOS — On-Demand Semantic Indexer & Memory Store (Level 2) ────────
# Pure GGUF + SQLite/FTS5/Vec0 architecture managed by Layer 7 of the Rust
# Hybrid Harness (`balonixos-orchestrator`). No persistent ONNX Python daemon.
{ config, pkgs, lib, ... }:

let
  user = config.balonix.username;
  userHome = config.users.users.${user}.home;
  sqliteVecLib = "${pkgs.sqlite-vec}/lib/vec0";

  baloIndexerCli = pkgs.writeShellScriptBin "balo-indexer" ''
    exec balonixos-orchestrator harness status "$@"
  '';
in
{
  environment.systemPackages = [
    pkgs.sqlite-vec
    baloIndexerCli
  ];

  environment.sessionVariables = {
    SQLITE_VEC_EXT = sqliteVecLib;
    BALO_DB_PATH = "${userHome}/.local/share/balonix/index.sqlite";
    BALO_THUMB_DIR = "${userHome}/.cache/balonix/thumbs";
    BALO_MODEL_DIR = "${userHome}/.local/share/balonix/models";
  };
}
