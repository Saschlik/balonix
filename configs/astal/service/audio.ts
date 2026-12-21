import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Wp from "gi://AstalWp";
import { osd } from "./osd";
import { soundService } from "./sounds";

interface VolumeTruth {
    volume: number;
    muted: boolean;
}

interface SinkSnapshot extends VolumeTruth {
    id: number;
    desc: string;
}

/**
 * AudioService — single source of truth for the speaker state used by the OSD
 * and the audio mixer.
 *
 * Two hard lessons about AstalWp 0.1 (read in lib/wireplumber/src/*.c):
 *
 * 1) `WpAudio:default-speaker` is NOT a pointer that moves when the default sink
 *    changes. The library creates exactly ONE implicit endpoint once
 *    (`astal_wp_endpoint_new_default`) and re-binds that same object internally,
 *    so `notify::default-speaker` NEVER fires. Real switch events are
 *    `notify::is-default` on the endpoints plus `speaker-added`/`speaker-removed`.
 *    Also `astal_wp_endpoint_default_changed_as_default()` silently gives up
 *    ("Default node id %u not resolvable") when WirePlumber's default node is not
 *    registered yet — the normal case for Bluetooth reconnect — and never
 *    retries. The proxy then keeps a stale node and its `notify::volume` goes
 *    silent: no OSD at all, until the shell restarts.
 *
 * 2) The endpoint's cached `volume`/`mute` can silently disagree with PipeWire
 *    (observed on the Bluetooth sink: cache 0.20 while the node was at 0.25) and
 *    no notification is emitted for such a drift.
 *
 * Therefore: AstalWp is only the *object* and the *event source*, while
 * `wpctl`/WirePlumber is the authority for values (it is what the volume keys
 * and @DEFAULT_AUDIO_SINK@ change). Values are re-read at display time and
 * reconciled in a slow background pass, so a stale cache can never freeze the
 * OSD again.
 */
class AudioService {
    readonly volume = Variable<number>(0.35);
    readonly muted = Variable<boolean>(false);
    readonly speakerDesc = Variable<string>("Standard");
    readonly speakers = Variable<any[]>([]);
    readonly defaultSpeaker = Variable<any | null>(null);
    readonly streams = Variable<any[]>([]);

    private speaker: any = null;
    private hookedObject: any = null;
    private hookedId = -1;
    private watchedIds = new Set<number>();
    private wp: any = null;

    // OSD bookkeeping: NaN = "no baseline yet, show the next change".
    private lastShownVol = NaN;
    private lastShownMuted: boolean | null = null;
    // Device switches make AstalWp emit stray notifies (node re-binding). Those
    // must update the variables but must not pop the OSD.
    private osdSuppressUntil = 0;
    private resyncTimers: number[] = [];

    // Debounced async wpctl verification: volume/mute updates render at 0 ms
    // from AstalWp, then verify against wpctl asynchronously without stalling GTK.
    private resyncGen = 0;
    private truthCheckTimer: number | null = null;

    constructor() {
        this.initWp();
    }

    private initWp() {
        try {
            this.wp = Wp.Wp.get_default();
            if (!this.wp || !this.wp.audio) throw new Error("AstalWp audio not available");
            const audio = this.wp.audio;

            this.syncDevicesAndStreams();
            for (const spk of audio.speakers ?? []) this.watchEndpoint(spk);
            this.resync("init");
            this.startReconcile();

            // A brand-new endpoint needs a moment before it carries the default
            // flag, so re-resolve a few times after every device event instead of
            // trusting a single signal.
            audio.connect("speaker-added", (_a: any, spk: any) => {
                this.watchEndpoint(spk);
                this.syncDevicesAndStreams();
                this.scheduleResync("speaker-added");
            });
            audio.connect("speaker-removed", () => {
                this.syncDevicesAndStreams();
                this.scheduleResync("speaker-removed");
            });
            audio.connect("stream-added", () => this.syncDevicesAndStreams());
            audio.connect("stream-removed", () => this.syncDevicesAndStreams());

            // WirePlumber is usually not ready for the very first resync.
            this.scheduleResync("startup");
        } catch (e) {
            console.error("[AudioService] Failed to init AstalWp, using wpctl fallback:", e);
            this.syncFromWpctl();
            this.startReconcile();
        }
    }

