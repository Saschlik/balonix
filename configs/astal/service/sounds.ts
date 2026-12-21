import Gio from "gi://Gio";
import GLib from "gi://GLib";

export type SoundEvent =
    | "notif"
    | "notif_urgent"
    | "pill_open"
    | "pill_close"
    | "radial_open"
    | "radial_close"
    | "radial_select"
    | "volume_tick"
    | "dnd_on"
    | "dnd_off"
    | "screenshot"
    | "toggle_on"
    | "toggle_off"
    | "balo_done"
    | "error";

class SoundService {
    private socketPath: string;
    private lastPlayed = new Map<string, number>();

    constructor() {
        const runtimeDir = GLib.get_user_runtime_dir() || `/tmp`;
        this.socketPath = `${runtimeDir}/clickclick.sock`;
    }

    private sendLine(line: string) {
        if (!GLib.file_test(this.socketPath, GLib.FileTest.EXISTS)) {
            return;
        }
        try {
            const client = Gio.SocketClient.new();
            const address = Gio.UnixSocketAddress.new(this.socketPath);
            client.connect_async(address, null, (_c, res) => {
                try {
                    const conn = client.connect_finish(res);
                    const out = conn.get_output_stream();
                    const payload = new TextEncoder().encode(`${line}\n`);
                    out.write_bytes_async(new GLib.Bytes(payload), GLib.PRIORITY_DEFAULT, null, (_o, wres) => {
                        try {
                            out.write_bytes_finish(wres);
                        } catch (_) {}
                        try {
                            conn.close(null);
                        } catch (_) {}
                    });
                } catch (_) {
                    // Daemon stopped or socket closed: silent no-op
                }
            });
        } catch (_) {}
    }

    play(event: SoundEvent, volumeScale?: number) {
        const now = Math.round(GLib.get_monotonic_time() / 1000);
        const cooldownMs = event === "volume_tick" ? 40 : 60;
        const prev = this.lastPlayed.get(event) ?? 0;
        if (now - prev < cooldownMs) {
            return;
        }
        this.lastPlayed.set(event, now);

        if (typeof volumeScale === "number" && Number.isFinite(volumeScale)) {
            const clamped = Math.max(0, Math.min(2, volumeScale));
            this.sendLine(`play ${event} ${clamped.toFixed(2)}`);
        } else {
            this.sendLine(`play ${event}`);
        }
    }

    reconnect() {
        this.sendLine("reconnect");
    }
}

export const soundService = new SoundService();
