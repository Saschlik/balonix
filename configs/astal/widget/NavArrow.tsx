import { Astal, Gtk, Gdk } from "astal/gtk4";
import GLib from "gi://GLib";
import { niri, NavState } from "../service/niri";
import { getMonitorMetrics } from "../service/geometry";

/**
 * Navigations-Ecken (Z2/Z3) — zwei Kreise, jeder in seinem eigenen Window.
 *
 * Warum ein Window pro Kreis: Ein Layer-Shell-Window dehnt sich auf die natural
 * size seines Inhalts und zentriert diesen Inhalt. Mit zwei Buttons in einer Box
 * landete der Kreis dadurch 20 px neben dem berechneten Margin. Mit einem Window
 * pro Kreis ist der Margin die tatsaechliche Position.
 *
 * Geometrie (geometry.ts):
 *   step-Kreis  x 60 … 96
 *   jump-Kreis  x 12 … 48
 *   Strut 96, alle Abstaende 12
 *
 * Animation: Beide Kreise blenden identisch ein und aus (Opacity 0 -> 1,
 * ease-out-quint, 200 ms). Die Groesse bleibt FEST bei 36x36.
 *
 * Warum kein Wachsen mehr: Eine Breiten-Animation muss Button, Box und
 * Layer-Window gleichzeitig resizen. Das Layer-Window cacht seine Groesse, und
 * ein Niri-Event waehrend der Animation konnte sie unterbrechen — der Kreis
 * blieb dann als halbtransparenter Rest stehen. Ein Fade hat keinen Layout-
 * Zustand, der haengen bleiben kann.
 *
 * Der jump-Kreis ist an den step-Kreis gekoppelt: Er darf nur existieren, wenn
 * der step-Kreis existiert. Das ist eine Invariante (siehe canJump unten).
 */

const DURATION_MS = 200;

function easeOutQuint(t: number): number {
    return 1 - Math.pow(1 - t, 5);
}

class Tween {
    private tickId: number | null = null;
    private host: Gtk.Widget | null = null;
    private target = 0;
    /** Zuletzt tatsaechlich angewendeter Wert — nie das Ziel. */
    private current = 0;

    constructor(
        private readonly getHost: () => Gtk.Widget | undefined,
        private readonly apply: (value: number) => void,
    ) {}

