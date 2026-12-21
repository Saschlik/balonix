import { Astal, Gtk, Gdk } from "astal/gtk4";
import { bind, Variable } from "astal";
import Pango from "gi://Pango";
import { audio } from "../service/audio";
import { getMonitorMetrics } from "../service/geometry";
import { getMatugenColor } from "./ScrambleText";

const audioMixerStates = new Map<string, Variable<boolean>>();

export function audioMixerState(connector: string): Variable<boolean> {
    let state = audioMixerStates.get(connector);
    if (!state) {
        state = Variable(false);
        audioMixerStates.set(connector, state);
    }
    return state;
}

function getStreamAppIcon(description: string, name: string): string {
    const combined = `${description} ${name}`.toLowerCase();
    if (combined.includes("spotify")) return "󰓇";
    if (combined.includes("zen") || combined.includes("firefox")) return "󰈹";
    if (combined.includes("discord") || combined.includes("vesktop") || combined.includes("webcord")) return "󰙯";
    if (combined.includes("obs")) return "󰑋";
    if (combined.includes("vlc")) return "󰕼";
    if (combined.includes("mpv")) return "󰐎";
    if (combined.includes("chrome") || combined.includes("chromium")) return "󰊯";
    if (combined.includes("steam") || combined.includes("game")) return "󰊴";
    return "󰎆";
}

function hexToRgb(hex: string): [number, number, number] {
    let clean = hex.replace("#", "").trim();
    if (clean.length === 3) {
        clean = clean.split("").map((c) => c + c).join("");
    }
    const num = parseInt(clean.slice(0, 6), 16);
    return [((num >> 16) & 255) / 255, ((num >> 8) & 255) / 255, (num & 255) / 255];
}

function VolumeSlider({ value, onValue, muted }: {
    value: Variable<number>;
    onValue: (v: number) => void;
    muted?: Variable<boolean>;
}) {
    const HANDLE_RADIUS = 7;

    return <box
        cssClasses={["custom-volume-slider"]}
        heightRequest={32}
        hexpand={true}
        setup={(self) => {
            const area = new Gtk.DrawingArea();
            area.set_hexpand(true);
            area.set_vexpand(true);
            self.append(area);

            const local = Variable<number>(value.get() || 0);
            let lastUser = 0;

            const accent = hexToRgb(getMatugenColor("accent_color", "#00ae88"));
            const fg = hexToRgb(getMatugenColor("window_fg_color", "#ffffff"));
            const danger: [number, number, number] = [0.9, 0.22, 0.21];

            area.set_draw_func((_w, cr, width, height) => {
                const v = Math.max(0, Math.min(1, local.get()));
                const cy = height / 2;
                const start = HANDLE_RADIUS;
                const end = Math.max(start, width - HANDLE_RADIUS);
                const x = start + v * (end - start);
                const isMuted = muted?.get() ?? false;
                const [fr, fgc, fb] = fg;
                const [ar, ag, ab] = isMuted ? danger : accent;

                cr.setLineCap(1);
                cr.setLineWidth(6);
                cr.setSourceRGBA(fr, fgc, fb, 0.16);
                cr.moveTo(start, cy);
                cr.lineTo(end, cy);
                cr.stroke();

                if (x > start) {
                    cr.setSourceRGBA(ar, ag, ab, 1);
                    cr.moveTo(start, cy);
                    cr.lineTo(x, cy);
                    cr.stroke();
                }

                cr.setSourceRGBA(ar, ag, ab, 1);
                cr.arc(x, cy, HANDLE_RADIUS, 0, Math.PI * 2);
                cr.fill();
            });

            const redraw = () => area.queue_draw();
            value.subscribe((v) => {
                if (Date.now() - lastUser > 400) {
                    local.set(v || 0);
                    redraw();
                }
            });
            muted?.subscribe(redraw);

            const setFromX = (x: number) => {
                const width = area.get_width() || 1;
                const start = HANDLE_RADIUS;
                const end = Math.max(start, width - HANDLE_RADIUS);
                const v = Math.max(0, Math.min(1, (x - start) / (end - start)));
                local.set(v);
                lastUser = Date.now();
                redraw();
                onValue(v);
            };

            const drag = new Gtk.GestureDrag();
            drag.connect("drag-begin", (_g, startX) => setFromX(startX));
            drag.connect("drag-update", (g, offsetX) => {
                const [, startX] = g.get_start_point();
                setFromX(startX + offsetX);
            });
            area.add_controller(drag);

            const click = new Gtk.GestureClick();
            click.connect("pressed", (g, _n, x) => {
                setFromX(x);
                g.set_state(Gtk.EventSequenceState.DENIED);
            });
            area.add_controller(click);
        }}
    />;
}

