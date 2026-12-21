import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";

export interface PrivacyData {
    mic: boolean;
    camera: boolean;
    screen: boolean;
    mic_apps: string[];
    cam_apps: string[];
    screen_apps: string[];
    mic_muted: boolean;
}

const IGNORED_APPS = new Set([
    ".quickshell-wrapped",
    "quickshell",
    ".ags-wrapped",
    "ags",
    "wireplumber",
    "balonix-shell",
    "gjs",
    "pipewire",
]);

const RELEVANT_PW_TYPES = new Set([
    "PipeWire:Interface:Node",
    "PipeWire:Interface:Device",
    "PipeWire:Interface:Metadata",
]);

function normalizePwType(rawType: string): string {
    const idx = rawType.indexOf(" (");
    return (idx >= 0 ? rawType.slice(0, idx) : rawType).trim();
}

function arraysEqual(a: string[], b: string[]): boolean {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
        if (a[i] !== b[i]) return false;
    }
    return true;
}

function capitalize(str: string): string {
    if (!str) return "";
    return str.charAt(0).toUpperCase() + str.slice(1).toLowerCase();
}

export class PrivacyService {
    readonly mic = Variable<boolean>(false);
    readonly camera = Variable<boolean>(false);
    readonly screen = Variable<boolean>(false);
    readonly micApps = Variable<string[]>([]);
    readonly camApps = Variable<string[]>([]);
    readonly screenApps = Variable<string[]>([]);
    readonly isAnyActive = Variable<boolean>(false);
    readonly micMuted = Variable<boolean>(false);
    readonly sensorActive = Variable<boolean>(false); // mic || camera (Android Material Green Dot)
    readonly sensorTooltip = Variable<string>("");
    readonly screenTooltip = Variable<string>("");

    private debounceTimer: number | null = null;
    private restartTimer: number | null = null;
    private isChecking = false;
    private stopped = false;
    private monitorProc: Gio.Subprocess | null = null;
    private monitorStartedAtUs = 0;

    constructor() {
        this.poll();
        this.startPipeWireMonitor();
    }

    destroy() {
        this.stopped = true;
        if (this.debounceTimer !== null) {
            GLib.source_remove(this.debounceTimer);
            this.debounceTimer = null;
        }
        if (this.restartTimer !== null) {
            GLib.source_remove(this.restartTimer);
            this.restartTimer = null;
        }
        if (this.monitorProc) {
            try {
                this.monitorProc.force_exit();
            } catch (_) {}
            this.monitorProc = null;
        }
    }

