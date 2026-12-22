import { Variable } from "astal";
import { Astal, Gtk, Gdk } from "astal/gtk4";
import GLib from "gi://GLib";
import GObject from "gi://GObject";
import Gsk from "gi://Gsk";
import Graphene from "gi://Graphene";

export type ExpandedPill = "none" | "clock" | "omni" | "apps";

let trayMenuOpenCount = 0;
let lastTrayActionMs = 0;

export function notifyTrayPopoverVisible(visible: boolean) {
    if (visible) {
        trayMenuOpenCount++;
    } else {
        trayMenuOpenCount = Math.max(0, trayMenuOpenCount - 1);
    }
    lastTrayActionMs = GLib.get_monotonic_time() / 1000;
}

export function notifyTrayItemActivated() {
    lastTrayActionMs = GLib.get_monotonic_time() / 1000;
}

export function isTrayInteractionActive(): boolean {
    if (trayMenuOpenCount > 0) return true;
    const nowMs = GLib.get_monotonic_time() / 1000;
    return (nowMs - lastTrayActionMs) < 1500;
}

export function hasVisiblePopover(root: Gtk.Widget | null | undefined): boolean {
    if (!root) return false;
    if (root instanceof Gtk.Popover && root.get_visible()) {
        return true;
    }
    let child = root.get_first_child();
    while (child) {
        if (hasVisiblePopover(child)) return true;
        child = child.get_next_sibling();
    }
    return false;
}

export interface AutoCollapseController {
    onToggle: (expanded: boolean) => void;
}

export function attachPillAutoCollapse(
    win: Astal.Window,
    isExpanded: Variable<boolean>,
    onCollapse: () => void,
    canCollapse?: () => boolean,
): AutoCollapseController {
    let collapseTimer: number | null = null;
    let mouseHasEntered = false;
    let isPointerInside = false;
    let lastPressInsideMs = 0;
    let lastKeyActivityMs = 0;
    let lastMotionX = -1;
    let lastMotionY = -1;

    const cancelTimer = () => {
        if (collapseTimer !== null) {
            GLib.source_remove(collapseTimer);
            collapseTimer = null;
        }
    };

    const markInside = (x?: number, y?: number, isMotion = false) => {
        const nowMs = GLib.get_monotonic_time() / 1000;
        isPointerInside = true;
        cancelTimer();

        if (isMotion && typeof x === "number" && typeof y === "number") {
            const moved = lastMotionX >= 0 ? Math.hypot(x - lastMotionX, y - lastMotionY) : 99;
            lastMotionX = x;
            lastMotionY = y;
            if (isExpanded.get() && (nowMs - lastKeyActivityMs) > 350 && moved > 2) {
                mouseHasEntered = true;
            }
            return;
        }

        if (isExpanded.get() && (nowMs - lastKeyActivityMs) > 350) {
            mouseHasEntered = true;
        }
    };

    // Disarm hover-collapse on keyboard input so synthetic Wayland pointer-leave
    // events (cursor hiding on keystroke or surface re-allocation) never close
    // an active prompt while typing.
    const keyCtrl = new Gtk.EventControllerKey();
    keyCtrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    keyCtrl.connect("key-pressed", (_ctrl, keyval) => {
        if (keyval !== Gdk.KEY_Escape) {
            lastKeyActivityMs = GLib.get_monotonic_time() / 1000;
            cancelTimer();
            mouseHasEntered = false;
            isPointerInside = false;
        }
        return false;
    });
    win.add_controller(keyCtrl);

    // Track any mouse press inside the window in CAPTURE phase so GTK pointer-grab
    // "leave" signals (from buttons, sliders, context menus, or tray popovers)
    // are never mistaken for the pointer leaving the pill.
    const clickCtrl = new Gtk.GestureClick();
    clickCtrl.set_button(0);
    clickCtrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    clickCtrl.connect("pressed", () => {
        lastPressInsideMs = GLib.get_monotonic_time() / 1000;
        markInside();
    });
    clickCtrl.connect("released", () => {
        lastPressInsideMs = GLib.get_monotonic_time() / 1000;
    });
    win.add_controller(clickCtrl);

    const motion = new Gtk.EventControllerMotion();
    motion.connect("enter", (_ctrl, x, y) => markInside(x, y, false));
    motion.connect("motion", (_ctrl, x, y) => markInside(x, y, true));
    motion.connect("leave", () => {
        const nowMs = GLib.get_monotonic_time() / 1000;
        // Ignore synthetic leave events triggered shortly after typing
        if (nowMs - lastKeyActivityMs < 1500) {
            return;
        }
        // Ignore synthetic GTK button-press grab-leave when no popup/popover took focus
        if (
            nowMs - lastPressInsideMs < 350 &&
            !hasVisiblePopover(win) &&
            trayMenuOpenCount === 0
        ) {
            return;
        }
        isPointerInside = false;
        if (!mouseHasEntered || !isExpanded.get()) return;
        if (canCollapse && !canCollapse()) return;

        cancelTimer();
        collapseTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 450, () => {
            if (!isExpanded.get() || isPointerInside) {
                collapseTimer = null;
                return GLib.SOURCE_REMOVE;
            }
            if (
                hasVisiblePopover(win) ||
                isTrayInteractionActive() ||
                (canCollapse && !canCollapse())
            ) {
                return GLib.SOURCE_CONTINUE;
            }
            collapseTimer = null;
            onCollapse();
            return GLib.SOURCE_REMOVE;
        });
    });
    win.add_controller(motion);

    return {
        onToggle(expanded: boolean) {
            cancelTimer();
            mouseHasEntered = expanded && isPointerInside;
        },
    };
}

