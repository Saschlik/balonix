import { App, Gtk } from "astal/gtk4";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import style from "./style.css";
import Bar from "./widget/Bar";
import { RadialMenu, toggleRadialOnMonitor } from "./widget/RadialMenu";
import { ScreenCorners } from "./widget/ScreenCorners";
import { MonitorIdentify, showMonitorIdentifyOverlays } from "./widget/MonitorIdentify";

import { clockControllers } from "./widget/ClockPill";
import { windowControllers, windowAskHandlers, windowResetHandlers } from "./widget/WindowPill";
import { appsControllers } from "./widget/AppsPill";
import { invalidateMatugenColorCache } from "./widget/ScrambleText";
import { refreshSpinLogos } from "./widget/SpinLogo";
import { refreshIdleLogos } from "./widget/omni/IdleBar";
import { notificationService } from "./service/notifications";
import { MATUGEN_DIR, USER_OVERRIDES_DIR } from "./service/paths";
import { audio } from "./service/audio";
import { brightness } from "./service/brightness";
import { niri } from "./service/niri";
import { privacyService } from "./service/privacy";
import { clockState } from "./service/clockState";
import { soundService, SoundEvent } from "./service/sounds";

function getFullCss(): string {
    let matugenCss = "";
    try {
        const matugenPath = `${MATUGEN_DIR}/gtk-4.css`;
        if (GLib.file_test(matugenPath, GLib.FileTest.EXISTS)) {
            const [ok, bytes] = GLib.file_get_contents(matugenPath);
            if (ok) {
                matugenCss = new TextDecoder().decode(bytes);
            }
        }
    } catch (_) {}
    const cleanStyle = style.replace(/@import\s+url\([^)]+\);?/g, "");
    let userOverrideCss = "";
    try {
        const overridePath = `${USER_OVERRIDES_DIR}/astal-override.css`;
        if (GLib.file_test(overridePath, GLib.FileTest.EXISTS)) {
            const [ok, bytes] = GLib.file_get_contents(overridePath);
            if (ok) {
                userOverrideCss = new TextDecoder().decode(bytes);
            }
        }
    } catch (_) {}
    return `${matugenCss}\n${cleanStyle}\n${userOverrideCss}`;
}

const themeMonitors: Gio.FileMonitor[] = [];

export function reloadTheme() {
    try {
        invalidateMatugenColorCache();
        const css = getFullCss();
        App.apply_css(css, true);
        refreshSpinLogos();
        refreshIdleLogos();
        console.log("Astal: Successfully reloaded Matugen theme colors");
    } catch (e) {
        console.error("Astal: Failed to reload theme CSS:", e);
    }
}

function getFocusedConnector(): string {
    const live = niri.getFocusedOutput();
    if (live) return live;
    try {
        const [ok, stdout] = GLib.spawn_command_line_sync("/run/current-system/sw/bin/niri msg -j workspaces");
        if (ok && stdout) {
            const list = JSON.parse(new TextDecoder().decode(stdout));
            const focused = list.find((w: any) => w.is_focused);
            if (focused && focused.output) return focused.output;
        }
    } catch (_) {}
    return App.get_monitors()[0]?.connector ?? "";
}

function firstValue<T>(map: Map<string, T>): T | undefined {
    return map.values().next().value;
}

function getTargetConnector(targetOutput?: string): string {
    if (targetOutput && targetOutput.trim()) {
        const trimmed = targetOutput.trim();
        const monitors = App.get_monitors();
        const match = monitors.find(m => m.connector === trimmed);
        if (match && match.connector) return match.connector;
    }
    return getFocusedConnector();
}