    private schedulePoll(delayMs = 200) {
        if (this.debounceTimer !== null) {
            GLib.source_remove(this.debounceTimer);
            this.debounceTimer = null;
        }
        this.debounceTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT_IDLE, delayMs, () => {
            this.debounceTimer = null;
            this.poll();
            return GLib.SOURCE_REMOVE;
        });
    }

    private startPipeWireMonitor() {
        try {
            this.monitorStartedAtUs = GLib.get_monotonic_time();
            const proc = new Gio.Subprocess({
                argv: ["stdbuf", "-oL", "pw-mon", "-N", "-o", "-a", "-p"],
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            });
            proc.init(null);
            this.monitorProc = proc;

            const stream = new Gio.DataInputStream({
                base_stream: proc.get_stdout_pipe()!,
                close_base_stream: true,
            });

            // `pw-dump` and `wpctl` register temporary `PipeWire:Interface:Client`
            // objects on every invocation. Filtering out non-Node/Device/Metadata
            // blocks prevents `poll()` from endlessly re-triggering itself.
            const knownTypes = new Map<number, string>();
            let blockAction: "added" | "changed" | "removed" | "" = "";
            let blockId: number | null = null;
            let blockType = "";

            const flushBlock = () => {
                if (!blockAction) return;
                let relevant = false;
                if (blockAction === "added" || blockAction === "changed") {
                    if (blockId !== null && blockType) {
                        knownTypes.set(blockId, blockType);
                    }
                    relevant = RELEVANT_PW_TYPES.has(blockType);
                } else if (blockAction === "removed") {
                    const prevType = blockId !== null ? knownTypes.get(blockId) : undefined;
                    if (blockId !== null) knownTypes.delete(blockId);
                    relevant = prevType ? RELEVANT_PW_TYPES.has(prevType) : true;
                }
                blockAction = "";
                blockId = null;
                blockType = "";

                if (relevant && (GLib.get_monotonic_time() - this.monitorStartedAtUs > 400_000)) {
                    this.schedulePoll(200);
                }
            };

            const readNext = () => {
                stream.read_line_async(GLib.PRIORITY_DEFAULT_IDLE, null, (source, res) => {
                    try {
                        const [line] = source!.read_line_finish_utf8(res);
                        if (line !== null) {
                            const trimmed = line.trim();
                            if (trimmed === "") {
                                flushBlock();
                            } else if (trimmed === "added:") {
                                flushBlock();
                                blockAction = "added";
                            } else if (trimmed === "changed:") {
                                flushBlock();
                                blockAction = "changed";
                            } else if (trimmed === "removed:") {
                                flushBlock();
                                blockAction = "removed";
                            } else if (trimmed.startsWith("id:")) {
                                const parsedId = parseInt(trimmed.slice(3).trim(), 10);
                                if (!Number.isNaN(parsedId)) blockId = parsedId;
                            } else if (trimmed.startsWith("type:")) {
                                blockType = normalizePwType(trimmed.slice(5).trim());
                            }
                            readNext();
                        } else {
                            flushBlock();
                            this.scheduleMonitorRestart();
                        }
                    } catch (_) {
                        this.scheduleMonitorRestart();
                    }
                });
            };
            readNext();
        } catch (_) {
            this.scheduleMonitorRestart();
        }
    }

    private scheduleMonitorRestart() {
        this.monitorProc = null;
        if (this.stopped) return;
        if (this.restartTimer !== null) {
            GLib.source_remove(this.restartTimer);
        }
        this.restartTimer = GLib.timeout_add(GLib.PRIORITY_LOW, 2500, () => {
            this.restartTimer = null;
            if (!this.stopped) {
                this.startPipeWireMonitor();
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    private runAsync(argv: string[]): Promise<string> {
        return new Promise((resolve) => {
            try {
                const proc = Gio.Subprocess.new(
                    argv,
                    Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
                );
                proc.communicate_utf8_async(null, null, (_p, res) => {
                    try {
                        const [, stdout] = proc.communicate_utf8_finish(res);
                        resolve(stdout || "");
                    } catch (_) {
                        resolve("");
                    }
                });
            } catch (_) {
                resolve("");
            }
        });
    }

    async poll() {
        if (this.isChecking) return;
        this.isChecking = true;

        try {
            const [pwOut, wpOut] = await Promise.all([
                this.runAsync(["pw-dump"]),
                this.runAsync(["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"]),
            ]);

            const micSet = new Set<string>();
            const camSet = new Set<string>();
            const screenSet = new Set<string>();

            if (pwOut && pwOut.trim().length > 0) {
                try {
                    const dump = JSON.parse(pwOut);
                    if (Array.isArray(dump)) {
                        for (const obj of dump) {
                            if (obj?.type !== "PipeWire:Interface:Node") continue;
                            const info = obj.info;
                            if (info?.state !== "running") continue;
                            const props = info.props || {};
                            const mediaClass = String(props["media.class"] || "");
                            if (
                                mediaClass !== "Stream/Input/Audio" &&
                                mediaClass !== "Stream/Input/Video" &&
                                mediaClass !== "Video/Source"
                            ) {
                                continue;
                            }

                            let appName = String(
                                props["application.name"] ||
                                props["node.name"] ||
                                props["node.description"] ||
                                ""
                            );
                            const binary = String(props["application.process.binary"] || "");
                            const lowerApp = appName.toLowerCase();
                            if (IGNORED_APPS.has(lowerApp)) continue;
                            if ((lowerApp === "electron" || lowerApp === "" || lowerApp.includes("wrapper")) && binary) {
                                appName = binary;
                            }
                            const displayName = capitalize(appName);
                            if (!displayName || displayName === "Niri") continue;

                            if (mediaClass === "Stream/Input/Audio") {
                                micSet.add(displayName);
                            } else if (mediaClass === "Stream/Input/Video") {
                                screenSet.add(displayName);
                            } else if (mediaClass === "Video/Source") {
                                camSet.add(displayName);
                            }
                        }
                    }
                } catch (_) {}
            }

            const micList = Array.from(micSet).sort();
            const camList = Array.from(camSet).sort();
            const screenList = Array.from(screenSet).sort();

            this.updateData({
                mic: micList.length > 0,
                camera: camList.length > 0,
                screen: screenList.length > 0,
                mic_apps: micList,
                cam_apps: camList,
                screen_apps: screenList,
                mic_muted: wpOut.includes("MUTED"),
            });
        } catch (_) {
            // Ignore transient errors
        } finally {
            this.isChecking = false;
        }
    }

    private updateData(data: PrivacyData) {
        if (this.mic.get() !== data.mic) this.mic.set(data.mic);
        if (this.camera.get() !== data.camera) this.camera.set(data.camera);
        if (this.screen.get() !== data.screen) this.screen.set(data.screen);

        const nextMicApps = data.mic_apps || [];
        const nextCamApps = data.cam_apps || [];
        const nextScreenApps = data.screen_apps || [];
        if (!arraysEqual(this.micApps.get(), nextMicApps)) this.micApps.set(nextMicApps);
        if (!arraysEqual(this.camApps.get(), nextCamApps)) this.camApps.set(nextCamApps);
        if (!arraysEqual(this.screenApps.get(), nextScreenApps)) this.screenApps.set(nextScreenApps);
        if (this.micMuted.get() !== data.mic_muted) this.micMuted.set(data.mic_muted);

        const anyActive = data.mic || data.camera || data.screen;
        if (this.isAnyActive.get() !== anyActive) this.isAnyActive.set(anyActive);

        const sensor = data.mic || data.camera;
        if (this.sensorActive.get() !== sensor) this.sensorActive.set(sensor);

        let nextSensorTooltip = "";
        if (sensor) {
            const parts: string[] = [];
            if (data.mic) {
                const apps = nextMicApps.length > 0 ? ` (${nextMicApps.join(", ")})` : "";
                parts.push(`󰍬 Mikrofon aktiv${apps}`);
            }
            if (data.camera) {
                const apps = nextCamApps.length > 0 ? ` (${nextCamApps.join(", ")})` : "";
                parts.push(`󰄀 Kamera aktiv${apps}`);
            }
            nextSensorTooltip = parts.join(" • ");
        }
        if (this.sensorTooltip.get() !== nextSensorTooltip) {
            this.sensorTooltip.set(nextSensorTooltip);
        }

        let nextScreenTooltip = "";
        if (data.screen) {
            const apps = nextScreenApps.length > 0 ? ` (${nextScreenApps.join(", ")})` : "";
            nextScreenTooltip = `󰍹 Bildschirmübertragung aktiv${apps}`;
        }
        if (this.screenTooltip.get() !== nextScreenTooltip) {
            this.screenTooltip.set(nextScreenTooltip);
        }
    }

    toggleMicMute() {
        GLib.spawn_command_line_async("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle");
        this.micMuted.set(!this.micMuted.get());
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 200, () => {
            this.poll();
            return GLib.SOURCE_REMOVE;
        });
    }

    killApp(appName: string) {
        if (!appName) return;
        const clean = appName.toLowerCase();
        GLib.spawn_command_line_async(`pkill -i -f "${clean}" || killall -i "${clean}"`);
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
            this.poll();
            return GLib.SOURCE_REMOVE;
        });
    }

    killAllScreenStreams() {
        const apps = this.screenApps.get();
        for (const app of apps) {
            this.killApp(app);
        }
    }

    openPrivacySettings() {
        GLib.spawn_command_line_async("sh -c 'BALONIX_SETTINGS_PAGE=privacy uwsm app -- balonix-settings privacy || uwsm app -- balonix-settings &'");
    }
}

export const privacyService = new PrivacyService();
