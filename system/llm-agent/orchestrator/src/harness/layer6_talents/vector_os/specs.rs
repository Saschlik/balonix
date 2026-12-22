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
/// Anchors are kept short and discriminative (no shared boilerplate prose)
/// so dense embeddings separate operations and antonym pairs as cleanly as possible.
pub const VECTOR_OS_SPECS: &[VectorOsSpec] = &[
    // ── Wayland / Niri Compositor ──────────────────────────────────────────
    VectorOsSpec {
        id: "niri.overview_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri Übersicht (Exposé) umschalten",
        anchor: "Übersicht Exposé Workspace-Galerie umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster schwebend (Floating / Tiling) umschalten",
        anchor: "Floating Tiling freischwebend umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_on",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster schwebend machen (Floating an)",
        anchor: "Floating aktivieren loslösen schwebend",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.floating_off",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster ins Tiling andocken (Floating aus)",
        anchor: "Tiling andocken fest einordnen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.tabbed_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte als Tabs (Tabbed-Modus) umschalten",
        anchor: "Tabbed-Modus Tab-Ansicht Spalte umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild umschalten",
        anchor: "Vollbildmodus Fullscreen umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_on",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild einschalten (an)",
        anchor: "Vollbild aktivieren einschalten starten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.fullscreen_off",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Vollbild verlassen (aus)",
        anchor: "Vollbild beenden verlassen normal",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.windowed_fullscreen_toggle",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster-Vollbild (Fake Fullscreen) umschalten",
        anchor: "Fake-Fullscreen Fenster-Vollbild Spalte",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.maximize_column",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte maximieren",
        anchor: "Spalte volle Breite maximieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.expand_column_available",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte auf freien Platz ausdehnen",
        anchor: "Restplatz ausfüllen Spalte ausdehnen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.center_column",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte zentrieren",
        anchor: "Spalte mittig horizontal zentrieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.center_visible_columns",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Alle sichtbaren Spalten zentrieren",
        anchor: "Alle sichtbaren Spalten zentrieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.switch_preset_width",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spaltenbreite-Preset wechseln",
        anchor: "Preset-Breite Drittel Zweidrittel durchschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_wider",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte breiter machen",
        anchor: "Spalte verbreitern größer breiter",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_narrower",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte schmaler machen",
        anchor: "Spalte verschmälern kleiner schmaler",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.column_half",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte auf halbe Bildschirmbreite (50 %)",
        anchor: "Halbe Breite fünfzig Prozent 50%",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.consume_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Nachbarfenster in Spalte stapeln",
        anchor: "Nachbarfenster hineinziehen zusammen stapeln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.expel_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster aus Spalte herauslösen",
        anchor: "Fenster herauslösen einzeln trennen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte nach links verschieben",
        anchor: "Links verschieben Spalte umordnen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte nach rechts verschieben",
        anchor: "Rechts verschieben Spalte umordnen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_first",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte ganz nach links (Anfang)",
        anchor: "Anfang erste Position ganz links",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_last",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Spalte ganz nach rechts (Ende)",
        anchor: "Ende letzte Position ganz rechts",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_column_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fokus nach links wechseln",
        anchor: "Fokus links Nachbarspalte aktivieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_column_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fokus nach rechts wechseln",
        anchor: "Fokus rechts Nachbarspalte aktivieren",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.focus_window_previous",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Zum vorherigen Fenster zurückspringen",
        anchor: "Vorheriges Fenster Alt-Tab zurückspringen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_up",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Workspace nach oben wechseln",
        anchor: "Workspace oben darüber wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_down",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Workspace nach unten wechseln",
        anchor: "Workspace unten darunter wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.workspace_previous",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Zum vorherigen Workspace zurück",
        anchor: "Vorheriger Workspace zurückwechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_window_workspace_up",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf Workspace darüber verschieben",
        anchor: "Fenster mitnehmen oberer Workspace",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_window_workspace_down",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf Workspace darunter verschieben",
        anchor: "Fenster mitnehmen unterer Workspace",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_left",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf linken Monitor verschieben",
        anchor: "Senden linker Monitor Bildschirm",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_right",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf rechten Monitor verschieben",
        anchor: "Senden rechter Monitor Bildschirm",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.move_column_monitor_next",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster auf nächsten Monitor verschieben",
        anchor: "Senden nächster Monitor Bildschirm",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.power_off_monitors",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Monitore ausschalten (DPMS Standby)",
        anchor: "DPMS Standby Monitore ausschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_area",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Bereichs-Screenshot aufnehmen",
        anchor: "Screenshot Bereich Ausschnitt wählen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_screen",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Bildschirm-Screenshot aufnehmen",
        anchor: "Screenshot ganzer Bildschirm Monitor",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.screenshot_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster-Screenshot aufnehmen",
        anchor: "Screenshot einzelnes aktives Fenster",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_window",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Fenster für Screencast teilen",
        anchor: "Screencast Fenster freigeben teilen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_monitor",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Monitor für Screencast teilen",
        anchor: "Screencast Monitor Bildschirm teilen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.cast_clear",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Screencast-Ziel leeren",
        anchor: "Screencast Bildschirmfreigabe stoppen beenden",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.reload_config",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri-Konfiguration neu laden",
        anchor: "Niri KDL Konfiguration reload",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "shell.reload",
        domain: VectorOsDomain::NiriWayland,
        title_de: "AGS4 / Astal Desktop-Shell neu laden",
        anchor: "AGS Astal Topbar Shell neustarten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "niri.hotkey_overlay",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Niri Tastenkürzel anzeigen",
        anchor: "Tastenkürzel Shortcuts Hotkey-Übersicht anzeigen",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "wayland.color_picker",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Wayland Farbwähler (Pipette)",
        anchor: "Farbwähler Pipette Hex-Code aufnehmen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "wayland.list_windows",
        domain: VectorOsDomain::NiriWayland,
        title_de: "Offene Wayland-Fenster anzeigen",
        anchor: "Offene Fenster Liste abfragen",
        is_readonly: true,
    },
    // ── PipeWire Audio & Routing ───────────────────────────────────────────
    VectorOsSpec {
        id: "pw.mic_mute_toggle",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon stummschalten / aktivieren",
        anchor: "Mikrofon Mute umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.mic_mute_on",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon stummschalten",
        anchor: "Mikrofon stumm ausschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.mic_unmute",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon freischalten",
        anchor: "Mikrofon freischalten unmute laut",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.sink_mute_toggle",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Ton / Ausgabe stummschalten",
        anchor: "Lautsprecher Ausgabe Ton Mute umschalten",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.cycle_sink",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Audio-Ausgabegerät wechseln",
        anchor: "Ausgabegerät Kopfhörer Lautsprecher wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.cycle_source",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Mikrofon / Eingabegerät wechseln",
        anchor: "Mikrofon-Quelle Eingabegerät wechseln",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_low_latency",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Studio-Latenz (128 Samples)",
        anchor: "PipeWire Quantum 128 Samples Low-Latency DAW",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_auto",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Latenz auf Standard (Auto)",
        anchor: "PipeWire Quantum Automatik Standard",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.quantum_high_buffer",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Stabil-Puffer (1024 Samples)",
        anchor: "PipeWire Quantum 1024 Samples Stabil-Puffer",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "pw.status",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "PipeWire Audio-Status",
        anchor: "PipeWire Status Sample-Rate Latenz anzeigen",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "pw.active_streams",
        domain: VectorOsDomain::PipeWireAudio,
        title_de: "Aktive PipeWire Audio- & Sensor-Streams",
        anchor: "Aktive Audio Mikrofon Kamera Streams",
        is_readonly: true,
    },
    // ── MPRIS Mediensteuerung ──────────────────────────────────────────────
    VectorOsSpec {
        id: "media.play_pause",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Medienwiedergabe Play / Pause",
        anchor: "Wiedergabe Play Pause fortsetzen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.next_track",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Nächster Titel (Skip)",
        anchor: "Nächster Titel Skip weiterspringen",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.prev_track",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Vorheriger Titel",
        anchor: "Vorheriger Titel zurückspringen Replay",
        is_readonly: false,
    },
    VectorOsSpec {
        id: "media.now_playing",
        domain: VectorOsDomain::MediaMpris,
        title_de: "Aktueller Titel (Now Playing)",
        anchor: "Aktueller Song Now Playing abfragen",
        is_readonly: true,
    },
    // ── Display & System Telemetry ─────────────────────────────────────────
    VectorOsSpec {
        id: "display.brightness_status",
        domain: VectorOsDomain::DisplaySystem,
        title_de: "Monitor-Helligkeit anzeigen",
        anchor: "Helligkeitsstatus Monitor-Prozent abfragen",
        is_readonly: true,
    },
    VectorOsSpec {
        id: "system.temperatures",
        domain: VectorOsDomain::DisplaySystem,
        title_de: "System- und Hardware-Temperaturen anzeigen",
        anchor: "CPU GPU NVMe Temperatur Sensoren",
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
