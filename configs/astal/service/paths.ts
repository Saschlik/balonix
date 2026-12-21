import GLib from "gi://GLib";

/**
 * Central path resolution for the BalonixOS AGS/Astal shell.
 *
 * `BALONIX_REPO` is set by the declarative `balonix-shell` wrapper
 * (`pkgs/balonix-shell`). The fallback keeps the shell usable when it is
 * started directly from a checkout during development.
 */
export const REPO_DIR =
    GLib.getenv("BALONIX_REPO") || `${GLib.get_home_dir()}/balonixOS`;

export const SCRIPTS_DIR = `${REPO_DIR}/scripts`;
export const CONFIGS_DIR = `${REPO_DIR}/configs`;

/**
 * Resolve the orchestrator from PATH (the declarative Nix package).
 * Never point at `target/release` in the repo: a stale dev binary would
 * silently shadow the Nix build and run outdated routing/security logic.
 */
export const ORCHESTRATOR_BIN =
    GLib.find_program_in_path("balonixos-orchestrator")
    || "/run/current-system/sw/bin/balonixos-orchestrator";

const USER_MATUGEN_DIR = `${GLib.get_home_dir()}/.config/matugen/generated`;
const REPO_MATUGEN_DIR = `${CONFIGS_DIR}/matugen/generated`;

export const MATUGEN_DIR =
    GLib.file_test(`${USER_MATUGEN_DIR}/gtk-4.css`, GLib.FileTest.EXISTS)
    || GLib.file_test(`${USER_MATUGEN_DIR}/astal-colors.json`, GLib.FileTest.EXISTS)
        ? USER_MATUGEN_DIR
        : (GLib.file_test(REPO_MATUGEN_DIR, GLib.FileTest.IS_DIR) ? REPO_MATUGEN_DIR : USER_MATUGEN_DIR);

export const USER_OVERRIDES_DIR = `${GLib.get_home_dir()}/.config/balonix/overrides`;
