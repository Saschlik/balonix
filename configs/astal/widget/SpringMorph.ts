/**
 * SpringMorph — VSync-gekoppelte 2D-Federphysik für Layer-Shell-Pills.
 *
 * Warum statt Adw.SpringAnimation?
 * - Adw.SpringAnimation startet bei `.skip()` mit Geschwindigkeit 0 neu (sichtbarer
 *   Ruckler bei schnellem Doppel-Toggle, Live-Suche oder Nachmessung).
 * - Ein 1D-Progress zwingt Breite und Höhe auf dieselbe Kurve, selbst wenn sich
 *   nur die Höhe ändert oder eine Bewegung in der Luft umgekehrt wird.
 * - Bei `TOP`-zentrierten Layer-Shell-Surfaces erzeugt jeder Wechsel zwischen
 *   gerader und ungerader Breite 1-px-Zittern an linker/rechter Kante.
 *
 * SpringMorph läuft direkt am GTK4-FrameClock (`add_tick_callback` — 144 Hz auf
 * 144-Hz-Monitoren, 60 Hz auf 60-Hz-Monitoren), erhält den Impuls bei jedem
 * Retargeting und rastet zentrierte Breiten symmetrisch auf die Ziel-Parität.
 */

import Gtk from "gi://Gtk";
import GLib from "gi://GLib";

export type SpringProfileName = "expand" | "resize" | "close" | "idle" | "hover";

export interface SpringSpec {
    stiffness: number;
    dampingRatio: number;
    allowOvershoot: boolean;
}

/**
 * BalonixOS Unified Spring Suite — exakt abgestimmt auf Niri (`configs/niri/source/animations.kdl`):
 * - expand: 420 / 0.88 (~1,6 % organischer Überschwinger)
 * - resize: 480 / 0.96 (direkt & ruhig ohne Nachwippen)
 * - close:  540 / 1.00 (kritisch gedämpft, zügig, kein Einschnüren)
 * - idle:   420 / 0.96 (ruhige Breitenwechsel bei Fokus/Uhrzeit)
 * - hover:  520 / 0.92 (schneller, weicher Sektor-Pop & Abklingen)
 */
export const SPRING_PROFILES: Record<SpringProfileName, SpringSpec> = {
    expand: { stiffness: 420, dampingRatio: 0.88, allowOvershoot: true },
    resize: { stiffness: 480, dampingRatio: 0.96, allowOvershoot: false },
    close:  { stiffness: 540, dampingRatio: 1.0,  allowOvershoot: false },
    idle:   { stiffness: 420, dampingRatio: 0.96, allowOvershoot: false },
    hover:  { stiffness: 520, dampingRatio: 0.92, allowOvershoot: false },
};

const PROFILES = SPRING_PROFILES;

export interface ScalarSpringState {
    value: number;
    velocity: number;
    target: number;
    startValue: number;
    profile: SpringSpec;
}

export function createScalarSpring(initial = 0, profileName: SpringProfileName = "expand"): ScalarSpringState {
    return {
        value: initial,
        velocity: 0,
        target: initial,
        startValue: initial,
        profile: SPRING_PROFILES[profileName],
    };
}

export function stepScalarSpring(
    s: ScalarSpringState,
    dt: number,
    posEps = 0.001,
    velEps = 0.008,
): boolean {
    const { stiffness, dampingRatio, allowOvershoot } = s.profile;
    const damping = 2 * dampingRatio * Math.sqrt(stiffness);
    const steps = Math.max(1, Math.ceil(dt / SUBSTEP_DT));
    const hStep = dt / steps;

    for (let i = 0; i < steps; i++) {
        const acc = stiffness * (s.target - s.value) - damping * s.velocity;
        s.velocity += acc * hStep;
        s.value += s.velocity * hStep;
    }

    if (!allowOvershoot) {
        if (s.target >= s.startValue && s.value > s.target) {
            s.value = s.target;
            s.velocity = 0;
        } else if (s.target <= s.startValue && s.value < s.target) {
            s.value = s.target;
            s.velocity = 0;
        }
    }

    if (Math.abs(s.value - s.target) <= posEps && Math.abs(s.velocity) <= velEps) {
        s.value = s.target;
        s.velocity = 0;
        return false;
    }
    return true;
}

export interface MorphHooks {
    onProgress?: (progress: number, curW: number, curH: number) => void;
    onSettled?: () => void;
}

