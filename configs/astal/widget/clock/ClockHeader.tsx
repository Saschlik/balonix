import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Pango from "gi://Pango";
import Tray from "gi://AstalTray?version=0.1";
import { notificationService } from "../../service/notifications";
import { privacyService } from "../../service/privacy";
import { clockState } from "../../service/clockState";
import { HeaderAudioButton } from "../AudioMixer";
import { TrayItemButton } from "../TrayItem";
import type { ClockTab } from "./clockTime";

const trayService = Tray.Tray.get_default();

function createTrayScroller(targetExpandedWidth: number): Gtk.ScrolledWindow {
    const trayMaxWidth = Math.max(120, Math.min(240, Math.round(targetExpandedWidth * 0.42)));
    const trayWheelStep = 44;

    const trayScroller = new Gtk.ScrolledWindow({
        valign: Gtk.Align.CENTER,
        hscrollbar_policy: Gtk.PolicyType.EXTERNAL,
        vscrollbar_policy: Gtk.PolicyType.NEVER,
        max_content_width: trayMaxWidth,
        min_content_width: 0,
        kinetic_scrolling: true,
        propagate_natural_width: true,
        overflow: Gtk.Overflow.HIDDEN,
    });
    trayScroller.add_css_class("header-tray-scroll");
    trayScroller.set_child(
        (<box spacing={4} valign={Gtk.Align.CENTER}>
            {bind(trayService, "items").as((items: Tray.TrayItem[]) => items.map((item: Tray.TrayItem) => (
                <TrayItemButton item={item} />
            )))}
        </box>) as unknown as Gtk.Widget,
    );

    const trayWheel = new Gtk.EventControllerScroll();
    trayWheel.set_flags(Gtk.EventControllerScrollFlags.VERTICAL);
    trayWheel.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
    trayWheel.connect("scroll", (_ctrl: any, _dx: number, dy: number) => {
        const adj = trayScroller.get_hadjustment();
        if (!adj) return false;
        const max = adj.get_upper() - adj.get_page_size();
        if (max <= 0) return false;
        const next = Math.min(max, Math.max(0, adj.get_value() + dy * trayWheelStep));
        if (Math.abs(next - adj.get_value()) < 0.5) return false;
        adj.set_value(next);
        return true;
    });
    trayScroller.add_controller(trayWheel);
    return trayScroller;
}

export interface ClockHeaderProps {
    connector: string;
    fullDate: Variable<string>;
    targetExpandedWidth: number;
    onClose: () => void;
}

export function ClockHeader({ connector, fullDate, targetExpandedWidth, onClose }: ClockHeaderProps) {
    const trayScroller = createTrayScroller(targetExpandedWidth);
    return <box spacing={10} valign={Gtk.Align.CENTER}>
        <label
            label={bind(fullDate)}
            cssClasses={["expanded-header-title"]}
            xalign={0}
            ellipsize={Pango.EllipsizeMode.END}
            setup={(self) => {
                const fitDate = () => {
                    try {
                        const layout = self.create_pango_layout(self.get_label() || "");
                        const [textW] = layout.get_pixel_size();
                        const cap = Math.round(targetExpandedWidth * 0.45);
                        self.set_size_request(Math.min(cap, Math.max(60, textW + 2)), -1);
                    } catch (_) {}
                };
                fitDate();
                fullDate.subscribe(fitDate);
            }}
        />
        <box hexpand={true} />
        <box
            visible={bind(trayService, "items").as((items: Tray.TrayItem[]) => items && items.length > 0)}
            cssClasses={["header-tray-dock"]}
            valign={Gtk.Align.CENTER}
            overflow={Gtk.Overflow.HIDDEN}
        >
            {trayScroller}
        </box>
        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={bind(notificationService.quietPresentation).as((q) =>
                q.reason === "manual"
                    ? ["header-dnd-btn", "active"]
                    : q.active
                        ? ["header-dnd-btn", "auto-quiet"]
                        : ["header-dnd-btn"]
            )}
            tooltipText={bind(notificationService.quietPresentation).as((q) => q.headerTooltip)}
            onClicked={() => notificationService.toggleDnd()}
        >
            <image
                iconName={bind(notificationService.quietPresentation).as((q) => q.iconName)}
                pixelSize={14}
                halign={Gtk.Align.CENTER}
                valign={Gtk.Align.CENTER}
            />
        </button>
        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={["header-clock-app-btn"]}
            tooltipText="Balonix Uhr öffnen (Timer, Fokus, Wecker, Stoppuhr, Weltuhr)"
            onClicked={() => {
                onClose();
                clockState.openClockApp("timer");
            }}
        >
            <image
                iconName="stopwatch-symbolic"
                pixelSize={14}
                halign={Gtk.Align.CENTER}
                valign={Gtk.Align.CENTER}
            />
        </button>
        <HeaderAudioButton connector={connector} />
        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={["close-circle-btn"]}
            onClicked={onClose}
            tooltipText="Schließen (Esc)"
        >
            <label label="✕" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
        </button>
    </box>;
}

export interface ClockTabSwitcherProps {
    currentTab: Variable<ClockTab>;
    notifCount: Variable<number>;
    onSelectTab: (tab: ClockTab) => void;
}

export function ClockTabSwitcher({ currentTab, notifCount, onSelectTab }: ClockTabSwitcherProps) {
    return <box cssClasses={["tab-switcher-bar"]} homogeneous={true} spacing={4}>
        <button
            hexpand={true}
            cssClasses={bind(currentTab).as((t) => t === "notifications" ? ["tab-pill", "tab-pill-active"] : ["tab-pill"])}
            onClicked={() => onSelectTab("notifications")}
        >
            <box spacing={6} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                <label label="󰂚" cssClasses={["tab-icon"]} />
                <label label="Meldungen" />
                <label
                    visible={bind(notifCount).as((c) => c > 0)}
                    label={bind(notifCount).as((c) => String(c))}
                    cssClasses={["badge-tab-notif"]}
                    valign={Gtk.Align.CENTER}
                    xalign={0.5}
                    yalign={0.5}
                />
            </box>
        </button>
        <button
            hexpand={true}
            cssClasses={bind(currentTab).as((t) => t === "calendar" ? ["tab-pill", "tab-pill-active"] : ["tab-pill"])}
            onClicked={() => onSelectTab("calendar")}
        >
            <box spacing={6} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                <label label="󰸗" cssClasses={["tab-icon"]} />
                <label label="Kalender" />
            </box>
        </button>
        <button
            hexpand={true}
            cssClasses={bind(currentTab).as((t) => t === "privacy" ? ["tab-pill", "tab-pill-active"] : ["tab-pill"])}
            onClicked={() => onSelectTab("privacy")}
            tooltipText="Mikrofon, Kamera und Bildschirmfreigabe"
        >
            <box spacing={6} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                <label label="󰒃" cssClasses={["tab-icon"]} />
                <label label="Datenschutz" />
                <box
                    visible={bind(privacyService.isAnyActive)}
                    cssClasses={bind(privacyService.screen).as((s) => s ? ["privacy-dot", "privacy-screen"] : ["privacy-dot", "privacy-sensor"])}
                    valign={Gtk.Align.CENTER}
                />
            </box>
        </button>
    </box>;
}