    /** Every endpoint is observed for default-flag changes: that IS the switch event. */
    private watchEndpoint(spk: any) {
        if (!spk) return;
        const id = typeof spk.id === "number" ? spk.id : -1;
        if (this.watchedIds.has(id)) return;
        this.watchedIds.add(id);
        spk.connect("notify::is-default", () => {
            if (spk.is_default) this.scheduleResync(`is-default:${id}`);
        });
    }

    /** Bounded resync burst — covers nodes that are registered a moment later. */
    private scheduleResync(reason: string) {
        for (const t of this.resyncTimers) {
            try { GLib.source_remove(t); } catch (_) {}
        }
        this.resyncTimers = [];
        this.resync(reason);
        for (const delay of [350, 1200]) {
            const t = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delay, () => {
                this.resyncTimers = this.resyncTimers.filter((x) => x !== t);
                this.resync(`${reason}+${delay}ms`);
                return GLib.SOURCE_REMOVE;
            });
            this.resyncTimers.push(t);
        }
    }

    /** Resolve the real default sink (wpctl = what the volume keys target) asynchronously. */
    private resync(reason: string) {
        const audio = this.wp?.audio;
        if (!audio) {
            this.syncFromWpctl();
            return;
        }

        const gen = ++this.resyncGen;
        this.osdSuppressUntil = Math.max(this.osdSuppressUntil, this.now() + 350);

        const list: any[] = audio.speakers ? [...audio.speakers] : [];
        this.speakers.set(list);
        for (const spk of list) this.watchEndpoint(spk);

        this.queryDefaultSinkAsync((snap) => {
            if (gen !== this.resyncGen) return;
            const curAudio = this.wp?.audio;
            if (!curAudio) return;

            const curList: any[] = curAudio.speakers ? [...curAudio.speakers] : [];
            this.speakers.set(curList);
            for (const spk of curList) this.watchEndpoint(spk);

            let target: any = null;
            if (snap) target = curList.find((s: any) => s.id === snap.id) ?? null;
            if (!target) target = curList.find((s: any) => s.is_default) ?? null;
            if (!target) target = curAudio.defaultSpeaker ?? null;

            if (target) this.hookSpeaker(target);

            // An unbound placeholder endpoint reports id 0 / volume 0 — never let that
            // reach the UI. Whenever wpctl knows a real default sink, its numbers win.
            const targetValid = !!target && typeof target.id === "number" && target.id > 0;
            const useSnap = !!snap && (!targetValid || snap.id === target.id);

            const vol = useSnap
                ? snap!.volume
                : target
                    ? Math.max(0, Math.min(1.5, target.volume))
                    : this.volume.get();
            const mut = useSnap ? snap!.muted : target ? !!target.mute : this.muted.get();
            const desc = (target && target.description) || snap?.desc || "Standard";

            this.volume.set(vol);
            this.muted.set(mut);
            this.speakerDesc.set(desc);
            this.defaultSpeaker.set(target ?? null);

            // New device, new baseline: the very next change must show up no matter
            // how close its value is to what was displayed before the switch.
            this.resetOsdBaseline();
            this.osdSuppressUntil = this.now() + 350;
            if (reason !== "init") {
                soundService.reconnect();
            }

            console.log(
                `[AudioService] resync(${reason}) -> ${desc} id=${target?.id ?? "?"} ` +
                `vol=${vol.toFixed(2)}${mut ? " muted" : ""} src=${useSnap ? "wpctl" : "astal"}`
            );
        });
    }

    private hookSpeaker(target: any) {
        const sameObject = this.hookedObject === target;
        this.speaker = target;
        this.hookedObject = target;
        this.hookedId = typeof target.id === "number" ? target.id : -1;
        if (sameObject) return;

        target.connect("notify::volume", () => this.updateFromSpeaker(true));
        target.connect("notify::mute", () => this.updateFromSpeaker(true));
        target.connect("notify::description", () => {
            if (this.speaker === target) this.speakerDesc.set(target.description || "Standard");
        });
        target.connect("notify::is-default", () => {
            if (this.speaker === target && !target.is_default) this.scheduleResync("lost-default");
        });
    }

    private now(): number {
        return Math.round(GLib.get_monotonic_time() / 1000);
    }

    private resetOsdBaseline() {
        this.lastShownVol = NaN;
        this.lastShownMuted = null;
    }

    private updateFromSpeaker(notifyOsd = false) {
        const spk = this.speaker;
        if (!spk) return;

        const vol = Math.max(0, Math.min(1.5, spk.volume));
        const mut = !!spk.mute;
        const desc = spk.description || "Standard";

        this.volume.set(vol);
        this.muted.set(mut);
        this.speakerDesc.set(desc);
        this.defaultSpeaker.set(spk);

        if (!notifyOsd) return;
        if (this.now() < this.osdSuppressUntil) return;
        this.showOsdIfChanged(vol, mut);
        this.scheduleTruthCheck();
    }

    /** Trailing async check against WirePlumber so OSD stays 0 ms instant while drift is corrected. */
    private scheduleTruthCheck() {
        if (this.truthCheckTimer !== null) {
            GLib.source_remove(this.truthCheckTimer);
            this.truthCheckTimer = null;
        }
        this.truthCheckTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT_IDLE, 75, () => {
            this.truthCheckTimer = null;
            this.queryVolumeAsync((truth) => {
                if (!truth) return;
                const volDrift = Math.abs(truth.volume - this.volume.get()) > 0.005;
                const mutDrift = truth.muted !== this.muted.get();
                if (!volDrift && !mutDrift) return;
                this.volume.set(truth.volume);
                this.muted.set(truth.muted);
                if (this.now() >= this.osdSuppressUntil) {
                    this.showOsdIfChanged(truth.volume, truth.muted, true);
                }
            });
            return GLib.SOURCE_REMOVE;
        });
    }

    /**
     * Dedupe on the *displayed* value, not on a global "last reported" number:
     * - mute-only changes show the OSD (the old code compared after already
     *   writing this.muted, so that comparison was always false),
     * - a switch resets the baseline, so the first step after a device change is
     *   never swallowed.
     */
    private showOsdIfChanged(vol: number, mut: boolean, silent = false) {
        const prevVol = this.lastShownVol;
        const volChanged = Number.isNaN(prevVol) || Math.abs(vol - prevVol) > 0.005;
        const mutChanged = this.lastShownMuted !== null && mut !== this.lastShownMuted;
        if (!volChanged && !mutChanged) return;

        this.lastShownVol = vol;
        this.lastShownMuted = mut;

        if (!silent) {
            if (!mut && volChanged && !Number.isNaN(prevVol)) {
                soundService.play("volume_tick", 0.75);
            } else if (mutChanged && !mut) {
                soundService.play("toggle_on", 0.8);
            }
        }

        const pct = Math.round(vol * 100);
        const icon = mut ? "󰝟" : (vol > 0.5 ? "󰕾" : "󰖀");
        osd.show({
            type: "volume",
            value: Math.min(1.0, vol),
            label: `${pct}%`,
            icon: icon,
            muted: mut,
        });
    }

    private queryVolume(): VolumeTruth | null {
        try {
            const [ok, out] = GLib.spawn_command_line_sync("wpctl get-volume @DEFAULT_AUDIO_SINK@");
            if (!ok || !out) return null;
            const txt = new TextDecoder().decode(out).trim();
            const match = txt.match(/Volume:\s+([\d.]+)(\s+\[MUTED\])?/);
            if (!match) return null;
            return { volume: parseFloat(match[1]), muted: !!match[2] };
        } catch (_) {
            return null;
        }
    }

    private queryDefaultSink(): SinkSnapshot | null {
        const truth = this.queryVolume();
        if (!truth) return null;
        try {
            let id = -1;
            let desc = "";
            const [ok, out] = GLib.spawn_command_line_sync("wpctl inspect @DEFAULT_AUDIO_SINK@");
            if (ok && out) {
                const itxt = new TextDecoder().decode(out);
                const idMatch = itxt.match(/^\s*id\s+(\d+),/m);
                if (idMatch) id = parseInt(idMatch[1], 10);
                const descMatch = itxt.match(/^\s*\*?\s*node\.description\s*=\s*"([^"]*)"/m);
                if (descMatch) desc = descMatch[1];
            }
            if (id < 0) return null;
            return { id, desc, volume: truth.volume, muted: truth.muted };
        } catch (_) {
            return null;
        }
    }

    private runSubprocessAsync(argv: string[]): Promise<string> {
        return new Promise((resolve) => {
            try {
                const proc = Gio.Subprocess.new(
                    argv,
                    Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
                );
                proc.communicate_utf8_async(null, null, (_p, res) => {
                    try {
                        const [, out] = proc.communicate_utf8_finish(res);
                        resolve(out || "");
                    } catch (_) {
                        resolve("");
                    }
                });
            } catch (_) {
                resolve("");
            }
        });
    }

    private queryDefaultSinkAsync(cb: (snap: SinkSnapshot | null) => void) {
        Promise.all([
            this.runSubprocessAsync(["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"]),
            this.runSubprocessAsync(["wpctl", "inspect", "@DEFAULT_AUDIO_SINK@"]),
        ]).then(([volOut, inspectOut]) => {
            try {
                const match = volOut.trim().match(/Volume:\s+([\d.]+)(\s+\[MUTED\])?/);
                if (!match) {
                    cb(null);
                    return;
                }
                const volume = parseFloat(match[1]);
                const muted = !!match[2];
                let id = -1;
                let desc = "";
                if (inspectOut) {
                    const idMatch = inspectOut.match(/^\s*id\s+(\d+),/m);
                    if (idMatch) id = parseInt(idMatch[1], 10);
                    const descMatch = inspectOut.match(/^\s*\*?\s*node\.description\s*=\s*"([^"]*)"/m);
                    if (descMatch) desc = descMatch[1];
                }
                if (id < 0) {
                    cb(null);
                    return;
                }
                cb({ id, desc, volume, muted });
            } catch (_) {
                cb(null);
            }
        }).catch(() => cb(null));
    }

    private queryVolumeAsync(cb: (truth: VolumeTruth | null) => void) {
        try {
            const proc = Gio.Subprocess.new(
                ["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE
            );
            proc.communicate_utf8_async(null, null, (_p, res) => {
                try {
                    const [, out] = proc.communicate_utf8_finish(res);
                    if (!out) {
                        cb(null);
                        return;
                    }
                    const match = out.trim().match(/Volume:\s+([\d.]+)(\s+\[MUTED\])?/);
                    cb(match ? { volume: parseFloat(match[1]), muted: !!match[2] } : null);
                } catch (_) {
                    cb(null);
                }
            });
        } catch (_) {
            cb(null);
        }
    }

    /**
     * Slow reconciliation pass. AstalWp can hold a volume that PipeWire no longer
     * has (Bluetooth absolute volume, WirePlumber restoring per-device state) and
     * emits no notification for that drift. One async wpctl read every ~20 s
     * keeps the mixer honest without blocking the GTK main thread or animations.
     */
    private startReconcile() {
        GLib.timeout_add_seconds(GLib.PRIORITY_LOW, 20, () => {
            try {
                this.reconcile();
            } catch (_) {}
            return GLib.SOURCE_CONTINUE;
        });
    }

    private reconcile() {
        this.queryVolumeAsync((truth) => {
            if (!truth) return;
            const drift = Math.abs(truth.volume - this.volume.get());
            const muteDrift = truth.muted !== this.muted.get();
            if (drift <= 0.01 && !muteDrift) return;
            console.log(
                `[AudioService] reconcile: anzeige=${this.volume.get().toFixed(2)} ` +
                `wpctl=${truth.volume.toFixed(2)} mute=${truth.muted}`
            );
            this.volume.set(truth.volume);
            this.muted.set(truth.muted);
            // Whatever the user does next must be visible, even if it lands on the
            // value we just corrected to.
            this.resetOsdBaseline();
        });
    }

    /** Kept for callers that only want a cheap value refresh (non-blocking). */
    public syncFromWpctl() {
        this.queryDefaultSinkAsync((snap) => {
            if (!snap) return;
            this.volume.set(snap.volume);
            this.muted.set(snap.muted);
            if (snap.desc) this.speakerDesc.set(snap.desc);
        });
    }

    /** Public: force a re-resolve (used by the IPC debug command). */
    public resyncNow(reason = "manual") {
        this.scheduleResync(reason);
    }

    public debugState() {
        const snap = this.queryDefaultSink();
        return JSON.stringify({
            speaker: this.speaker?.description ?? null,
            speakerId: this.speaker?.id ?? null,
            hookedId: this.hookedId,
            volume: Number(this.volume.get().toFixed(3)),
            muted: this.muted.get(),
            wpctlDefaultId: snap?.id ?? null,
            wpctlVolume: snap ? Number(snap.volume.toFixed(3)) : null,
            wpctlMuted: snap?.muted ?? null,
            drift: snap ? Number((snap.volume - this.volume.get()).toFixed(3)) : null,
            baselineReset: Number.isNaN(this.lastShownVol),
            osdSuppressedMs: Math.max(0, this.osdSuppressUntil - this.now()),
            speakers: this.speakers.get().map((s: any) => ({
                id: s.id,
                desc: s.description,
                default: s.is_default,
                vol: Number((s.volume ?? 0).toFixed(3)),
            })),
        });
    }

    public setVolume(val: number) {
        const clamped = Math.max(0, Math.min(1.5, val));
        if (this.speaker) {
            this.speaker.volume = clamped;
        } else {
            GLib.spawn_command_line_async(`wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ ${clamped.toFixed(2)}`);
            this.syncFromWpctl();
        }
    }

    public raise(delta = 0.05) {
        if (this.speaker) {
            this.setVolume(this.speaker.volume + delta);
        } else {
            GLib.spawn_command_line_async("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+");
            this.syncFromWpctl();
        }
    }

    public lower(delta = 0.05) {
        if (this.speaker) {
            this.setVolume(this.speaker.volume - delta);
        } else {
            GLib.spawn_command_line_async("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-");
            this.syncFromWpctl();
        }
    }

    public toggleMute() {
        if (this.speaker) {
            this.speaker.mute = !this.speaker.mute;
        } else {
            GLib.spawn_command_line_async("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle");
            this.syncFromWpctl();
        }
    }

    public setDefaultSpeaker(endpoint: any) {
        if (endpoint && typeof endpoint.set_is_default === "function") {
            endpoint.set_is_default(true);
        } else if (endpoint && endpoint.id) {
            GLib.spawn_command_line_async(`wpctl set-default ${endpoint.id}`);
        }
        // The switch is asynchronous in WirePlumber — re-resolve with a bounded
        // burst so we bind to the new node no matter how late it appears.
        this.scheduleResync("set-default");
    }

    public setStreamVolume(stream: any, val: number) {
        const clamped = Math.max(0, Math.min(1.5, val));
        if (stream && typeof stream.set_volume === "function") {
            stream.set_volume(clamped);
        } else if (stream && stream.id) {
            GLib.spawn_command_line_async(`wpctl set-volume ${stream.id} ${clamped.toFixed(2)}`);
        }
    }

    public toggleStreamMute(stream: any) {
        if (stream && typeof stream.set_mute === "function") {
            stream.set_mute(!stream.mute);
        } else if (stream && stream.id) {
            GLib.spawn_command_line_async(`wpctl set-mute ${stream.id} toggle`);
        }
    }

    private syncDevicesAndStreams() {
        const audio = this.wp?.audio;
        if (!audio) return;
        this.speakers.set(audio.speakers ? [...audio.speakers] : []);
        this.streams.set(audio.streams ? [...audio.streams] : []);
    }

    public openAudioSettings() {
        GLib.spawn_command_line_async("sh -c 'balonix-settings audio || pwvucontrol'");
    }
}

export const audio = new AudioService();