export interface SpringMorphOptions {
    widget: Gtk.Widget;
    initialW: number;
    initialH: number;
    minW?: number;
    minH?: number;
    /** Bei zentrierten Surfaces (TOP-Anchor) Breite auf Ziel-Parität runden, um 1px-Zittern zu vermeiden. */
    symmetricCenter?: boolean;
    apply: (w: number, h: number) => void;
}

const MAX_DT = 1 / 30;
const SUBSTEP_DT = 1 / 240;
const POS_EPS = 0.45;
const VEL_EPS = 8.0;

function snapParity(value: number, targetInt: number): number {
    const rounded = Math.round(value);
    if ((rounded & 1) === (targetInt & 1)) return rounded;
    return value >= rounded ? rounded + 1 : rounded - 1;
}

export class SpringMorphController {
    private readonly widget: Gtk.Widget;
    private readonly applyFn: (w: number, h: number) => void;
    private readonly minW: number;
    private readonly minH: number;
    private readonly symmetricCenter: boolean;

    private curW: number;
    private curH: number;
    private velW = 0;
    private velH = 0;

    private startW: number;
    private startH: number;
    private targetW: number;
    private targetH: number;
    private profile: SpringSpec = PROFILES.expand;

    private tickId: number | null = null;
    private lastFrameTimeUs = 0;
    private generation = 0;
    private lastAppliedW = -1;
    private lastAppliedH = -1;
    private hooks: MorphHooks = {};

    constructor(opts: SpringMorphOptions) {
        this.widget = opts.widget;
        this.applyFn = opts.apply;
        this.minW = opts.minW ?? 36;
        this.minH = opts.minH ?? 36;
        this.symmetricCenter = opts.symmetricCenter ?? false;

        this.curW = opts.initialW;
        this.curH = opts.initialH;
        this.startW = opts.initialW;
        this.startH = opts.initialH;
        this.targetW = opts.initialW;
        this.targetH = opts.initialH;

        this.widget.connect("destroy", () => {
            this.stop();
        });
    }

    get width(): number {
        return this.curW;
    }

    get height(): number {
        return this.curH;
    }

    get currentTargetW(): number {
        return this.targetW;
    }

    get currentTargetH(): number {
        return this.targetH;
    }

    get isRunning(): boolean {
        return this.tickId !== null;
    }

    /** Setzt Größe sofort ohne Animation (z. B. Initialisierung oder Reset im geschlossenen Zustand). */
    snap(w: number, h: number) {
        this.generation++;
        this.stop();
        const rw = Math.max(this.minW, Math.round(w));
        const rh = Math.max(this.minH, Math.round(h));
        this.curW = rw;
        this.curH = rh;
        this.startW = rw;
        this.startH = rh;
        this.targetW = rw;
        this.targetH = rh;
        this.velW = 0;
        this.velH = 0;
        this.hooks = {};
        this.emitSize(rw, rh, true);
    }

    /**
     * Startet oder retargetet den Morph fließend ab der aktuellen Position &
     * Geschwindigkeit — kein Ruckeln, kein Impulsverlust.
     */
    morphTo(
        targetW: number,
        targetH: number,
        profileName: SpringProfileName,
        hooks: MorphHooks = {},
    ) {
        const gen = ++this.generation;
        const nextW = Math.max(this.minW, Math.round(targetW));
        const nextH = Math.max(this.minH, Math.round(targetH));

        // If already animating toward the exact same target, preserve momentum & curves
        if (this.tickId !== null && nextW === this.targetW && nextH === this.targetH) {
            this.profile = PROFILES[profileName];
            this.hooks = hooks;
            return;
        }

        // Keep authoritative outer window dimensions (in GTK4 widget.get_width()/get_height()
        // returns the inner content box minus CSS padding, which would cause a Frame-1 shrink glitch).
        if (this.tickId === null) {
            this.curW = Math.max(this.minW, this.curW);
            this.curH = Math.max(this.minH, this.curH);
            this.velW = 0;
            this.velH = 0;
        }

        this.startW = this.curW;
        this.startH = this.curH;
        this.targetW = nextW;
        this.targetH = nextH;
        this.profile = PROFILES[profileName];
        this.hooks = hooks;

        if (
            !this.widget.get_mapped() ||
            (
                Math.abs(this.curW - nextW) <= POS_EPS &&
                Math.abs(this.curH - nextH) <= POS_EPS &&
                Math.abs(this.velW) <= VEL_EPS &&
                Math.abs(this.velH) <= VEL_EPS
            )
        ) {
            this.curW = nextW;
            this.curH = nextH;
            this.velW = 0;
            this.velH = 0;
            this.stop();
            if (!this.widget.get_mapped() || this.lastAppliedW !== nextW || this.lastAppliedH !== nextH) {
                this.emitSize(nextW, nextH, !this.widget.get_mapped());
            }
            if (gen === this.generation) {
                hooks.onProgress?.(1, nextW, nextH);
                hooks.onSettled?.();
            }
            return;
        }

        if (this.tickId === null) {
            this.lastFrameTimeUs = 0;
            this.tickId = this.widget.add_tick_callback((_w, frameClock) => {
                return this.onTick(frameClock);
            });
            this.widget.queue_draw();
        }
    }

