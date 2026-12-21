//! Interaktions-Controller der WindowPill: Tastatur, Mausrad, Klick, Hover.
//! Aus WindowPill.tsx extrahiert (R-01: Datei ≤ 1000 Zeilen) — Verhalten unverändert.

import { Gtk, Gdk } from "astal/gtk4";
import { Variable } from "astal";
import { niri } from "../service/niri";
import GLib from "gi://GLib";
import { scrollOutputWindow } from "./omni/omniHelpers";

/** Zugriff auf den veränderlichen Hover-/Press-Zustand der Pill (Getter/Setter,
 *  damit die Zustandsvariablen in WindowPill.tsx weiterhin an einer Stelle leben). */
export interface PillInteractionDeps {
    self: Gtk.Widget;
    isExpanded: Variable<boolean>;
    hasOutput: Variable<boolean>;
    toggleOmni: () => void;
    getScrolledWindow: () => Gtk.ScrolledWindow | null;
    connector: string;
    cancelHoverTimers: () => void;
    scheduleHoverOpen: () => void;
    scheduleHoverClose: (delayMs: number) => void;
    hasPointerOverPill: () => boolean;
    hoverCloseDelayMs: number;
    getHoverCloseTimer: () => number | null;
    setHoverCloseTimer: (timer: number | null) => void;
    getLastPressInsideMs: () => number;
    setLastPressInsideMs: (ms: number) => void;
    setPointerInside: (inside: boolean) => void;
    setHoverMotion: (controller: Gtk.EventControllerMotion) => void;
}

/** Hängt Key-, Wheel-, Press- und Hover-Controller an das Pill-Fenster. */
export function attachPillInteractionControllers(d: PillInteractionDeps): void {
    const keyCtrl = new Gtk.EventControllerKey();
    keyCtrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    keyCtrl.connect("key-pressed", (_ctrl, keyval) => {
        if (keyval === Gdk.KEY_Escape && d.isExpanded.get()) {
            d.toggleOmni();
            return true;
        }
        if (d.isExpanded.get() && d.hasOutput.get()) {
            const scrolledWindow = d.getScrolledWindow();
            if (keyval === Gdk.KEY_Page_Down) {
                scrollOutputWindow(scrolledWindow, true, true);
                return true;
            }
            if (keyval === Gdk.KEY_Page_Up) {
                scrollOutputWindow(scrolledWindow, false, true);
                return true;
            }
        }
        return false;
    });
    d.self.add_controller(keyCtrl);

    let wheelLocked = false;
    const scroll = new Gtk.EventControllerScroll({
        flags: Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.HORIZONTAL,
    });
    scroll.connect("scroll", (_ctrl, dx, dy) => {
        if (d.isExpanded.get()) return false;
        if (wheelLocked) return true;
        wheelLocked = true;
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 90, () => {
            wheelLocked = false;
            return GLib.SOURCE_REMOVE;
        });
        if (Math.abs(dy) > Math.abs(dx)) {
            if (dy > 0) niri.focusWorkspaceDown(d.connector);
            else if (dy < 0) niri.focusWorkspaceUp(d.connector);
        } else {
            if (dx > 0) niri.focusColumnRight();
            else if (dx < 0) niri.focusColumnLeft();
        }
        return true;
    });
    d.self.add_controller(scroll);
    d.self.connect("destroy", () => {
        d.cancelHoverTimers();
    });

    const pressTracker = new Gtk.GestureClick();
    pressTracker.set_button(0);
    pressTracker.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    pressTracker.connect("pressed", () => {
        d.setLastPressInsideMs(GLib.get_monotonic_time() / 1000);
        d.setPointerInside(true);
        if (d.getHoverCloseTimer() !== null) {
            GLib.source_remove(d.getHoverCloseTimer()!);
            d.setHoverCloseTimer(null);
        }
    });
    pressTracker.connect("released", () => {
        d.setLastPressInsideMs(GLib.get_monotonic_time() / 1000);
    });
    d.self.add_controller(pressTracker);

    const hoverMotion = new Gtk.EventControllerMotion();
    hoverMotion.connect("enter", () => {
        d.setPointerInside(true);
        if (d.getHoverCloseTimer() !== null) {
            GLib.source_remove(d.getHoverCloseTimer()!);
            d.setHoverCloseTimer(null);
        }
        d.scheduleHoverOpen();
    });
    hoverMotion.connect("motion", () => {
        d.setPointerInside(true);
        if (d.getHoverCloseTimer() !== null) {
            GLib.source_remove(d.getHoverCloseTimer()!);
            d.setHoverCloseTimer(null);
        }
        d.scheduleHoverOpen();
    });
    hoverMotion.connect("leave", () => {
        d.setPointerInside(false);
        const nowMs = GLib.get_monotonic_time() / 1000;
        d.scheduleHoverClose(nowMs - d.getLastPressInsideMs() < 350 ? 220 : d.hoverCloseDelayMs);
    });
    hoverMotion.connect("notify::contains-pointer", () => {
        if (!d.hasPointerOverPill()) {
            d.setPointerInside(false);
            const nowMs = GLib.get_monotonic_time() / 1000;
            d.scheduleHoverClose(nowMs - d.getLastPressInsideMs() < 350 ? 220 : d.hoverCloseDelayMs);
        }
    });
    d.self.add_controller(hoverMotion);
    d.setHoverMotion(hoverMotion);
}
