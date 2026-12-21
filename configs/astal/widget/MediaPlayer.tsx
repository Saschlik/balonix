import { Gtk } from "astal/gtk4";
import { bind, Variable } from "astal";
import Gdk from "gi://Gdk";
import GdkPixbuf from "gi://GdkPixbuf";
import Pango from "gi://Pango";
import GLib from "gi://GLib";
import { mprisService } from "../service/mpris";

const COVER_SIZE = 148;

function formatDuration(sec: number): string {
    if (!sec || isNaN(sec) || sec < 0) return "0:00";
    const total = Math.floor(sec);
    const m = Math.floor(total / 60);
    const s = total % 60;
    const h = Math.floor(m / 60);
    if (h > 0) {
        const remM = m % 60;
        return `${h}:${String(remM).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
    }
    return `${m}:${String(s).padStart(2, "0")}`;
}

function getPlayerGlyph(identity: string): string {
    const id = (identity || "").toLowerCase();
    if (id.includes("spotify")) return "󰓇";
    if (id.includes("firefox") || id.includes("zen")) return "󰈹";
    if (id.includes("chrome") || id.includes("chromium")) return "󰊯";
    if (id.includes("vlc")) return "󰕼";
    if (id.includes("mpv")) return "󰐎";
    return "󰎆";
}

export function MediaPlayerCard() {
    const isSeeking = Variable(false);
    const seekValue = Variable(0);

    return <box
        cssClasses={["media-player-card"]}
        orientation={Gtk.Orientation.VERTICAL}
        spacing={8}
        visible={bind(mprisService.hasPlayer)}
    >
        {bind(mprisService.activePlayer).as((player) => {
            if (!player) return <box />;

            const canControl = bind(player, "can_control");
            const canGoNext = bind(player, "can_go_next");
            const canGoPrev = bind(player, "can_go_previous");
            const title = bind(player, "title").as((t) => t || "Kein Titel");
            const artist = bind(player, "artist").as((a) => a || player.album || "Unbekannter Interpret");
            const coverArt = bind(player, "cover_art").as((art) => {
                if (art && art.length > 0 && GLib.file_test(art, GLib.FileTest.EXISTS)) {
                    return art;
                }
                return "";
            });
            const playerIcon = getPlayerGlyph(player.identity || "");
            const playerIdentity = player.identity || "Medien";

            return (
                <box spacing={12} valign={Gtk.Align.CENTER}>
                    {/* Cover art — fixed square, no vexpand so the card keeps its natural height */}
                    <box
                        cssClasses={["media-art-container"]}
                        widthRequest={COVER_SIZE}
                        heightRequest={COVER_SIZE}
                        valign={Gtk.Align.CENTER}
                        halign={Gtk.Align.START}
                        overflow={Gtk.Overflow.HIDDEN}
                    >
                        {coverArt.as((art) => art ? (
                            <box
                                setup={(self) => {
                                    try {
                                        // Crop the artwork to a centered square and scale it
                                        // to COVER_SIZE so the preview is always 1:1 — even
                                        // for 16:9 video thumbnails.
                                        const pixbuf = GdkPixbuf.Pixbuf.new_from_file(art);
                                        const w = pixbuf.get_width();
                                        const h = pixbuf.get_height();
                                        const side = Math.min(w, h);
                                        const x = Math.floor((w - side) / 2);
                                        const y = Math.floor((h - side) / 2);
                                        const square = pixbuf
                                            .new_subpixbuf(x, y, side, side)
                                            .scale_simple(COVER_SIZE, COVER_SIZE, GdkPixbuf.InterpType.BILINEAR);

                                        const pic = new Gtk.Picture();
                                        pic.set_can_shrink(true);
                                        pic.set_content_fit(Gtk.ContentFit.COVER);
                                        pic.set_size_request(COVER_SIZE, COVER_SIZE);
                                        pic.set_halign(Gtk.Align.FILL);
                                        pic.set_valign(Gtk.Align.FILL);
                                        pic.set_paintable(Gdk.Texture.new_for_pixbuf(square));
                                        self.append(pic);
                                    } catch (e) {
                                        console.log("[MediaPlayer] cover art failed", e);
                                    }
                                }}
                            />
                        ) : (
                            <label
                                label="󰎆"
                                cssClasses={["media-art-fallback"]}
                                hexpand={true}
                                valign={Gtk.Align.CENTER}
                                halign={Gtk.Align.CENTER}
                                xalign={0.5}
                                yalign={0.5}
                            />
                        ))}
                    </box>

                    {/* Right column: metadata, progress and a single control + volume row */}
                    <box orientation={Gtk.Orientation.VERTICAL} spacing={6} hexpand={true} valign={Gtk.Align.CENTER}>
                        {/* App identity + multi-player switcher */}
                        <box spacing={6} valign={Gtk.Align.CENTER}>
                            <label
                                label={playerIcon}
                                cssClasses={["media-app-icon"]}
                                valign={Gtk.Align.CENTER}
                            />
                            {/* The identity label itself expands: it then always gets the
                                leftover row width instead of only its measured natural
                                width. That matters because CSS `letter-spacing` makes the
                                rendered text a fraction wider than the measured width, which
                                made GTK ellipsize short names like "Spotify" to "SPOTI…". */}
                            <label
                                label={playerIdentity}
                                cssClasses={["media-app-name"]}
                                xalign={0}
                                hexpand={true}
                                ellipsize={Pango.EllipsizeMode.END}
                            />
                            {bind(mprisService.players).as((list) => list.length > 1 ? (
                                <box spacing={4} valign={Gtk.Align.CENTER}>
                                    {list.map((p) => {
                                        const isCurrent = p.bus_name === player.bus_name;
                                        return <button
                                            cssClasses={isCurrent ? ["media-player-pill", "active"] : ["media-player-pill"]}
                                            tooltipText={p.identity || p.bus_name}
                                            halign={Gtk.Align.CENTER}
                                            valign={Gtk.Align.CENTER}
                                            onClicked={() => mprisService.selectPlayer(p.bus_name)}
                                        >
                                            <label
                                                label={getPlayerGlyph(p.identity || "")}
                                                cssClasses={["media-player-pill-icon"]}
                                                halign={Gtk.Align.CENTER}
                                                valign={Gtk.Align.CENTER}
                                                xalign={0.5}
                                                yalign={0.5}
                                            />
                                        </button>;
                                    })}
                                </box>
                            ) : <box />)}
                        </box>

                        <label
                            label={title}
                            cssClasses={["media-track-title"]}
                            halign={Gtk.Align.FILL}
                            ellipsize={Pango.EllipsizeMode.END}
                            xalign={0}
                        />
                        <label
                            label={artist}
                            cssClasses={["media-track-artist"]}
                            halign={Gtk.Align.FILL}
                            ellipsize={Pango.EllipsizeMode.END}
                            xalign={0}
                        />

                        {/* Progress / Seek Bar (time labels inline to keep the card compact) */}
                        <box
                            spacing={8}
                            valign={Gtk.Align.CENTER}
                            visible={bind(mprisService.length).as((len) => len > 0)}
                        >
                            <label
                                label={bind(mprisService.position).as((p) => formatDuration(p))}
                                cssClasses={["media-time-label"]}
                                valign={Gtk.Align.CENTER}
                            />
                            <slider
                                cssClasses={["balonix-slider", "media-slider"]}
                                hexpand={true}
                                valign={Gtk.Align.CENTER}
                                value={bind(mprisService.position).as((pos) => {
                                    const len = mprisService.length.get() || 1;
                                    return (pos / len) * 100;
                                })}
                                setup={(self) => {
                                    self.set_range(0, 100);
                                    const len = mprisService.length.get() || 1;
                                    self.set_value((mprisService.position.get() / len) * 100);
                                    self.set_increments(1, 5);
                                    self.connect("value-changed", () => {
                                        if (isSeeking.get()) {
                                            seekValue.set(self.get_value());
                                        }
                                    });
                                    const gesture = new Gtk.GestureClick();
                                    gesture.connect("released", () => {
                                        const pct = self.get_value();
                                        const len = mprisService.length.get() || 0;
                                        if (len > 0) {
                                            mprisService.setPosition((pct / 100) * len);
                                        }
                                        isSeeking.set(false);
                                    });
                                    gesture.connect("pressed", () => {
                                        isSeeking.set(true);
                                    });
                                    self.add_controller(gesture);
                                }}
                            />
                            <label
                                label={bind(mprisService.length).as((l) => formatDuration(l))}
                                cssClasses={["media-time-label"]}
                                valign={Gtk.Align.CENTER}
                            />
                        </box>

                        {/* Controls (left) + Volume (right) side by side */}
                        <box spacing={10} valign={Gtk.Align.CENTER} visible={canControl}>
                            <box spacing={6} valign={Gtk.Align.CENTER}>
                                {/* Shuffle Toggle Button */}
                                <button
                                    cssClasses={bind(mprisService.shuffleStatus).as((s) => s === 1 ? ["media-control-btn", "active"] : ["media-control-btn"])}
                                    tooltipText={bind(mprisService.shuffleStatus).as((s) => s === 1 ? "Zufallswiedergabe: Ein" : "Zufallswiedergabe: Aus")}
                                    onClicked={() => mprisService.shuffle()}
                                >
                                    <label label="󰒞" />
                                </button>

                                {/* Previous Button */}
                                <button
                                    cssClasses={["media-control-btn"]}
                                    tooltipText="Vorheriger Titel"
                                    sensitive={canGoPrev}
                                    onClicked={() => mprisService.previous()}
                                >
                                    <label label="󰒮" />
                                </button>

                                {/* Play/Pause Button (Hero Accent Pill) */}
                                <button
                                    cssClasses={["media-play-btn"]}
                                    tooltipText={bind(mprisService.isPlaying).as((p) => p ? "Pause" : "Wiedergabe")}
                                    onClicked={() => mprisService.playPause()}
                                >
                                    <label
                                        label={bind(mprisService.isPlaying).as((p) => p ? "󰏤" : "󰐊")}
                                        cssClasses={["media-play-icon"]}
                                    />
                                </button>

                                {/* Next Button */}
                                <button
                                    cssClasses={["media-control-btn"]}
                                    tooltipText="Nächster Titel"
                                    sensitive={canGoNext}
                                    onClicked={() => mprisService.next()}
                                >
                                    <label label="󰒭" />
                                </button>

                                {/* Loop / Repeat Toggle Button */}
                                <button
                                    cssClasses={bind(mprisService.loopStatus).as((l) => l > 1 ? ["media-control-btn", "active"] : ["media-control-btn"])}
                                    tooltipText={bind(mprisService.loopStatus).as((l) => l === 2 ? "Wiederholung: Titel" : (l === 3 ? "Wiederholung: Playlist" : "Wiederholung: Aus"))}
                                    onClicked={() => mprisService.loop()}
                                >
                                    <label label={bind(mprisService.loopStatus).as((l) => l === 2 ? "󰑖" : (l === 3 ? "󰑘" : "󰑗"))} />
                                </button>
                            </box>

                            {/* Player Volume Slider */}
                            <box spacing={6} valign={Gtk.Align.CENTER} hexpand={true} cssClasses={["media-vol-row"]}>
                                <label label="󰕾" cssClasses={["media-vol-icon"]} />
                                <slider
                                    hexpand={true}
                                    cssClasses={["balonix-slider", "media-vol-slider"]}
                                    value={bind(mprisService.playerVolume).as((v) => v * 100)}
                                    setup={(self) => {
                                        self.set_range(0, 100);
                                        self.set_value((mprisService.playerVolume.get() || 0) * 100);
                                        self.set_increments(5, 10);
                                        self.connect("value-changed", () => {
                                            const current = mprisService.playerVolume.get() * 100;
                                            const next = self.get_value();
                                            if (Math.abs(current - next) >= 1) {
                                                mprisService.setPlayerVolume(next / 100);
                                            }
                                        });
                                    }}
                                />
                                <label
                                    label={bind(mprisService.playerVolume).as((v) => `${Math.round(v * 100)}%`)}
                                    cssClasses={["media-vol-val"]}
                                    valign={Gtk.Align.CENTER}
                                />
                            </box>
                        </box>
                    </box>
                </box>
            );
        })}
    </box>;
}