const shadowWindows = new WeakMap<Astal.Window, Astal.Window>();
const lastAppliedSizes = new WeakMap<object, [number, number]>();

function sizeChanged(target: object, w: number, h: number): boolean {
    const prev = lastAppliedSizes.get(target);
    if (prev && prev[0] === w && prev[1] === h) return false;
    lastAppliedSizes.set(target, [w, h]);
    return true;
}

/**
 * ClipStage — zero-min-size clipping container for morphing pills.
 *
 * Reports 0x0 minimum/natural size to the outer morphing window so the pill can
 * animate smoothly from 36x36 to its expanded target, while keeping its child
 * allocated at the fixed final expanded dimensions. Because the child's width
 * and height stay constant across all frames of the spring, GTK4 skips inner
 * text re-wrapping and grid re-layout and performs pure GPU scissor clipping.
 */
const ClipStageWidget = GObject.registerClass(
    class BalonixClipStage extends Gtk.Widget {
        private _fixedW = 0;
        private _fixedH = 0;
        private _centerX = false;
        private _child: Gtk.Widget | null = null;

        setStageChild(child: Gtk.Widget, fixedW: number, fixedH: number, centerX = false) {
            if (this._child) {
                this._child.unparent();
            }
            this._child = child;
            this._fixedW = Math.max(0, Math.round(fixedW));
            this._fixedH = Math.max(0, Math.round(fixedH));
            this._centerX = centerX;
            this.set_overflow(Gtk.Overflow.HIDDEN);
            this.set_hexpand(true);
            this.set_vexpand(true);
            child.set_parent(this);
        }

        vfunc_measure(): [number, number, number, number] {
            return [0, 0, -1, -1];
        }

        vfunc_size_allocate(width: number, height: number, baseline: number) {
            if (!this._child || !this._child.get_visible()) return;
            const [minW] = this._child.measure(Gtk.Orientation.HORIZONTAL, -1);
            const allocW = Math.max(width, this._fixedW, minW);
            const [minH] = this._child.measure(Gtk.Orientation.VERTICAL, allocW);
            const allocH = Math.max(height, this._fixedH, minH);
            const offsetX = this._centerX ? Math.round((width - allocW) / 2) : 0;
            const transform = offsetX !== 0
                ? new Gsk.Transform().translate(new Graphene.Point({ x: offsetX, y: 0 }))
                : null;
            this._child.allocate(allocW, allocH, baseline, transform);
        }

        vfunc_dispose() {
            if (this._child) {
                this._child.unparent();
                this._child = null;
            }
            super.vfunc_dispose();
        }
    },
);

export function wrapInClipStage(
    child: Gtk.Widget,
    fixedW: number,
    fixedH = 0,
    centerX = false,
): Gtk.Widget {
    const stage = new ClipStageWidget();
    stage.setStageChild(child, fixedW, fixedH, centerX);
    return stage;
}

const pendingRevealTimers = new WeakMap<Gtk.Widget, number>();

function cancelPendingReveal(widget: Gtk.Widget) {
    const id = pendingRevealTimers.get(widget);
    if (id !== undefined) {
        GLib.source_remove(id);
        pendingRevealTimers.delete(widget);
    }
}

/**
 * Blendet vorgemountete Pill-Inhalte per reiner GPU-Opacity ein (ohne
 * visible-Toggle oder Layout-Pass während des Morphs).
 * Setzt `.revealed` erst im Default-Idle-Pass nach dem ersten Paint bei
 * opacity: 0, damit GTK die CSS-Transition nicht überspringt.
 */
export function revealStagedContent(widget: Gtk.Widget | null | undefined) {
    if (!widget) return;
    cancelPendingReveal(widget);
    if (!widget.get_visible()) widget.set_visible(true);
    if (widget.has_css_class("revealed")) return;
    const id = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
        pendingRevealTimers.delete(widget);
        if (widget.get_visible()) {
            widget.add_css_class("revealed");
        }
        return GLib.SOURCE_REMOVE;
    });
    pendingRevealTimers.set(widget, id);
}

