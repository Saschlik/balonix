import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Pango from "gi://Pango";
import { niri } from "../../service/niri";
import { wrapInClipStage } from "../../service/barState";
import { animateScramble, getMatugenAccentColor } from "../ScrambleText";
import { balonixLogoPath } from "./harnessClient";

const idleLogoRefreshers = new Set<() => void>();

/** Lädt das BalonixOS-Logo in der Window-Pill nach einem Matugen-Theme-Wechsel neu. */
export function refreshIdleLogos(): void {
    for (const refresh of [...idleLogoRefreshers]) {
        try {
            refresh();
        } catch (_) {}
    }
}

export interface IdleBarProps {
    windowState: Variable<any>;
    onTitleLabelReady: (label: Gtk.Label) => void;
    onTitleChanged: (ws: any) => void;
    onControlsBoxReady: (controlsStage: Gtk.Box, controlsHost: Gtk.Box) => void;
}

export function IdleBar({
    windowState,
    onTitleLabelReady,
    onTitleChanged,
    onControlsBoxReady,
}: IdleBarProps) {
    return <box
        name="idle"
        cssClasses={bind(windowState).as((ws) => ws?.hasWindow ? ["idle-has-window"] : [])}
        orientation={Gtk.Orientation.VERTICAL}
        spacing={0}
        valign={Gtk.Align.FILL}
        vexpand={true}
        hexpand={true}
        setup={(self) => {
            self.set_cursor_from_name("pointer");
        }}
    >
        <box
            cssClasses={["idle-title-row"]}
            heightRequest={36}
            valign={Gtk.Align.START}
            vexpand={false}
            hexpand={true}
        >
            <box spacing={8} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} hexpand={true}>
                <image
                    file={bind(windowState).as((ws) => {
                        if (ws?.hasWindow && ws.appIcon && ws.appIcon.length > 0) {
                            return ws.appIcon;
                        }
                        return balonixLogoPath();
                    })}
                    pixelSize={16}
                    valign={Gtk.Align.CENTER}
                    setup={(self) => {
                        const refresh = () => {
                            const ws = windowState.get();
                            if (ws?.hasWindow && ws.appIcon && ws.appIcon.length > 0) return;
                            self.clear();
                            self.set_from_file(balonixLogoPath());
                        };
                        idleLogoRefreshers.add(refresh);
                        self.connect("destroy", () => {
                            idleLogoRefreshers.delete(refresh);
                        });
                    }}
                />
                <label
                    setup={(self) => {
                        onTitleLabelReady(self);
                        let lastTitle = "";
                        const applyTitle = (ws: any) => {
                            const raw = ws?.title;
                            const t = (!ws?.hasWindow || !raw || raw.trim() === "") ? "Balonix" : raw;
                            if (t !== lastTitle) {
                                lastTitle = t;
                                animateScramble(self, t, { scrambleColor: getMatugenAccentColor(), stepMs: 20, lockSpeed: 1.1 });
                            }
                            onTitleChanged(ws);
                        };
                        applyTitle(windowState.get());
                        windowState.subscribe(applyTitle);
                    }}
                    cssClasses={["window-title"]}
                    valign={Gtk.Align.CENTER}
                    xalign={0}
                    ellipsize={Pango.EllipsizeMode.END}
                />
            </box>
        </box>

        <box
            cssClasses={["idle-controls-host"]}
            vexpand={true}
            hexpand={true}
            overflow={Gtk.Overflow.HIDDEN}
            setup={(host) => {
                const controlsStage = (
                    <box
                        cssClasses={["idle-controls-stage"]}
                        hexpand={true}
                        heightRequest={36}
                        valign={Gtk.Align.START}
                        visible={bind(windowState).as((ws) => Boolean(ws?.hasWindow))}
                    >
                        <box
                            cssClasses={["idle-controls-row"]}
                            homogeneous={true}
                            halign={Gtk.Align.CENTER}
                            valign={Gtk.Align.CENTER}
                            spacing={6}
                        >
                            <button
                                hexpand={true}
                                cssClasses={["btn-ctrl", "btn-ctrl-arrow"]}
                                onClicked={() => niri.moveColumnLeft(windowState.get().windowId)}
                                tooltipText="Spalte nach links verschieben"
                            >
                                <label label="◀" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                            </button>
                            <button
                                hexpand={true}
                                cssClasses={["btn-ctrl", "btn-ctrl-arrow"]}
                                onClicked={() => niri.moveColumnRight(windowState.get().windowId)}
                                tooltipText="Spalte nach rechts verschieben"
                            >
                                <label label="▶" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                            </button>
                            <button
                                hexpand={true}
                                cssClasses={bind(windowState).as((ws) => ws?.isFloating
                                    ? ["btn-ctrl", "btn-ctrl-icon", "btn-ctrl-active"]
                                    : ["btn-ctrl", "btn-ctrl-icon"])}
                                onClicked={() => niri.toggleFloating(windowState.get().windowId)}
                                tooltipText={bind(windowState).as((ws) => ws?.isFloating ? "Zurück ins Tiling" : "Als schwebendes Fenster (Floating)")}
                            >
                                <label label={bind(windowState).as((ws) => ws?.isFloating ? "󰖴" : "󰖲")} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                            </button>
                            <button
                                hexpand={true}
                                cssClasses={["btn-ctrl", "btn-ctrl-icon"]}
                                onClicked={() => niri.toggleOverview(windowState.get().windowId)}
                                tooltipText="Niri Übersicht"
                            >
                                <label label="󰕰" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                            </button>
                            <button
                                hexpand={true}
                                cssClasses={["btn-ctrl", "btn-close"]}
                                onClicked={() => niri.closeWindow(windowState.get().windowId)}
                                tooltipText="Fenster schließen"
                            >
                                <label label="✕" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                            </button>
                        </box>
                    </box>
                ) as unknown as Gtk.Box;

                host.set_can_target(false);
                controlsStage.set_can_target(false);
                onControlsBoxReady(controlsStage, host);
                host.append(wrapInClipStage(controlsStage as unknown as Gtk.Widget, 0, 0, true));
            }}
        />
    </box>;
}
