import { Gtk } from "astal/gtk4";
import { bind } from "astal";
import Pango from "gi://Pango";
import { privacyService } from "../service/privacy";

function getAppIcon(appName: string): string {
    if (!appName) return "󰘳";
    const n = appName.toLowerCase();
    if (n.includes("discord") || n.includes("vesktop")) return "󰙯";
    if (n.includes("firefox") || n.includes("zen")) return "󰈹";
    if (n.includes("chrome") || n.includes("chromium") || n.includes("brave")) return "󰊯";
    if (n.includes("obs")) return "󰕧";
    if (n.includes("telegram")) return "󰏲";
    if (n.includes("spotify")) return "󰓇";
    if (n.includes("steam")) return "󰓓";
    if (n.includes("zoom") || n.includes("teams") || n.includes("meet")) return "󰍬";
    return "󰘳";
}

function AppUsageRow({ app, danger = false }: { app: string; danger?: boolean }) {
    return (
        <centerbox cssClasses={["privacy-app-row"]}>
            <box spacing={10} valign={Gtk.Align.CENTER}>
                <label label={getAppIcon(app)} cssClasses={["privacy-app-icon"]} valign={Gtk.Align.CENTER} />
                <label
                    label={app}
                    cssClasses={["privacy-app-name"]}
                    halign={Gtk.Align.START}
                    ellipsize={Pango.EllipsizeMode.END}
                />
            </box>
            <box />
            <button
                cssClasses={danger ? ["privacy-kill-btn", "danger"] : ["privacy-kill-btn"]}
                tooltipText={danger ? `Aufnahme von ${app} beenden` : `${app} beenden`}
                onClicked={() => privacyService.killApp(app)}
            >
                <label label={danger ? "Stoppen" : "Beenden"} />
            </button>
        </centerbox>
    );
}

export function PrivacyCenterCard() {
    return <box
        cssClasses={["privacy-center-root"]}
        orientation={Gtk.Orientation.VERTICAL}
        spacing={10}
        vexpand={true}
        visible={bind(privacyService.isAnyActive)}
    >
        {/* Schlichter Subheader direkt auf dem Popup (kein verschachtelter Außenkasten) */}
        <centerbox cssClasses={["privacy-subheader"]}>
            <label
                label="Aktive Zugriffe"
                cssClasses={["notif-section-title"]}
                halign={Gtk.Align.START}
                valign={Gtk.Align.CENTER}
            />
            <box />
            <button
                cssClasses={["privacy-settings-link"]}
                tooltipText="Datenschutz-Einstellungen öffnen"
                onClicked={() => privacyService.openPrivacySettings()}
            >
                <label label="Einstellungen 󰅂" />
            </button>
        </centerbox>

        {/* Scrollbare Liste einzelner Sensor-Karten (max. 1 Flächenebene) */}
        <Gtk.ScrolledWindow
            vexpand={true}
            overflow={Gtk.Overflow.HIDDEN}
            hscrollbarPolicy={Gtk.PolicyType.NEVER}
            vscrollbarPolicy={Gtk.PolicyType.AUTOMATIC}
        >
            <box orientation={Gtk.Orientation.VERTICAL} spacing={8}>
                {/* 1. MIKROFON */}
                <box
                    orientation={Gtk.Orientation.VERTICAL}
                    spacing={4}
                    visible={bind(privacyService.mic)}
                    cssClasses={["privacy-sensor-card"]}
                >
                    <centerbox cssClasses={["privacy-sensor-header"]}>
                        <box spacing={10} valign={Gtk.Align.CENTER}>
                            <label label="󰍬" cssClasses={["privacy-sensor-icon"]} valign={Gtk.Align.CENTER} />
                            <label label="Mikrofon" cssClasses={["privacy-section-label"]} valign={Gtk.Align.CENTER} />
                        </box>
                        <box />
                        <button
                            cssClasses={bind(privacyService.micMuted).as(m => m ? ["privacy-action-btn", "muted"] : ["privacy-action-btn"])}
                            onClicked={() => privacyService.toggleMicMute()}
                            tooltipText={bind(privacyService.micMuted).as(m => m ? "Stummschaltung aufheben" : "Mikrofon stummschalten")}
                        >
                            <label label={bind(privacyService.micMuted).as(m => m ? "󰝟 Stumm" : "󰍬 Stummschalten")} />
                        </button>
                    </centerbox>
                    <box
                        orientation={Gtk.Orientation.VERTICAL}
                        spacing={2}
                        cssClasses={["privacy-app-list"]}
                        visible={bind(privacyService.micApps).as((apps) => apps.length > 0)}
                    >
                        {bind(privacyService.micApps).as((apps) => apps.map((app) => (
                            <AppUsageRow app={app} />
                        )))}
                    </box>
                </box>

                {/* 2. KAMERA */}
                <box
                    orientation={Gtk.Orientation.VERTICAL}
                    spacing={4}
                    visible={bind(privacyService.camera)}
                    cssClasses={["privacy-sensor-card"]}
                >
                    <box spacing={10} valign={Gtk.Align.CENTER} cssClasses={["privacy-sensor-header"]}>
                        <label label="󰄀" cssClasses={["privacy-sensor-icon"]} valign={Gtk.Align.CENTER} />
                        <label label="Kamera" cssClasses={["privacy-section-label"]} valign={Gtk.Align.CENTER} />
                    </box>
                    <box
                        orientation={Gtk.Orientation.VERTICAL}
                        spacing={2}
                        cssClasses={["privacy-app-list"]}
                        visible={bind(privacyService.camApps).as((apps) => apps.length > 0)}
                    >
                        {bind(privacyService.camApps).as((apps) => apps.map((app) => (
                            <AppUsageRow app={app} />
                        )))}
                    </box>
                </box>

                {/* 3. BILDSCHIRMFREIGABE */}
                <box
                    orientation={Gtk.Orientation.VERTICAL}
                    spacing={4}
                    visible={bind(privacyService.screen)}
                    cssClasses={["privacy-sensor-card", "screen-card"]}
                >
                    <centerbox cssClasses={["privacy-sensor-header"]}>
                        <box spacing={10} valign={Gtk.Align.CENTER}>
                            <label label="󰍹" cssClasses={["privacy-screen-icon"]} valign={Gtk.Align.CENTER} />
                            <label label="Bildschirmfreigabe" cssClasses={["privacy-section-label", "danger"]} valign={Gtk.Align.CENTER} />
                        </box>
                        <box />
                        <button
                            cssClasses={["privacy-action-btn", "danger"]}
                            onClicked={() => privacyService.killAllScreenStreams()}
                            tooltipText="Alle aktiven Bildschirmaufnahmen sofort beenden"
                        >
                            <label label="Alle stoppen" />
                        </button>
                    </centerbox>
                    <box
                        orientation={Gtk.Orientation.VERTICAL}
                        spacing={2}
                        cssClasses={["privacy-app-list"]}
                        visible={bind(privacyService.screenApps).as((apps) => apps.length > 0)}
                    >
                        {bind(privacyService.screenApps).as((apps) => apps.map((app) => (
                            <AppUsageRow app={app} danger={true} />
                        )))}
                    </box>
                </box>
            </box>
        </Gtk.ScrolledWindow>
    </box>;
}
