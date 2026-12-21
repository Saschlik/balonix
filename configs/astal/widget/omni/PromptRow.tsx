import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";
import { createSpinLogo } from "../SpinLogo";
import { balonixLogoPath } from "./harnessClient";

export interface PromptRowProps {
    logoSpin: Variable<boolean>;
    hasPromptText: Variable<boolean>;
    isRecording: Variable<boolean>;
    onResetAi: () => boolean;
    onEntryReady: (entry: Gtk.Entry) => void;
    onEntryKeyPressed: (entry: Gtk.Entry, keyval: number, state: number) => boolean;
    onEntryTextChanged: (entry: Gtk.Entry) => void;
    onEntryActivated: (entry: Gtk.Entry) => void;
    onSendClicked: () => void;
    onToggleVoice: () => void;
    onToggleOmni: () => void;
}

export function PromptRow(props: PromptRowProps) {
    let spinTimer: number | null = null;
    return <box heightRequest={42} spacing={8} valign={Gtk.Align.START} hexpand={true}>
        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={["balonix-logo-btn"]}
            onClicked={() => {
                if (!props.onResetAi()) return;
                if (spinTimer) {
                    GLib.source_remove(spinTimer);
                    spinTimer = null;
                }
                props.logoSpin.set(true);
                spinTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 550, () => {
                    spinTimer = null;
                    props.logoSpin.set(false);
                    return GLib.SOURCE_REMOVE;
                });
            }}
            tooltipText="Neuer Chat / Verlauf leeren (Klick)"
        >
            <box
                widthRequest={28}
                heightRequest={28}
                halign={Gtk.Align.CENTER}
                valign={Gtk.Align.CENTER}
                setup={(self) => {
                    self.append(createSpinLogo({
                        size: 28,
                        svgPath: balonixLogoPath,
                        spinning: props.logoSpin,
                    }));
                }}
            />
        </button>

        <entry
            setup={(self) => {
                props.onEntryReady(self);
                const entryKey = new Gtk.EventControllerKey();
                entryKey.connect("key-pressed", (_ctrl, keyval, _code, state) =>
                    props.onEntryKeyPressed(self, keyval, state),
                );
                self.add_controller(entryKey);
                self.connect("notify::text", () => props.onEntryTextChanged(self));
            }}
            placeholderText="Dateien suchen, Begabungen schalten oder Balo fragen…"
            cssClasses={["omni-bare-input"]}
            hexpand={true}
            valign={Gtk.Align.CENTER}
            heightRequest={36}
            onActivate={props.onEntryActivated}
        />

        <button
            sensitive={bind(props.hasPromptText)}
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={bind(props.hasPromptText).as((has) => has ? ["omni-send-btn", "active"] : ["omni-send-btn"])}
            onClicked={props.onSendClicked}
            tooltipText="Anfrage senden (Enter)"
        >
            <label label="󰌑" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
        </button>

        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={bind(props.isRecording).as((rec) => rec ? ["mic-circle-btn", "recording"] : ["mic-circle-btn"])}
            onClicked={props.onToggleVoice}
            tooltipText={bind(props.isRecording).as((rec) => rec ? "Aufnahme stoppen (transkribieren)" : "Mit Balo sprechen (Whisper STT)")}
        >
            <label label={bind(props.isRecording).as((rec) => rec ? "󰓛" : "󰍬")} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
        </button>

        <button
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
            widthRequest={28}
            heightRequest={28}
            cssClasses={["close-circle-btn"]}
            onClicked={props.onToggleOmni}
            tooltipText="Schließen (Esc)"
        >
            <label label="✕" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
        </button>
    </box>;
}
