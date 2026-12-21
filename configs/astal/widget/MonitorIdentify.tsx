import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";

export interface IdentifyOverlayInfo {
    index: number;
    port: string;
    model: string;
    width: number;
    height: number;
    transformDisplay: string;
    isPrimary: boolean;
}

interface MonitorIdentifyController {
    show: (info: IdentifyOverlayInfo) => void;
    hide: () => void;
}

const identifyControllers = new Map<string, MonitorIdentifyController>();
let hideAllTimer: number | null = null;

function cancelHideTimer() {
    if (hideAllTimer !== null) {
        GLib.source_remove(hideAllTimer);
        hideAllTimer = null;
    }
}

function queryMonitorsFromNiri(): IdentifyOverlayInfo[] {
    try {
        const niriBin = GLib.find_program_in_path("niri") || "/run/current-system/sw/bin/niri";
        const [ok, stdout] = GLib.spawn_command_line_sync(`${niriBin} msg -j outputs`);
        if (!ok || !stdout) return [];
        const data = JSON.parse(new TextDecoder().decode(stdout)) as Record<string, any>;
        const items: IdentifyOverlayInfo[] = [];
        for (const [port, info] of Object.entries(data)) {
            const logical = info?.logical || {};
            const curIdx = typeof info?.current_mode === "number" ? info.current_mode : 0;
            const modes = Array.isArray(info?.modes) ? info.modes : [];
            const cm = modes[curIdx] || modes[0] || {};
            const tf = String(logical.transform || "Normal");
            const tfDisplay =
                tf === "90" ? "90° (Rechts)" :
                tf === "180" ? "180° (Überkopf)" :
                tf === "270" ? "270° (Links)" :
                "0° (Normal)";
            items.push({
                index: 0,
                port,
                model: String(info?.model || port),
                width: Number(logical.width || cm.width || 0),
                height: Number(logical.height || cm.height || 0),
                transformDisplay: tfDisplay,
                isPrimary: false,
                _x: Number(logical.x ?? 0),
                _y: Number(logical.y ?? 0),
            } as IdentifyOverlayInfo & { _x: number; _y: number });
        }
        items.sort((a: any, b: any) => (a._x - b._x) || (a._y - b._y) || a.port.localeCompare(b.port));
        return items.map((item, idx) => ({
            index: idx + 1,
            port: item.port,
            model: item.model,
            width: item.width,
            height: item.height,
            transformDisplay: item.transformDisplay,
            isPrimary: item.isPrimary,
        }));
    } catch (_) {
        return [];
    }
}

export function showMonitorIdentifyOverlays(payloadJson?: string) {
    cancelHideTimer();

    let entries: IdentifyOverlayInfo[] = [];
    if (payloadJson && payloadJson.trim().length > 0) {
        try {
            const parsed = JSON.parse(payloadJson);
            if (Array.isArray(parsed)) {
                entries = parsed.map((raw: any, i: number) => ({
                    index: Number(raw?.index || i + 1),
                    port: String(raw?.port || ""),
                    model: String(raw?.model || raw?.port || "Monitor"),
                    width: Number(raw?.width || 0),
                    height: Number(raw?.height || 0),
                    transformDisplay: String(raw?.transform_display || raw?.transformDisplay || ""),
                    isPrimary: Boolean(raw?.is_primary ?? raw?.isPrimary),
                }));
            }
        } catch (e) {
            console.warn("MonitorIdentify: invalid JSON payload, falling back to Niri IPC:", e);
        }
    }

    if (entries.length === 0) {
        entries = queryMonitorsFromNiri();
    }
    if (entries.length === 0) return;

    const byPort = new Map<string, IdentifyOverlayInfo>();
    for (const entry of entries) {
        if (entry.port) byPort.set(entry.port, entry);
    }

    const sortedConnectors = Array.from(identifyControllers.keys()).sort();
    for (let i = 0; i < sortedConnectors.length; i++) {
        const connector = sortedConnectors[i];
        const ctrl = identifyControllers.get(connector);
        if (!ctrl) continue;
        const info = byPort.get(connector) ?? entries[i];
        if (info) {
            ctrl.show(info);
        } else {
            ctrl.hide();
        }
    }

    hideAllTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 3800, () => {
        hideAllTimer = null;
        for (const ctrl of identifyControllers.values()) {
            ctrl.hide();
        }
        return GLib.SOURCE_REMOVE;
    });
}

export function MonitorIdentify(gdkmonitor: Gdk.Monitor) {
    const connector = gdkmonitor.connector || "";
    const visible = Variable(false);
    const numText = Variable("1");
    const portText = Variable(connector || "Monitor");
    const metaText = Variable("");
    const isPrimary = Variable(false);

    identifyControllers.set(connector, {
        show(info: IdentifyOverlayInfo) {
            numText.set(String(info.index));
            portText.set(info.port || connector);
            const res = info.width > 0 && info.height > 0 ? `${info.width}×${info.height}` : "";
            const metaParts = [info.model, res, info.transformDisplay].filter((p) => p && p.length > 0);
            metaText.set(metaParts.join(" · "));
            isPrimary.set(info.isPrimary);
            visible.set(true);
        },
        hide() {
            visible.set(false);
        },
    });

    return <window
        name={`monitor-identify-${connector}`}
        namespace="astal-monitor-identify"
        gdkmonitor={gdkmonitor}
        layer={Astal.Layer.OVERLAY}
        exclusivity={Astal.Exclusivity.IGNORE}
        keymode={Astal.Keymode.NONE}
        anchor={Astal.WindowAnchor.NONE}
        canTarget={false}
        visible={bind(visible)}
    >
        <box
            cssClasses={["monitor-identify-card"]}
            spacing={18}
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            canTarget={false}
        >
            <label
                label={bind(numText)}
                cssClasses={["monitor-identify-num"]}
                valign={Gtk.Align.CENTER}
                halign={Gtk.Align.CENTER}
                xalign={0.5}
                yalign={0.5}
                widthRequest={64}
                heightRequest={64}
            />
            <box orientation={Gtk.Orientation.VERTICAL} spacing={4} valign={Gtk.Align.CENTER}>
                <box spacing={10} valign={Gtk.Align.CENTER}>
                    <label
                        label={bind(portText)}
                        cssClasses={["monitor-identify-port"]}
                        xalign={0}
                    />
                    <label
                        visible={bind(isPrimary)}
                        label="★ Hauptmonitor"
                        cssClasses={["monitor-identify-primary"]}
                        valign={Gtk.Align.CENTER}
                    />
                </box>
                <label
                    visible={bind(metaText).as((t) => t.length > 0)}
                    label={bind(metaText)}
                    cssClasses={["monitor-identify-meta"]}
                    xalign={0}
                />
            </box>
        </box>
    </window>;
}
