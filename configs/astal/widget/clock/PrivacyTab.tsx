import { Gtk } from "astal/gtk4";
import { bind } from "astal";
import { privacyService } from "../../service/privacy";
import { PrivacyCenterCard } from "../PrivacyCenter";

export function PrivacyTab() {
    return <box name="privacy" orientation={Gtk.Orientation.VERTICAL} spacing={12} vexpand={true}>
        <PrivacyCenterCard />

        <box
            visible={bind(privacyService.isAnyActive).as((active) => !active)}
            vexpand={true}
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
        >
            <box
                orientation={Gtk.Orientation.VERTICAL}
                spacing={6}
                cssClasses={["privacy-empty-card"]}
                halign={Gtk.Align.CENTER}
            >
                <label label="󰒃" cssClasses={["privacy-empty-icon"]} halign={Gtk.Align.CENTER} />
                <label label="Keine aktiven Sensoren" cssClasses={["privacy-empty-text"]} halign={Gtk.Align.CENTER} />
                <label label="Mikrofon, Kamera und Bildschirm sind inaktiv" cssClasses={["privacy-empty-sub"]} halign={Gtk.Align.CENTER} />
                <button
                    cssClasses={["privacy-settings-link", "privacy-empty-action"]}
                    halign={Gtk.Align.CENTER}
                    onClicked={() => privacyService.openPrivacySettings()}
                >
                    <label label="Einstellungen 󰅂" />
                </button>
            </box>
        </box>
    </box>;
}
