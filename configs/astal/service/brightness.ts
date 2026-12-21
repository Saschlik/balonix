import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { osd } from "./osd";
import { SCRIPTS_DIR } from "./paths";

export interface MonitorBrightness {
    display_id: number;
    name: string;
    target: number;
    supported: boolean;
}

class BrightnessService {
    readonly brightness = Variable<number>(80);
    readonly monitorName = Variable<string>("");
    readonly monitors = Variable<Record<string, MonitorBrightness>>({});

    private stateFile = `${GLib.get_user_runtime_dir()}/balonix_brightness.json`;
    private lastReportedVal = -1;
    private fileMonitor: Gio.FileMonitor | null = null;
    private daemonSubprocess: Gio.Subprocess | null = null;

    constructor() {
        this.ensureDaemon();
        this.readState();
        this.startFileMonitor();
    }

    private ensureDaemon() {
        try {
            const runtimeDir = GLib.get_user_runtime_dir();
            const sock = `${runtimeDir}/balonix_brightness.sock`;
            const script = `${SCRIPTS_DIR}/desktop_apps/brightness_daemon.py`;

            const startFallbackDaemon = () => {
                try {
                    // Never unlink an existing socket: the daemon owns an atomic flock
                    // and manages socket replacement itself if stale.
                    if (GLib.file_test(script, GLib.FileTest.EXISTS)) {
                        this.daemonSubprocess = Gio.Subprocess.new(
                            ["python3", script],
                            Gio.SubprocessFlags.NONE
                        );
                    }
                } catch (e) {
                    console.error("[BrightnessService] ensureDaemon spawn error:", e);
                }
            };

            const startDaemonViaSystemdOrFallback = () => {
                try {
                    const unitProc = Gio.Subprocess.new(
                        ["systemctl", "--user", "start", "balonix-brightness-daemon"],
                        Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_SILENCE
                    );
                    unitProc.wait_check_async(null, (proc, res) => {
                        try {
                            proc?.wait_check_finish(res);
                        } catch {
                            startFallbackDaemon();
                        }
                    });
                } catch {
                    startFallbackDaemon();
                }
            };

            if (!GLib.file_test(sock, GLib.FileTest.EXISTS)) {
                startDaemonViaSystemdOrFallback();
                return;
            }

            const client = new Gio.SocketClient();
            client.set_timeout(1);
            const addr = Gio.UnixSocketAddress.new(sock);
            client.connect_async(addr, null, (_c, res) => {
                try {
                    const conn = client.connect_finish(res);
                    conn.get_output_stream().write_all("GET\n", null);
                    const dis = new Gio.DataInputStream({ base_stream: conn.get_input_stream() });
                    const [line] = dis.read_line_utf8(null);
                    conn.close(null);
                    if (!line || line.trim().length === 0) {
                        startDaemonViaSystemdOrFallback();
                    }
                } catch {
                    startDaemonViaSystemdOrFallback();
                }
            });
        } catch (e) {
            console.error("[BrightnessService] ensureDaemon error:", e);
        }
    }

    private readState(notifyOsd = false) {
        try {
            if (!GLib.file_test(this.stateFile, GLib.FileTest.EXISTS)) return;
            const [ok, content] = GLib.file_get_contents(this.stateFile);
            if (!ok || !content) return;

            const text = new TextDecoder().decode(content);
            const data: Record<string, MonitorBrightness> = JSON.parse(text);
            this.monitors.set(data);

            // Use the first monitor reported by the brightness daemon.
            const current = Object.values(data)[0];
            if (current) {
                const target = current.target ?? 80;
                this.brightness.set(target);
                this.monitorName.set(current.name || "");

                if (notifyOsd && target !== this.lastReportedVal) {
                    this.lastReportedVal = target;
                    osd.show({
                        type: "brightness",
                        value: target / 100,
                        label: `${target}%`,
                        icon: "󰃠",
                    });
                }
            }
        } catch (e) {
            console.error("[BrightnessService] Error reading state:", e);
        }
    }

    private startFileMonitor() {
        try {
            const file = Gio.File.new_for_path(this.stateFile);
            this.fileMonitor = file.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this.fileMonitor.connect("changed", (_mon, _file, _other, eventType) => {
                if (eventType === Gio.FileMonitorEvent.CHANGES_DONE_HINT || eventType === Gio.FileMonitorEvent.CHANGED) {
                    this.readState(true);
                }
            });
        } catch (e) {
            console.error("[BrightnessService] Failed to monitor file:", e);
        }
    }

    public setBrightness(connector: string, val: number) {
        const clamped = Math.max(0, Math.min(100, Math.round(val)));
        this.brightness.set(clamped);
        const script = `${SCRIPTS_DIR}/desktop_apps/settings_backend.py`;
        GLib.spawn_command_line_async(`python3 ${script} action display_set_brightness ${connector} ${clamped}`);
    }

    public stepBrightness(delta: number) {
        const script = `${SCRIPTS_DIR}/sliders/ddc_brightness_slider.sh`;
        const sign = delta > 0 ? `+${delta}` : `${delta}`;
        GLib.spawn_command_line_async(`${script} ${sign}`);
    }

    public raise() {
        this.stepBrightness(5);
    }

    public lower() {
        this.stepBrightness(-5);
    }
}

export const brightness = new BrightnessService();
