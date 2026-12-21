//! Stage-1 Vector-OS tool specifications & semantic anchors.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorOsDomain {
    NiriWayland,
    PipeWireAudio,
    MediaMpris,
    DisplaySystem,
}

#[derive(Debug, Clone, Copy)]
pub struct VectorOsSpec {
    pub id: &'static str,
    pub domain: VectorOsDomain,
    pub title_de: &'static str,
    pub anchor: &'static str,
    pub is_readonly: bool,
}

/// All native Rust vector-space OS tools (Wayland/Niri, PipeWire, MPRIS).
pub const VECTOR_OS_SPECS: &[VectorOsSpec] = &[
    // ── Wayland / Niri Compositor ──────────────────────────────────────────
    VectorOsSpec {
        id: "niri.overview_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri Übersicht (Exposé) umschalten",
        anchor: "Niri Übersicht Exposé aller Workspaces und Fenster öffnen schließen umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster schwebend (Floating / Tiling) umschalten",
        anchor: "Aktives Fenster schwebend floating machen oder zurück ins Tiling andocken",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_on",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster schwebend machen (Floating an)",
        anchor: "Aktives Fenster schwebend floating machen losgelöst vom Tiling einschalten an",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_off",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster ins Tiling andocken (Floating aus)",
        anchor: "Aktives Fenster wieder ins Tiling andocken schwebend ausschalten Floating aus",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.tabbed_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte als Tabs (Tabbed-Modus) umschalten",
        anchor: "Aktuelle Spalte in Tab-Ansicht tabbed Modus oder normale Stapelansicht umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild umschalten",
        anchor: "Aktives Fenster im Vollbildmodus fullscreen anzeigen oder Vollbild verlassen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_on",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild einschalten (an)",
        anchor: "Aktives Fenster in den Vollbildmodus schalten Vollbild einschalten an maximieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_off",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild verlassen (aus)",
        anchor: "Vollbild verlassen ausschalten aus Fenster wieder normal anzeigen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.windowed_fullscreen_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster-Vollbild (Fake Fullscreen) umschalten",
        anchor: "Fenster-Vollbild fake windowed fullscreen innerhalb der Spalte umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.maximize_column",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte maximieren",
        anchor: "Aktuelle Spalte auf volle Bildschirmbreite maximieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.expand_column_available",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte auf freien Platz ausdehnen",
        anchor: "Aktuelle Spalte auf den restlichen verfügbaren freien Platz auf dem Bildschirm ausdehnen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.center_column",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte zentrieren",
        anchor: "Aktuelle Spalte horizontal in der Mitte des Monitors zentrieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.center_visible_columns",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Alle sichtbaren Spalten zentrieren",
        anchor: "Alle sichtbaren Spalten gemeinsam auf dem Bildschirm ausrichten und zentrieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.switch_preset_width",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spaltenbreite-Preset wechseln",
        anchor: "Zwischen vordefinierten Spaltenbreiten Drittel Hälfte Zweidrittel durchschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_wider",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte breiter machen",
        anchor: "Aktuelle Fensterspalte breiter und größer machen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_narrower",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte schmaler machen",
        anchor: "Aktuelle Fensterspalte schmaler und kleiner machen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_half",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte auf halbe Bildschirmbreite (50 %)",
        anchor: "Aktuelle Fensterspalte auf genau halbe Bildschirmbreite fünfzig Prozent setzen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.consume_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Nachbarfenster in Spalte stapeln",
        anchor: "Nachbarfenster in die Spalte hineinziehen und zusammen stapeln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.expel_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster aus Spalte herauslösen",
        anchor: "Aktives Fenster aus der Spalte herauslösen und einzeln trennen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte nach links verschieben",
        anchor: "Aktives Fenster beziehungsweise Spalte eine Position nach links verschieben",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte nach rechts verschieben",
        anchor: "Aktives Fenster beziehungsweise Spalte eine Position nach rechts verschieben",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_first",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte ganz nach links (Anfang)",
        anchor: "Aktuelle Spalte ganz an den Anfang ganz nach links auf dem Workspace verschieben",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_last",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte ganz nach rechts (Ende)",
        anchor: "Aktuelle Spalte ganz ans Ende ganz nach rechts auf dem Workspace verschieben",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_column_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fokus nach links wechseln",
        anchor: "Fokus auf das Fenster in der Spalte links daneben wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_column_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fokus nach rechts wechseln",
        anchor: "Fokus auf das Fenster in der Spalte rechts daneben wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_window_previous",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Zum vorherigen Fenster zurückspringen",
        anchor: "Zum zuletzt aktiven vorherigen Fenster zurückspringen Alt-Tab Fokus zurück",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_up",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Workspace nach oben wechseln",
        anchor: "Auf die darüberliegende Arbeitsfläche Workspace nach oben wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_down",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Workspace nach unten wechseln",
        anchor: "Auf die nächste darunterliegende Arbeitsfläche Workspace nach unten wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_previous",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Zum vorherigen Workspace zurück",
        anchor: "Zur zuletzt benutzten vorherigen Arbeitsfläche Workspace zurückwechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_window_workspace_up",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf Workspace darüber verschieben",
        anchor: "Aktives Fenster auf die obere Arbeitsfläche Workspace darüber mitnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_window_workspace_down",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf Workspace darunter verschieben",
        anchor: "Aktives Fenster auf die untere Arbeitsfläche Workspace darunter mitnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf linken Monitor verschieben",
        anchor: "Aktives Fenster beziehungsweise Spalte auf den linken Monitor Bildschirm schicken",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf rechten Monitor verschieben",
        anchor: "Aktives Fenster beziehungsweise Spalte auf den rechten Monitor Bildschirm schicken",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_next",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf nächsten Monitor verschieben",
        anchor: "Aktives Fenster beziehungsweise Spalte auf den nächsten anderen Monitor verschieben",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.power_off_monitors",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Monitore ausschalten (DPMS Standby)",
        anchor: "Alle Monitore Bildschirme sofort ausschalten Stromsparmodus DPMS Standby",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_area",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Bereichs-Screenshot aufnehmen",
        anchor: "Screenshot von einem ausgewählten Bereich oder Ausschnitt aufnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_screen",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Bildschirm-Screenshot aufnehmen",
        anchor: "Screenshot vom gesamten Monitor Vollbild aufnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster-Screenshot aufnehmen",
        anchor: "Screenshot nur vom aktiven fokussierten Fenster aufnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster für Screencast teilen",
        anchor: "Aktives Fenster als Screencast Bildschirmfreigabe Ziel festlegen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_monitor",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Monitor für Screencast teilen",
        anchor: "Aktuellen Monitor als Screencast Bildschirmfreigabe Ziel festlegen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_clear",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Screencast-Ziel leeren",
        anchor: "Screencast Bildschirmfreigabe Ziel entfernen und beenden",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.reload_config",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri-Konfiguration neu laden",
        anchor: "Niri Window-Manager Konfiguration KDL live neu laden",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "shell.reload",
        domain: VectorOsDomain::NiriWayland,
        title_de: "AGS4 / Astal Desktop-Shell neu laden",
        anchor: "AGS Astal Desktop-Shell Topbar Pill Omni-Bar neu laden neustarten reload",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.hotkey_overlay",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri Tastenkürzel anzeigen",
        anchor: "Niri Tastenkürzel Shortcuts Hotkey-Übersicht Hilfe einblenden",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "wayland.color_picker",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Wayland Farbwähler (Pipette)",
        anchor: "Farbwähler Pipette Farbcode Hex vom Bildschirm aufnehmen in Zwischenablage kopieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "wayland.list_windows",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Offene Wayland-Fenster anzeigen",
        anchor: "Welche Fenster sind gerade offen alle offenen Programme auflisten",
        is_readonly: true,
    },
    // ── PipeWire Audio & Routing ───────────────────────────────────────────
    VectorOsSpec {
        id: "pw.mic_mute_toggle",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon stummschalten / aktivieren",
        anchor: "Mikrofon stummschalten muten oder wieder freischalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.mic_mute_on",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon stummschalten",
        anchor: "Mikrofon sofort stumm schalten ausschalten ausmachen mute",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.mic_unmute",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon freischalten",
        anchor: "Mikrofon Stummschaltung aufheben wieder laut und aktiv schalten unmute",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.sink_mute_toggle",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Ton / Ausgabe stummschalten",
        anchor: "System Audio Ton Lautsprecher stummschalten oder wieder einschalten mute",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.cycle_sink",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Audio-Ausgabegerät wechseln",
        anchor: "Audio Ausgang wechseln zwischen Lautsprecher Kopfhörer und Headset umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.cycle_source",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon / Eingabegerät wechseln",
        anchor: "Mikrofon Eingabegerät wechseln zum nächsten Mikrofon umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_low_latency",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Studio-Latenz (128 Samples)",
        anchor: "PipeWire Audio Puffer Quantum auf niedrige Studio-Latenz 128 Samples für DAW Musikproduktion stellen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_auto",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Latenz auf Standard (Auto)",
        anchor: "PipeWire Audio Puffergröße Quantum zurück auf Automatik Standard zurücksetzen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_high_buffer",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Stabil-Puffer (1024 Samples)",
        anchor: "PipeWire Audio Puffer Quantum auf hohen stabilen Wert 1024 Samples gegen Knacken und Aussetzer erhöhen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.status",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Audio-Status",
        anchor: "PipeWire Audio Status Ausgabegerät Mikrofon Lautstärke Sample-Rate und Latenz anzeigen",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "pw.active_streams",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Aktive PipeWire Audio- & Sensor-Streams",
        anchor: "Welche Apps und Programme spielen gerade Ton ab oder nutzen Mikrofon Kamera oder Bildschirmfreigabe",
        is_readonly: true,
    },
    // ── MPRIS Mediensteuerung ──────────────────────────────────────────────
    VectorOsSpec {
        id: "media.play_pause",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Medienwiedergabe Play / Pause",
        anchor: "Musik oder Video im Medienplayer pausieren anhalten oder Wiedergabe fortsetzen abspielen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.next_track",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Nächster Titel (Skip)",
        anchor: "Zum nächsten Lied Song Track im Medienplayer weiterspringen überspringen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.prev_track",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Vorheriger Titel",
        anchor: "Zum vorherigen Lied Song Track im Medienplayer zurückspringen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.now_playing",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Aktueller Titel (Now Playing)",
        anchor: "Welcher Song welches Lied oder Video läuft gerade im Medienplayer",
        is_readonly: true,
    },
    // ── Display & System Telemetry ─────────────────────────────────────────
    VectorOsSpec {
        id: "display.brightness_status",
        domain: VectorOsDomain::DisplaySystem,
        title_de: "Monitor-Helligkeit anzeigen",
        anchor: "Welche Helligkeit Prozentwert haben meine Monitore Bildschirme aktuell DDC Display Helligkeitsstatus",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "system.temperatures",
        domain: VectorOsDomain::DisplaySystem,
        title_de: "System- und Hardware-Temperaturen anzeigen",
        anchor: "Wie hoch ist die CPU GPU NVMe Temperatur Grad Celsius Sensoren Wärme Hitze im System",
        is_readonly: true,
    },
];

