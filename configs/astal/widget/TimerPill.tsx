import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import { getMonitorMetrics } from "../service/geometry";
import { barState } from "../service/barState";
import { clockState } from "../service/clockState";

export function TimerPill(gdkmonitor: Gdk.Monitor) {
    const { TOP, RIGHT } = Astal.WindowAnchor;
    const metrics = getMonitorMetrics(gdkmonitor);
    const connector = gdkmonitor.connector || "";
    const pillState = barState.getPillState(connector);

    // Exakt links neben der AppsPill (AppsPill liegt bei windowRightMargin..+36px)
    const rightMargin = metrics.windowRightMargin + metrics.navButtonSize + metrics.niriGap;

    return <window
        name={`timer-pill-${connector}`}
        namespace="astal-bar-timer"
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.TOP}
        anchor={TOP | RIGHT}
        margin_top={metrics.pillTopMargin}
        margin_right={rightMargin}
        visible={Variable.derive(
            [clockState.primaryTimer, pillState],
            (timer, state) => {
                if (!timer) return false;
                // Verschwindet automatisch, sobald der App Drawer geoeffnet wird
                if (state === "apps") return false;
                if (metrics.isSmallScreen && (state === "omni" || state === "clock")) {
                    return false;
                }
                return true;
            },
        )()}
    >
        <box
            cssClasses={bind(clockState.primaryTimer).as((t) => {
                const cls = ["pill", "timer-pill"];
                if (t?.status === "ringing") cls.push("ringing");
                else if (t?.status === "paused") cls.push("paused");
                return cls;
            })}
            heightRequest={36}
            valign={Gtk.Align.START}
            tooltipText={bind(clockState.primaryTimer).as((t) => t?.tooltip || "Balonix Uhr öffnen")}
            setup={(self) => {
                self.set_cursor_from_name("pointer");

                const leftClick = new Gtk.GestureClick();
                leftClick.set_button(1);
                leftClick.connect("released", () => {
                    clockState.onPillClicked();
                });
                self.add_controller(leftClick);

                const middleClick = new Gtk.GestureClick();
                middleClick.set_button(2);
                middleClick.connect("released", () => {
                    clockState.togglePrimaryPause();
                });
                self.add_controller(middleClick);
            }}
        >
            <box spacing={6} valign={Gtk.Align.CENTER} halign={Gtk.Align.CENTER}>
                <label
                    label={bind(clockState.primaryTimer).as((t) =>
                        t?.status === "ringing" ? "󰂞" : (t?.status === "paused" ? "󰏤" : "󰔛")
                    )}
                    cssClasses={["timer-pill-icon"]}
                    valign={Gtk.Align.CENTER}
                />
                <label
                    label={bind(clockState.primaryTimer).as((t) => t?.formattedTime || "00:00")}
                    cssClasses={["timer-pill-time"]}
                    valign={Gtk.Align.CENTER}
                />
                <label
                    visible={bind(clockState.primaryTimer).as((t) => Boolean(t && t.extraCount > 0))}
                    label={bind(clockState.primaryTimer).as((t) => t && t.extraCount > 0 ? `+${t.extraCount}` : "")}
                    cssClasses={["timer-pill-badge"]}
                    valign={Gtk.Align.CENTER}
                />
            </box>
        </box>
    </window>;
}