    /**
     * Animiert VSync-gekoppelt (FrameClock: 144 Hz / 60 Hz) zum Ziel. Laeuft
     * bereits ein Tween auf dasselbe Ziel, ist der Aufruf ein No-op.
     */
    to(target: number, duration: number, ease: (t: number) => number) {
        if (this.tickId !== null && this.target === target) return;
        this.stop();
        this.target = target;
        const from = this.current;
        if (Math.abs(target - from) < 0.01) {
            this.current = target;
            this.apply(target);
            return;
        }
        const host = this.getHost();
        if (!host) {
            this.current = target;
            this.apply(target);
            return;
        }
        // Beim Einblenden Surface zuerst sichtbar machen, damit der FrameClock sofort tickt.
        if (target > 0.01 && from <= 0.01) {
            this.current = 0.02;
            this.apply(0.02);
        } else if (!host.get_visible()) {
            this.current = target;
            this.apply(target);
            return;
        }
        const startVal = this.current;
        const distance = target - startVal;
        let startedAtUs = 0;
        this.host = host;
        this.tickId = host.add_tick_callback((_w, frameClock) => {
            const nowUs = frameClock ? frameClock.get_frame_time() : GLib.get_monotonic_time();
            if (startedAtUs === 0) startedAtUs = nowUs;
            const elapsedMs = (nowUs - startedAtUs) / 1000;
            const progress = Math.min(elapsedMs / duration, 1);
            this.current = progress >= 1 ? target : startVal + distance * ease(progress);
            this.apply(this.current);
            if (progress >= 1) {
                this.tickId = null;
                this.host = null;
                return GLib.SOURCE_REMOVE;
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    stop() {
        if (this.tickId !== null && this.host) {
            try {
                this.host.remove_tick_callback(this.tickId);
            } catch (_) {}
            this.tickId = null;
            this.host = null;
        }
    }

    /** Sofort auf einen Wert setzen — ohne Animation. */
    snap(value: number) {
        this.stop();
        this.current = value;
        this.target = value;
        this.apply(value);
    }
}

function attachScrollWheel(button: Gtk.Button, gdkmonitor: Gdk.Monitor, direction: 1 | -1) {
    const scroll = new Gtk.EventControllerScroll({
        flags: Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.HORIZONTAL,
    });
    scroll.connect("scroll", (ctrl: Gtk.EventControllerScroll, dx: number, dy: number) => {
        const modifierState = ctrl.get_current_event_state();
        const isShift = (modifierState & Gdk.ModifierType.SHIFT_MASK) !== 0;
        if (isShift) {
            if (dy > 0) niri.focusWorkspaceDown(gdkmonitor.connector);
            else if (dy < 0) niri.focusWorkspaceUp(gdkmonitor.connector);
        } else {
            const forward = dy > 0 || dx > 0;
            if (direction === 1) {
                if (forward) niri.focusColumnRight();
                else niri.focusColumnLeft();
            } else {
                if (forward) niri.focusColumnLeft();
                else niri.focusColumnRight();
            }
        }
        return true;
    });
    button.add_controller(scroll);
}

interface NavSpec {
    side: "left" | "right";
    stepGlyph: string;
    jumpGlyph: string;
    stepTip: string;
    jumpTip: string;
    onStep: () => void;
    onJump: () => void;
    canStep: (state: NavState) => boolean;
    /** Kann es weiter als einen Schritt geben? Wird zur Laufzeit an canStep gekoppelt. */
    canJumpFar: (state: NavState) => boolean;
}

function buildNavArrow(gdkmonitor: Gdk.Monitor, spec: NavSpec) {
    const isLeft = spec.side === "left";
    const metrics = getMonitorMetrics(gdkmonitor);
    const nav = niri.getNav(gdkmonitor.connector);

    const buttonSize = metrics.navButtonSize;
    const stepMargin = metrics.navLeftMargin;      // 60 — Kreis 60…96
    const jumpMargin = metrics.navLeftMarginWide;  // 12 — Kreis 12…48

    let stepWindow: Astal.Window;
    let jumpWindow: Astal.Window;
    let stepButton: Gtk.Button;
    let jumpButton: Gtk.Button;

    /** Beide Kreise teilen exakt dieselbe Kurve — nur das Ziel unterscheidet sie. */
    const makeFadeTween = (getButton: () => Gtk.Button, getWindow: () => Astal.Window) =>
        new Tween(getWindow, (value) => {
            const opacity = Math.max(0, Math.min(1, value));
            const visible = opacity > 0.01;
            const button = getButton();
            const win = getWindow();
            if (button) {
                button.set_opacity(opacity);
                if (button.get_visible() !== visible) button.set_visible(visible);
            }
            // Das ganze Surface abschalten, nicht nur den Button: Ein Layer-Shell-
            // Window bleibt sonst mit seinem letzten Frame stehen (dunkler Geist).
            if (win && win.get_visible() !== visible) {
                win.set_visible(visible);
            }
        });

    const stepFade = makeFadeTween(() => stepButton, () => stepWindow);
    const jumpFade = makeFadeTween(() => jumpButton, () => jumpWindow);

    /** Die Kopplung: jump existiert nur, wenn step existiert. */
    const canStep = (state: NavState) => spec.canStep(state);
    const canJump = (state: NavState) => canStep(state) && spec.canJumpFar(state);

    const applyState = (state: NavState) => {
        const step = canStep(state);
        const jump = canJump(state);

        stepButton?.set_can_target(step);
        jumpButton?.set_can_target(jump);


        stepFade.to(step ? 1 : 0, DURATION_MS, easeOutQuint);
        jumpFade.to(jump ? 1 : 0, DURATION_MS, easeOutQuint);
    };

    const makeButton = (
        glyph: string,
        tip: string,
        onClick: () => void,
        register: (self: Gtk.Button) => void,
    ) => (
        <button
            cssClasses={["nav-zone"]}
            onClicked={onClick}
            tooltipText={tip}
            widthRequest={buttonSize}
            heightRequest={buttonSize}
            setup={(self) => {
                register(self);
                self.set_size_request(buttonSize, buttonSize);
                // Start unsichtbar; der erste applyState blendet ein.
                self.set_opacity(0);
                self.set_can_target(false);
                attachScrollWheel(self, gdkmonitor, isLeft ? -1 : 1);
            }}
        >
            {glyph}
        </button>
    );

    const stepElement = makeButton(spec.stepGlyph, spec.stepTip, spec.onStep, (self) => {
        stepButton = self;
    });
    const jumpElement = makeButton(spec.jumpGlyph, spec.jumpTip, spec.onJump, (self) => {
        jumpButton = self;
    });

    const makeWindow = (key: string, margin: number, child: any, setup: (self: Astal.Window) => void) => (isLeft
        ? <window
            name={`nav-${spec.side}-${key}`}
            namespace="astal-bar-nav"
            gdkmonitor={gdkmonitor}
            exclusivity={Astal.Exclusivity.IGNORE}
            layer={Astal.Layer.TOP}
            anchor={Astal.WindowAnchor.TOP | Astal.WindowAnchor.LEFT}
            margin_top={metrics.pillTopMargin}
            margin_left={margin}
            setup={setup}
        >
            <box cssClasses={["nav-pill"]}>{child}</box>
        </window>
        : <window
            name={`nav-${spec.side}-${key}`}
            namespace="astal-bar-nav"
            gdkmonitor={gdkmonitor}
            exclusivity={Astal.Exclusivity.IGNORE}
            layer={Astal.Layer.TOP}
            anchor={Astal.WindowAnchor.TOP | Astal.WindowAnchor.RIGHT}
            margin_top={metrics.pillTopMargin}
            margin_right={margin}
            setup={setup}
        >
            <box cssClasses={["nav-pill"]}>{child}</box>
        </window>);

    return [
        makeWindow("step", stepMargin, stepElement, (self) => {
            stepWindow = self;
            applyState(nav.get());
            nav.subscribe(applyState);
        }),
        makeWindow("jump", jumpMargin, jumpElement, (self) => {
            jumpWindow = self;
            applyState(nav.get());
        }),
    ];
}

export function NavArrowLeft(gdkmonitor: Gdk.Monitor) {
    return buildNavArrow(gdkmonitor, {
        side: "left",
        stepGlyph: "◀",
        jumpGlyph: "◀◀",
        stepTip: "Spalte nach links (Scrollen: Spalte, Shift+Scroll: Workspace)",
        jumpTip: "Ganz nach links (Mod+Home)",
        onStep: () => niri.focusColumnLeft(),
        onJump: () => niri.focusColumnFirst(),
        canStep: (state) => state.canFocusLeft,
        canJumpFar: (state) => state.canFocusFirst,
    });
}

export function NavArrowRight(gdkmonitor: Gdk.Monitor) {
    return buildNavArrow(gdkmonitor, {
        side: "right",
        stepGlyph: "▶",
        jumpGlyph: "▶▶",
        stepTip: "Spalte nach rechts (Scrollen: Spalte, Shift+Scroll: Workspace)",
        jumpTip: "Ganz nach rechts (Mod+End)",
        onStep: () => niri.focusColumnRight(),
        onJump: () => niri.focusColumnLast(),
        canStep: (state) => state.canFocusRight,
        canJumpFar: (state) => state.canFocusLast,
    });
}