pub fn find_spec(id: &str) -> Option<&'static VectorOsSpec> {
    VECTOR_OS_SPECS.iter().find(|s| s.id == id)
}

/// Returns `(id, anchor)` pairs for Stage-1 vector routing.
/// Excludes explicit `mic_mute_on` / `mic_unmute` (available via structured LLM tool-calls)
/// so antonym pairs don't collide in dense embedding space against `pw.mic_mute_toggle`.
pub fn anchors_all() -> Vec<(&'static str, &'static str)> {
    VECTOR_OS_SPECS
        .iter()
        .filter(|s| !matches!(s.id, "pw.mic_mute_on" | "pw.mic_unmute"))
        .map(|s| (s.id, s.anchor))
        .collect()
}

/// Parses structured LLM tool calls: `[ACTION:vec_os <id>]`, `[ACTION:pipewire <id>]`, `[ACTION:niri <id>]`.
pub fn parse_vector_os_tool_call(cmd_trimmed: &str) -> Option<&'static VectorOsSpec> {
    let mut parts = cmd_trimmed.split_whitespace();
    let prefix = parts.next()?.to_lowercase();
    let arg = parts.next()?.trim();
    match prefix.as_str() {
        "vec_os" => find_spec(arg),
        "pipewire" | "pw" => find_spec(arg).or_else(|| find_spec(&format!("pw.{}", arg))),
        "niri" => find_spec(arg).or_else(|| find_spec(&format!("niri.{}", arg))),
        "shell" | "ags" | "astal" => {
            let norm = if arg.eq_ignore_ascii_case("restart") {
                "reload"
            } else {
                arg
            };
            find_spec(norm).or_else(|| find_spec(&format!("shell.{}", norm)))
        }
        "media_ctrl" => find_spec(arg).or_else(|| find_spec(&format!("media.{}", arg))),
        _ => None,
    }
}