function StreamRow({ stream }: { stream: any }) {
    const volVal = Variable<number>(stream.volume || 1.0);
    const isMute = Variable<boolean>(!!stream.mute);

    try {
        stream.connect("notify::volume", () => {
            volVal.set(stream.volume || 0);
        });
        stream.connect("notify::mute", () => {
            isMute.set(!!stream.mute);
        });
    } catch (_) {}

    const icon = getStreamAppIcon(stream.description || "", stream.name || "");
    const title = stream.description || stream.name || "Anwendung";

    return <box cssClasses={["stream-mixer-row"]} orientation={Gtk.Orientation.VERTICAL} spacing={4}>
        <centerbox>
            <box spacing={6} valign={Gtk.Align.CENTER}>
                <label label={icon} cssClasses={["stream-app-icon"]} />
                <label
                    label={title}
                    cssClasses={["stream-app-name"]}
                    halign={Gtk.Align.START}
                    ellipsize={Pango.EllipsizeMode.END}
                    maxWidthChars={20}
                />
            </box>
            <box />
            <label
                label={bind(volVal).as(v => `${Math.round(v * 100)}%`)}
                cssClasses={["stream-val-label"]}
                valign={Gtk.Align.CENTER}
            />
        </centerbox>

        <box spacing={6} valign={Gtk.Align.CENTER}>
            <button
                cssClasses={bind(isMute).as(m => m ? ["stream-mute-btn", "muted"] : ["stream-mute-btn"])}
                tooltipText={bind(isMute).as(m => m ? "Ton aktivieren" : "Stummschalten")}
                widthRequest={24}
                heightRequest={24}
                valign={Gtk.Align.CENTER}
                halign={Gtk.Align.CENTER}
                onClicked={() => audio.toggleStreamMute(stream)}
            >
                <label label={bind(isMute).as(m => m ? "󰝟" : "󰕾")} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
            </button>
            <button
                cssClasses={["vol-step-btn"]}
                widthRequest={24}
                heightRequest={24}
                valign={Gtk.Align.CENTER}
                onClicked={() => audio.setStreamVolume(stream, Math.max(0, (volVal.get() || 0) - 0.05))}
                tooltipText="Leiser"
            >
                <label label="−" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
            </button>
            <VolumeSlider
                value={volVal}
                muted={isMute}
                onValue={(v) => audio.setStreamVolume(stream, v)}
            />
            <button
                cssClasses={["vol-step-btn"]}
                widthRequest={24}
                heightRequest={24}
                valign={Gtk.Align.CENTER}
                onClicked={() => audio.setStreamVolume(stream, Math.min(1, (volVal.get() || 0) + 0.05))}
                tooltipText="Lauter"
            >
                <label label="+" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
            </button>
        </box>
    </box>;
}

