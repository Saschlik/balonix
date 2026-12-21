import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Pango from "gi://Pango";
import { cleanFolderPath, getMediaIcon, getOpenLabel } from "../OmniFormatters";

export interface ArtifactListProps {
    artifacts: Variable<any[]>;
    onOpenArtifact: (art: any) => void;
    onOpenArtifactFolder: (art: any) => void;
}

export function ArtifactList({ artifacts, onOpenArtifact, onOpenArtifactFolder }: ArtifactListProps) {
    return <box
        orientation={Gtk.Orientation.VERTICAL}
        spacing={6}
        cssClasses={["artifact-list-box"]}
        visible={bind(artifacts).as((list) => Boolean(list && list.length > 0))}
    >
        <box spacing={6} valign={Gtk.Align.CENTER}>
            <label label="󰉋" cssClasses={["artifact-heading-icon"]} />
            <label label="Gefundene Treffer & Dateien" cssClasses={["artifact-heading-label"]} />
            <box cssClasses={["artifact-count-pill"]}>
                <label label={bind(artifacts).as((list) => `${(list || []).length}`)} cssClasses={["artifact-count-text"]} />
            </box>
        </box>
        <box orientation={Gtk.Orientation.VERTICAL} spacing={6}>
            {bind(artifacts).as((list) => (list || []).slice(0, 15).map((art: any) => (
                <box cssClasses={["artifact-card"]} hexpand={true} valign={Gtk.Align.CENTER}>
                    <box
                        spacing={10}
                        valign={Gtk.Align.CENTER}
                        hexpand={true}
                        halign={Gtk.Align.START}
                        cssClasses={["artifact-main-click"]}
                        setup={(self) => {
                            self.set_cursor_from_name("pointer");
                            const click = new Gtk.GestureClick();
                            click.connect("released", () => {
                                onOpenArtifact(art);
                            });
                            self.add_controller(click);
                        }}
                        tooltipText={`Öffnen: ${art.filename || art.path || "Datei"}`}
                    >
                        <box
                            cssClasses={["artifact-icon-box"]}
                            widthRequest={36}
                            heightRequest={36}
                            halign={Gtk.Align.CENTER}
                            valign={Gtk.Align.CENTER}
                        >
                            <label
                                label={getMediaIcon(art.media_type)}
                                cssClasses={["artifact-icon"]}
                                hexpand={true}
                                vexpand={true}
                                halign={Gtk.Align.FILL}
                                valign={Gtk.Align.FILL}
                                xalign={0.5}
                                yalign={0.5}
                            />
                        </box>
                        <box orientation={Gtk.Orientation.VERTICAL} spacing={2} valign={Gtk.Align.CENTER} hexpand={true}>
                            <label
                                label={art.filename || "Datei"}
                                cssClasses={["artifact-filename"]}
                                ellipsize={Pango.EllipsizeMode.MIDDLE}
                                xalign={0}
                            />
                            <box spacing={6} valign={Gtk.Align.CENTER} halign={Gtk.Align.START}>
                                <label label="󰉋" cssClasses={["artifact-path-icon"]} />
                                <label
                                    label={cleanFolderPath(art)}
                                    cssClasses={["artifact-path"]}
                                    ellipsize={Pango.EllipsizeMode.MIDDLE}
                                    xalign={0}
                                />
                                <box cssClasses={["artifact-badge"]} visible={Boolean(art.match_badge)}>
                                    <label label={art.match_badge || ""} cssClasses={["artifact-badge-text"]} />
                                </box>
                            </box>
                        </box>
                    </box>
                    <box spacing={6} valign={Gtk.Align.CENTER} halign={Gtk.Align.END}>
                        <button
                            cssClasses={["artifact-folder-pill"]}
                            valign={Gtk.Align.CENTER}
                            visible={Boolean(art.path || art.folder_path)}
                            tooltipText={`Ordner im Dateimanager öffnen: ${cleanFolderPath(art)}`}
                            onClicked={() => {
                                onOpenArtifactFolder(art);
                            }}
                        >
                            <box spacing={4} valign={Gtk.Align.CENTER}>
                                <label label="󰉋" />
                                <label label="Ordner" />
                            </box>
                        </button>
                        <button
                            cssClasses={["artifact-open-pill"]}
                            valign={Gtk.Align.CENTER}
                            tooltipText={`Datei öffnen: ${art.filename || "Datei"}`}
                            onClicked={() => {
                                onOpenArtifact(art);
                            }}
                        >
                            <label label={art.action_label || getOpenLabel(art.media_type)} />
                        </button>
                    </box>
                </box>
            )))}
        </box>
    </box>;
}
