import { CONFIGS_DIR, REPO_DIR, SCRIPTS_DIR } from "../../service/paths";
import { notificationService } from "../../service/notifications";
import { soundService } from "../../service/sounds";
import type { RadialSliceItem } from "./types";

export interface RadialActionDeps {
    wifiEnabled: () => boolean;
    bluetoothEnabled: () => boolean;
    spawnAndRefresh: (cmd: string, refreshAfter: boolean) => void;
    queueDraw: () => void;
}

export function executeRadialAction(
    item: RadialSliceItem,
    refreshAfter: boolean,
    deps: RadialActionDeps,
): void {
    const S = SCRIPTS_DIR;
    const C = CONFIGS_DIR;
    const R = REPO_DIR;

    soundService.play("radial_select");

    if (item.action === "theme-scheme" && item.scheme) {
        deps.spawnAndRefresh(`${S}/theme_matugen/theme_ctl.sh set --keep-auto --no-wall --type ${item.scheme}`, refreshAfter);
        return;
    }
    if (item.action === "clickclick-set" && item.scheme) {
        deps.spawnAndRefresh(`${S}/clickclick/clickclick.sh preset ${item.scheme}`, refreshAfter);
        return;
    }
    if (item.action === "scale-set" && item.scaleVal) {
        deps.spawnAndRefresh(`python3 ${S}/desktop_apps/settings_backend.py action display_adjust_scale ${item.scaleVal}`, refreshAfter);
        return;
    }
    if (item.action === "toggle-dnd") {
        notificationService.toggleDnd();
        deps.queueDraw();
        return;
    }

    const cmds: Record<string, string> = {
        "toggle-wifi": `nmcli radio wifi ${deps.wifiEnabled() ? "off" : "on"}`,
        "toggle-bluetooth": `bluetoothctl power ${deps.bluetoothEnabled() ? "off" : "on"}`,
        "toggle-vpn": `python3 ${S}/desktop_apps/settings_backend.py action vpn_toggle`,
        "toggle-nightlight": `python3 ${S}/desktop_apps/settings_backend.py action display_toggle_nightlight`,
        "toggle-idle": `python3 ${S}/desktop_apps/settings_backend.py action idle_toggle`,

        "theme-toggle": `${S}/theme_matugen/theme_ctl.sh toggle`,
        "theme-random": `${S}/theme_matugen/theme_ctl.sh random`,
        "theme-waypaper": `uwsm app -- waypaper`,
        "niri-blur-toggle": `python3 ${S}/desktop_apps/settings_backend.py action niri_blur_toggle`,
        "niri-shadows-toggle": `python3 ${S}/desktop_apps/settings_backend.py action niri_toggle_shadows`,
        "niri-anim-toggle": `python3 ${S}/desktop_apps/settings_backend.py action niri_anim_toggle`,
        "niri-focus-toggle": `python3 ${S}/desktop_apps/settings_backend.py action niri_toggle_focus_ring`,
        "brightness-ddc": `uwsm app -- balonix-settings --page=devices`,

        "scale-up": `python3 ${S}/desktop_apps/settings_backend.py action display_adjust_scale +`,
        "scale-down": `python3 ${S}/desktop_apps/settings_backend.py action display_adjust_scale -`,
        "niri-canvas": `if command -v niri-canvas >/dev/null 2>&1; then uwsm app -- niri-canvas; else uwsm app -- balonix-settings --page=devices; fi`,
        "rotate-cw": `python3 ${S}/desktop_apps/settings_backend.py action display_rotate cw`,
        "rotate-ccw": `python3 ${S}/desktop_apps/settings_backend.py action display_rotate ccw`,
        "rotate-180": `python3 ${S}/desktop_apps/settings_backend.py action display_rotate 180`,
        "rotate-normal": `python3 ${S}/desktop_apps/settings_backend.py action display_rotate normal`,
        "display-identify": `python3 ${S}/desktop_apps/settings_backend.py action display_identify_monitors`,
        "display-auto-align": `python3 ${S}/desktop_apps/settings_backend.py action display_auto_align`,

        "audio-switch": `python3 ${S}/desktop_apps/settings_backend.py action audio_cycle_sink`,
        "mic-switch": `python3 ${S}/desktop_apps/settings_backend.py action audio_cycle_source`,
        "audio-mixer": `uwsm app -- pwvucontrol`,
        "audio-routing": `uwsm app -- qpwgraph`,
        "audio-settings": `uwsm app -- balonix-settings --page=audio`,
        "spatialwire-gui": `if command -v spatialwire-settings >/dev/null 2>&1; then uwsm app -- spatialwire-settings; elif [ -x "$HOME/.local/bin/spatialwire-settings" ]; then uwsm app -- "$HOME/.local/bin/spatialwire-settings"; elif command -v spatialwire >/dev/null 2>&1; then spatialwire gui; fi`,
        "clickclick": `${S}/clickclick/clickclick.sh toggle`,
        "clickclick-mouse-toggle": `${S}/clickclick/clickclick.sh mice toggle`,
        "clickclick-events-toggle": `${S}/clickclick/clickclick.sh events toggle`,

        "screenshot": `niri msg action screenshot`,
        "color-picker": `hyprpicker -a`,
        "ocr": `slurp | grim -g - - | tesseract stdin stdout -l deu+eng | wl-copy`,
        "clipboard-persist": `python3 ${S}/desktop_apps/balonix_clipboard.py`,
        "calculator": `if command -v gnome-calculator >/dev/null 2>&1; then uwsm app -- gnome-calculator; else bash ${C}/astal/astal-ipc.sh toggle-apps; fi`,
        "songrec": `${S}/music/music_recognition.sh`,

        "settings-gui": `uwsm app -- balonix-settings`,
        "mission-center": `uwsm app -- missioncenter || uwsm app -- ghostty --class=btop -e btop`,
        "sys-update": `if command -v personal-update >/dev/null 2>&1; then uwsm app -- ghostty --class=sysupdate --wait-after-command=true -e personal-update; elif [ -x "$HOME/.local/bin/personal-update" ]; then uwsm app -- ghostty --class=sysupdate --wait-after-command=true -e "$HOME/.local/bin/personal-update"; elif command -v balonix-update >/dev/null 2>&1; then uwsm app -- ghostty --class=sysupdate --wait-after-command=true -e balonix-update; else uwsm app -- ghostty --class=sysupdate --wait-after-command=true -e ${S}/update_balonix.sh; fi`,
        "nix-optimize": `uwsm app -- ghostty --class=nix_cache --wait-after-command=true -e ${S}/desktop_apps/cache_purge.sh`,
        "tablet-mode-toggle": `${S}/desktop_apps/tablet_mode.sh toggle`,
        "bluetooth": `uwsm app -- blueman-manager`,
        "openrgb": `uwsm app -- openrgb`,
        "gparted": `uwsm app -- gparted`,
        "cfg-niri": `python3 ${S}/desktop_apps/settings_backend.py action open_config ${C}/niri/config.kdl`,
        "cfg-keybinds": `python3 ${S}/desktop_apps/settings_backend.py action open_config ${R}/settings/keybinds.kdl`,
        "desktop-reload": `niri msg action load-config-file; bash ${S}/desktop_apps/reload_shell.sh`,

        "lock-screen": `loginctl lock-session`,
        "power-off-monitors": `niri msg action power-off-monitors`,
        "suspend": `systemctl suspend`,
        "logout": `niri msg action quit`,
        "reboot": `systemctl reboot`,
        "shutdown": `systemctl poweroff`,
    };

    const cmd = cmds[item.action || ""];
    if (cmd) {
        deps.spawnAndRefresh(cmd, refreshAfter);
    }
}