export function AudioMixerPanel(onClose?: () => void) {
    return <box
        cssClasses={["audio-mixer-container"]}
        orientation={Gtk.Orientation.VERTICAL}
        spacing={10}
        widthRequest={340}
    >
        {/* Header Title & Settings Shortcut */}
        <centerbox>
            <box spacing={8} valign={Gtk.Align.CENTER}>
                <label label="󰕾" cssClasses={["mixer-title-icon"]} />
                <label label="Audio-Mixer" cssClasses={["mixer-title-text"]} />
            </box>
            <box />
            <button
                cssClasses={["mixer-settings-btn", "mixer-close-btn"]}
                tooltipText="Audio-Mixer schließen"
                onClicked={() => onClose?.()}
            >
                <label label="✕" />
            </button>
        </centerbox>

        {/* 1. Master Output Hardware Section */}
        <box cssClasses={["mixer-master-card"]} orientation={Gtk.Orientation.VERTICAL} spacing={8}>
            <box spacing={6} valign={Gtk.Align.CENTER}>
                <label label="Ausgabegerät:" cssClasses={["mixer-sub-label"]} />
                <label
                    label={bind(audio.speakerDesc)}
                    cssClasses={["mixer-device-title"]}
                    hexpand={true}
                    halign={Gtk.Align.START}
                    ellipsize={Pango.EllipsizeMode.END}
                    maxWidthChars={22}
                />
            </box>

            {/* Multiple Speakers Switcher Pills (if > 1 device) */}
            {bind(audio.speakers).as((spks) => spks.length > 1 ? (
                <box spacing={4} cssClasses={["mixer-device-pills"]}>
                    {spks.map((spk) => {
                        const isDefault = bind(audio.defaultSpeaker).as(d => d && d.id === spk.id);
                        return <button
                            cssClasses={isDefault.as(def => def ? ["mixer-device-pill", "active"] : ["mixer-device-pill"])}
                            onClicked={() => audio.setDefaultSpeaker(spk)}
                            tooltipText={spk.description || "Audiogerät"}
                        >
                            <label
                                label={spk.description || "Gerät"}
                                ellipsize={Pango.EllipsizeMode.END}
                                maxWidthChars={14}
                            />
                        </button>;
                    })}
                </box>
            ) : <box />)}

            {/* Master Slider Row */}
            <box spacing={6} valign={Gtk.Align.CENTER}>
                <button
                    cssClasses={bind(audio.muted).as(m => m ? ["quick-slider-icon-btn", "muted"] : ["quick-slider-icon-btn"])}
                    widthRequest={32}
                    heightRequest={32}
                    valign={Gtk.Align.CENTER}
                    halign={Gtk.Align.CENTER}
                    onClicked={() => audio.toggleMute()}
                    tooltipText="Master stummschalten"
                >
                    <label
                        label={bind(audio.muted).as(m => m ? "󰝟" : (audio.volume.get() > 0.5 ? "󰕾" : "󰖀"))}
                        cssClasses={bind(audio.muted).as(m => m ? ["quick-slider-icon-muted"] : ["quick-slider-icon"])}
                    />
                </button>
                <button
                    cssClasses={["vol-step-btn"]}
                    widthRequest={24}
                    heightRequest={24}
                    valign={Gtk.Align.CENTER}
                    onClicked={() => audio.lower()}
                    tooltipText="Leiser"
                >
                    <label label="−" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                </button>
                <VolumeSlider
                    value={audio.volume}
                    muted={audio.muted}
                    onValue={(v) => audio.setVolume(v)}
                />
                <button
                    cssClasses={["vol-step-btn"]}
                    widthRequest={24}
                    heightRequest={24}
                    valign={Gtk.Align.CENTER}
                    onClicked={() => audio.raise()}
                    tooltipText="Lauter"
                >
                    <label label="+" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                </button>
                <label
                    label={bind(audio.volume).as(v => `${Math.round(v * 100)}%`)}
                    cssClasses={["quick-slider-val"]}
                    valign={Gtk.Align.CENTER}
                />
            </box>
        </box>

        {/* 2. Application Streams Section */}
        <label label="Anwendungs-Lautstärken" cssClasses={["mixer-section-heading"]} halign={Gtk.Align.START} />

        <box orientation={Gtk.Orientation.VERTICAL} spacing={4}>
            {bind(audio.streams).as((list) => {
                if (!list || list.length === 0) {
                    return [
                        <box cssClasses={["mixer-empty-card"]} spacing={8} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                            <label label="󰝟 Keine aktiven Audio-Streams" cssClasses={["mixer-empty-text"]} />
                        </box>
                    ];
                }

                return [
                    <Gtk.ScrolledWindow
                        heightRequest={180}
                        maxContentHeight={220}
                        minContentHeight={80}
                        propagateNaturalHeight={true}
                        overflow={Gtk.Overflow.HIDDEN}
                        hscrollbarPolicy={Gtk.PolicyType.NEVER}
                        vscrollbarPolicy={Gtk.PolicyType.AUTOMATIC}
                        hexpand={true}
                    >
                        <box orientation={Gtk.Orientation.VERTICAL} spacing={6} hexpand={true}>
                            {list.map((st) => (
                                <StreamRow stream={st} />
                            ))}
                        </box>
                    </Gtk.ScrolledWindow>
                ];
            })}
        </box>

        {/* Footer Button: Quick launch Settings */}
        <button
            cssClasses={["mixer-footer-btn"]}
            onClicked={() => audio.openAudioSettings()}
            tooltipText="System-Audiogeräte & Erweitertes Routing öffnen"
        >
            <box spacing={6} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                <label label="󰒓" />
                <label label="Erweiterte Einstellungen" />
            </box>
        </button>
    </box>;
}

export function HeaderAudioButton({ connector }: { connector: string }) {
    const open = audioMixerState(connector);

    return <button
        valign={Gtk.Align.CENTER}
        halign={Gtk.Align.CENTER}
        widthRequest={28}
        heightRequest={28}
        cssClasses={bind(audio.muted).as(m => m ? ["header-audio-btn", "muted"] : ["header-audio-btn"])}
        tooltipText={bind(audio.speakerDesc).as(desc => `Audio-Mixer (${desc})`)}
        onClicked={() => open.set(!open.get())}
    >
        <label
            label={bind(audio.muted).as(m => m ? "󰝟" : (audio.volume.get() > 0.5 ? "󰕾" : (audio.volume.get() > 0.05 ? "󰖀" : "󰕿")))}
            halign={Gtk.Align.CENTER}
            valign={Gtk.Align.CENTER}
        />
    </button>;
}

export function AudioMixerWindow(gdkmonitor: Gdk.Monitor) {
    const { TOP, LEFT } = Astal.WindowAnchor;
    const metrics = getMonitorMetrics(gdkmonitor);
    const visible = audioMixerState(gdkmonitor.connector || "");
    const panelWidth = 396;
    const marginLeft = Math.max(
        12,
        Math.min(
            metrics.windowLeftMargin + metrics.targetExpandedWidth - panelWidth - 8,
            metrics.width - panelWidth - 12,
        ),
    );

    return <window
        name={`audio-mixer-${gdkmonitor.connector}`}
        namespace={`astal-audio-mixer-${gdkmonitor.connector}`}
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.OVERLAY}
        anchor={TOP | LEFT}
        margin_top={56}
        margin_left={marginLeft}
        visible={bind(visible)}
    >
        <box cssClasses={["audio-mixer-window"]}>
            {AudioMixerPanel(() => visible.set(false))}
        </box>
    </window>;
}