    stop() {
        if (this.tickId !== null) {
            try {
                this.widget.remove_tick_callback(this.tickId);
            } catch (_) {}
            this.tickId = null;
        }
        this.lastFrameTimeUs = 0;
    }

    private emitSize(w: number, h: number, force = false) {
        if (!force && w === this.lastAppliedW && h === this.lastAppliedH) return;
        this.lastAppliedW = w;
        this.lastAppliedH = h;
        this.applyFn(w, h);
    }

    private computeProgress(): number {
        const spanW = Math.abs(this.targetW - this.startW);
        const spanH = Math.abs(this.targetH - this.startH);
        const total = Math.hypot(spanW, spanH);
        if (total < 1) return 1;
        const rem = Math.hypot(this.targetW - this.curW, this.targetH - this.curH);
        return Math.max(0, Math.min(1, 1 - rem / total));
    }

    private onTick(frameClock: any): boolean {
        const nowUs = frameClock ? frameClock.get_frame_time() : 0;
        let dt = 1 / 60;
        if (this.lastFrameTimeUs > 0 && nowUs > this.lastFrameTimeUs) {
            dt = Math.min(MAX_DT, Math.max(1 / 240, (nowUs - this.lastFrameTimeUs) / 1_000_000));
        }
        this.lastFrameTimeUs = nowUs;

        const { stiffness, dampingRatio, allowOvershoot } = this.profile;
        const damping = 2 * dampingRatio * Math.sqrt(stiffness);

        const steps = Math.max(1, Math.ceil(dt / SUBSTEP_DT));
        const hStep = dt / steps;

        for (let i = 0; i < steps; i++) {
            const accW = stiffness * (this.targetW - this.curW) - damping * this.velW;
            const accH = stiffness * (this.targetH - this.curH) - damping * this.velH;
            this.velW += accW * hStep;
            this.velH += accH * hStep;
            this.curW += this.velW * hStep;
            this.curH += this.velH * hStep;
        }

        // Prevent negative overshoot past boundaries (or any overshoot on close/resize)
        if (!allowOvershoot) {
            if (this.targetW >= this.startW && this.curW > this.targetW) {
                this.curW = this.targetW;
                this.velW = 0;
            } else if (this.targetW <= this.startW && this.curW < this.targetW) {
                this.curW = this.targetW;
                this.velW = 0;
            }
            if (this.targetH >= this.startH && this.curH > this.targetH) {
                this.curH = this.targetH;
                this.velH = 0;
            } else if (this.targetH <= this.startH && this.curH < this.targetH) {
                this.curH = this.targetH;
                this.velH = 0;
            }
        }

        const settledW = Math.abs(this.curW - this.targetW) <= POS_EPS && Math.abs(this.velW) <= VEL_EPS;
        const settledH = Math.abs(this.curH - this.targetH) <= POS_EPS && Math.abs(this.velH) <= VEL_EPS;

        const activeGen = this.generation;
        const activeHooks = this.hooks;

        if (settledW && settledH) {
            this.curW = this.targetW;
            this.curH = this.targetH;
            this.velW = 0;
            this.velH = 0;
            this.tickId = null;
            this.lastFrameTimeUs = 0;
            this.emitSize(this.targetW, this.targetH, true);
            if (activeGen === this.generation) {
                activeHooks.onProgress?.(1, this.targetW, this.targetH);
                activeHooks.onSettled?.();
            }
            return GLib.SOURCE_REMOVE;
        }

        const rawW = Math.max(this.minW, this.curW);
        const rawH = Math.max(this.minH, this.curH);
        const renderW = (this.symmetricCenter && Math.abs(this.targetW - rawW) > 2)
            ? Math.max(this.minW, snapParity(rawW, this.targetW))
            : Math.max(this.minW, Math.round(rawW));
        const renderH = Math.max(this.minH, Math.round(rawH));

        this.emitSize(renderW, renderH);

        if (activeGen === this.generation) {
            activeHooks.onProgress?.(this.computeProgress(), renderW, renderH);
        }
        return GLib.SOURCE_CONTINUE;
    }
}