App.start({
    instanceName: "balonix-shell",
    main() {
        App.connect("shutdown", () => {
            privacyService.destroy();
            clockState.destroy();
        });
        reloadTheme();

        // Live File Watchers on Matugen generated files
        try {
            const matugenDir = MATUGEN_DIR;
            const cssPath = `${matugenDir}/gtk-4.css`;
            const logoPath = `${matugenDir}/balonix-logo.svg`;

            let debounceTimer: number | null = null;
            const scheduleReload = () => {
                if (debounceTimer) GLib.source_remove(debounceTimer);
                debounceTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 80, () => {
                    debounceTimer = null;
                    reloadTheme();
                    return GLib.SOURCE_REMOVE;
                });
            };

            // 1. Directory monitor (handles file replacements / atomic renames by Matugen)
            const genDir = Gio.File.new_for_path(matugenDir);
            const dirMon = genDir.monitor_directory(Gio.FileMonitorFlags.NONE, null);
            dirMon.connect("changed", (_mon, file) => {
                const name = file.get_basename();
                if (name === "gtk-4.css" || name === "balonix-logo.svg") {
                    scheduleReload();
                }
            });
            themeMonitors.push(dirMon);

            // 2. Direct file monitors on gtk-4.css and balonix-logo.svg (handles in-place writes)
            for (const watchedPath of [cssPath, logoPath]) {
                if (GLib.file_test(watchedPath, GLib.FileTest.EXISTS)) {
                    const watchedFile = Gio.File.new_for_path(watchedPath);
                    const fileMon = watchedFile.monitor_file(Gio.FileMonitorFlags.NONE, null);
                    fileMon.connect("changed", () => {
                        scheduleReload();
                    });
                    themeMonitors.push(fileMon);
                }
            }
        } catch (e) {
            console.error("Failed to setup Matugen file monitor:", e);
        }

        App.get_monitors().forEach(Bar);
        App.get_monitors().forEach(RadialMenu);
        App.get_monitors().forEach(ScreenCorners);
        App.get_monitors().forEach(MonitorIdentify);
        // NotificationPopups are intentionally disabled: notifications morph
        // out of the clock pill.

        // Deterministische Reload-Bestätigung erst senden, wenn alle Widgets
        // erstellt und der erste GTK4-Layout-Pass abgeschlossen ist (kein sleep).
        GLib.idle_add(GLib.PRIORITY_LOW, () => {
            try {
                const flagPath = `${GLib.get_user_runtime_dir()}/balonix/shell_reloaded.flag`;
                if (GLib.file_test(flagPath, GLib.FileTest.EXISTS)) {
                    try {
                        Gio.File.new_for_path(flagPath).delete(null);
                    } catch (_) {}
                    if (GLib.find_program_in_path("notify-send")) {
                        GLib.spawn_command_line_async(
                            'notify-send -a "Balonix Shell" -i preferences-desktop-theme "Desktop-Shell neu geladen" "AGS4 & Hardware-Dienste synchronisiert"',
                        );
                    }
                }
            } catch (e) {
                console.warn("Failed to emit reload notification:", e);
            }
            return GLib.SOURCE_REMOVE;
        });

        // Start/sync ClickClick acoustic daemon alongside AGS (also triggered on Mod+F5 reload)
        try {
            const ccScript = `${GLib.get_home_dir()}/balonixOS/scripts/clickclick/clickclick.sh`;
            if (GLib.file_test(ccScript, GLib.FileTest.EXISTS)) {
                GLib.spawn_command_line_async(`bash "${ccScript}" autostart`);
            }
        } catch (e) {
            console.error("Failed to autostart ClickClick daemon:", e);
        }
    },
    requestHandler(requestOrArgv: string | string[], res: (response: string) => void) {
        // Astal IO passes a single string; AGS passes an argv array. Support
        // both so the shell works with either IPC client.
        const request = (Array.isArray(requestOrArgv)
            ? requestOrArgv.join(" ")
            : requestOrArgv).trim();
        const parts = request.split(/\s+/);
        const cmd = parts[0];
        const arg1 = parts[1];
        const arg2 = parts[2];
        console.log("Astal IPC request:", cmd, arg1 || "", arg2 || "");

        if (cmd === "theme-reload" || cmd === "reload-theme") {
            reloadTheme();
            res("ok: theme reloaded");
        } else if (cmd === "toggle-radial" || cmd === "radial") {
            const conn = getTargetConnector(arg1);
            toggleRadialOnMonitor(conn);
            res("ok: radial toggled on " + conn);
        } else if (cmd === "toggle-omni" || cmd === "omni") {
            const conn = getTargetConnector(arg1);
            const fn = windowControllers.get(conn) || firstValue(windowControllers);
            fn?.();
            res("ok: omni toggled on " + conn);
        } else if (cmd === "reset-omni" || cmd === "clear-omni") {
            const conn = getTargetConnector(arg1);
            const fn = windowResetHandlers.get(conn) || firstValue(windowResetHandlers);
            fn?.();
            res("ok: omni reset on " + conn);
        } else if (cmd === "ask") {
            const maybeMon = parts[1];
            const hasMon = App.get_monitors().some(m => m.connector === maybeMon);
            const targetMon = hasMon ? maybeMon : undefined;
            const conn = getTargetConnector(targetMon);
            const fn = windowAskHandlers.get(conn) || firstValue(windowAskHandlers);
            const query = hasMon
                ? request.replace(new RegExp(`^ask\\s+${maybeMon}\\s*`), "").trim()
                : request.replace(/^ask\s*/, "").trim();
            fn?.(query);
            res("ok: ask sent to " + conn + ": " + query);
        } else if (cmd === "notifs" || cmd === "notifications") {
            const list = notificationService.notifications.get();
            res(JSON.stringify(list.map(n => ({ id: n.id, app: n.appName, summary: n.summary, time: n.timeStr }))));
        } else if (cmd === "clear-notifs" || cmd === "clear-notifications") {
            notificationService.clearAll();
            res("ok: all notifications cleared");
        } else if (cmd === "toggle-dnd" || cmd === "dnd") {
            notificationService.toggleDnd();
            res("ok: dnd " + (notificationService.dnd.get() ? "on" : "off"));
        } else if (cmd === "set-dnd") {
            const enabled = ["on", "true", "1", "enable"].includes((arg1 || "").toLowerCase());
            notificationService.setDnd(enabled);
            res("ok: dnd " + (enabled ? "on" : "off"));
        } else if (cmd === "get-dnd") {
            res(notificationService.dnd.get() ? "true" : "false");
        } else if (cmd === "open-clock" || cmd === "clock-app") {
            clockState.openClockApp(arg1 || "timer");
            res("ok: clock app opened (" + (arg1 || "timer") + ")");
        } else if (cmd === "identify-monitors" || cmd === "identify-displays") {
            const payload = request.replace(/^identify-(?:monitors|displays)\s*/i, "").trim();
            showMonitorIdentifyOverlays(payload || undefined);
            res("ok: monitor identify overlays shown");
        } else if (cmd === "toggle-apps" || cmd === "apps") {
            const conn = getTargetConnector(arg1);
            const fn = appsControllers.get(conn) || firstValue(appsControllers);
            fn?.();
            res("ok: apps toggled on " + conn);
        } else if (cmd === "toggle-clock" || cmd === "clock") {
            if (arg1 === "tab" && arg2) {
                const conn = getTargetConnector(parts[3]);
                const ctrl = clockControllers.get(conn) || firstValue(clockControllers);
                ctrl?.setTab(arg2 as any);
                res("ok: clock tab set to " + arg2 + " on " + conn);
            } else {
                const conn = getTargetConnector(arg1);
                const ctrl = clockControllers.get(conn) || firstValue(clockControllers);
                ctrl?.toggle();
                res("ok: clock toggled on " + conn);
            }
        } else if (cmd === "audio") {
            if (arg1 === "raise") {
                audio.raise();
                res("ok: audio raised");
            } else if (arg1 === "lower") {
                audio.lower();
                res("ok: audio lowered");
            } else if (arg1 === "toggleMute" || arg1 === "mute") {
                audio.toggleMute();
                res("ok: audio mute toggled");
            } else if (arg1 === "state") {
                // Live view of what the OSD/mixer actually think the default
                // sink is, plus the wpctl truth. Diagnoses stale AstalWp
                // endpoints after a device switch.
                res(audio.debugState());
            } else if (arg1 === "resync") {
                audio.resyncNow("ipc");
                res("ok: audio resync scheduled");
            } else {
                res("unknown audio subcmd: " + arg1);
            }
        } else if (cmd === "brightness") {
            if (arg1 === "raise") {
                brightness.raise();
                res("ok: brightness raised");
            } else if (arg1 === "lower") {
                brightness.lower();
                res("ok: brightness lowered");
            } else if (arg1 === "set" && arg2) {
                const mon = getFocusedConnector();
                brightness.setBrightness(mon, parseInt(arg2, 10));
                res("ok: brightness set");
            } else {
                res("unknown brightness subcmd: " + arg1);
            }
        } else if (cmd === "sound" && arg1) {
            const scale = arg2 ? parseFloat(arg2) : undefined;
            soundService.play(arg1 as SoundEvent, Number.isFinite(scale) ? scale : undefined);
            res("ok: sound " + arg1);
        } else if (cmd === "ping") {
            res("pong");
        } else if (cmd === "debug") {
            const wins = App.get_windows().map(w => ({
                name: w.name,
                width: w.get_width(),
                height: w.get_height(),
                visible: w.get_visible(),
                request: w.get_size_request(),
            }));
            res(JSON.stringify({
                windows: wins,
                focused: getFocusedConnector(),
            }, null, 2));
        } else {
            res("unknown command: " + cmd);
        }
    }
});