export function hideStagedContent(widget: Gtk.Widget | null | undefined, keepVisible = true) {
    if (!widget) return;
    cancelPendingReveal(widget);
    widget.remove_css_class("revealed");
    if (!keepVisible) {
        widget.set_visible(false);
    }
}

/**
 * Registriert ein unsichtbares Schatten-Begleitfenster (ohne Blur, nur Niri-Schatten)
 * für eine Pill, damit die Haupt-Pill niemals ungemappt werden muss und ihr
 * Niri-Blur beim Auf- und Zuklappen flackerfrei stehen bleibt.
 */
export function createPillShadowWindow(
    mainWin: Astal.Window,
    gdkmonitor: Gdk.Monitor,
    anchor: Astal.WindowAnchor,
    marginTop: number,
    marginLeft = 0,
    marginRight = 0,
): Astal.Window {
    const shadowWin = new Astal.Window({
        gdkmonitor,
        namespace: "astal-shadow-pill",
        exclusivity: Astal.Exclusivity.IGNORE,
        layer: Astal.Layer.TOP,
        keymode: Astal.Keymode.NONE,
        anchor,
        margin_top: marginTop,
        margin_left: marginLeft,
        margin_right: marginRight,
        visible: false,
        can_target: false,
    });
    const dummy = new Gtk.Box({ can_target: false });
    shadowWin.set_child(dummy);
    shadowWindows.set(mainWin, shadowWin);
    return shadowWin;
}

export function applyPillSize(
    win: Astal.Window | undefined,
    box: Gtk.Box | undefined,
    w: number,
    h: number,
) {
    if (box && sizeChanged(box, w, h)) {
        box.set_size_request(w, h);
    }
    if (win) {
        if (sizeChanged(win, w, h)) {
            win.set_size_request(w, h);
            win.set_default_size(w, h);
        }
        const shadowWin = shadowWindows.get(win);
        if (shadowWin && shadowWin.get_visible() && sizeChanged(shadowWin, w, h)) {
            shadowWin.set_size_request(w, h);
            shadowWin.set_default_size(w, h);
        }
    }
}

export function beginExpandedShadow(
    win: Astal.Window | undefined,
    _box?: Gtk.Box | undefined,
    _idleNs?: string,
    _expandedNs?: string,
) {
    if (!win) return;
    const shadowWin = shadowWindows.get(win);
    if (shadowWin) {
        const w = win.get_width() || 36;
        const h = win.get_height() || 36;
        shadowWin.set_size_request(w, h);
        shadowWin.set_default_size(w, h);
        shadowWin.set_visible(true);
    }
}

export function fadeOutExpandedShadow(_box: Gtk.Box | undefined) {}

export function endExpandedShadow(
    win: Astal.Window | undefined,
    box?: Gtk.Box | undefined,
    _idleNs?: string,
    _expandedNs?: string,
    _topMargin?: number,
    _setSideMargin?: (expanded: boolean, padX: number) => void,
    w?: number,
    h?: number,
) {
    if (typeof w === "number" && typeof h === "number") {
        applyPillSize(win, box, w, h);
    }
    if (!win) return;
    const shadowWin = shadowWindows.get(win);
    if (shadowWin) {
        shadowWin.set_visible(false);
    }
}

class BarStateManager {
    private stateByConnector = new Map<string, Variable<ExpandedPill>>();
    private closeHandlers = new Map<string, Map<ExpandedPill, () => void>>();

    getPillState(connector: string): Variable<ExpandedPill> {
        let v = this.stateByConnector.get(connector);
        if (!v) {
            v = Variable<ExpandedPill>("none");
            this.stateByConnector.set(connector, v);
        }
        return v;
    }

    registerCloseHandler(connector: string, pill: ExpandedPill, closeFn: () => void) {
        let map = this.closeHandlers.get(connector);
        if (!map) {
            map = new Map<ExpandedPill, () => void>();
            this.closeHandlers.set(connector, map);
        }
        map.set(pill, closeFn);
    }

    requestExpand(connector: string, pill: "clock" | "omni" | "apps"): boolean {
        const state = this.getPillState(connector);
        const current = state.get();

        // If another pill is open, close it first!
        if (current !== "none" && current !== pill) {
            const handlers = this.closeHandlers.get(connector);
            const closeCurrent = handlers?.get(current);
            if (closeCurrent) {
                closeCurrent();
            }
        }

        state.set(pill);
        return true;
    }

    notifyClosed(connector: string, pill: "clock" | "omni" | "apps") {
        const state = this.getPillState(connector);
        if (state.get() === pill) {
            state.set("none");
        }
    }

    closeAll(connector: string) {
        const state = this.getPillState(connector);
        const current = state.get();
        if (current !== "none") {
            const handlers = this.closeHandlers.get(connector);
            handlers?.get(current)?.();
            state.set("none");
        }
    }
}

export const barState = new BarStateManager();
