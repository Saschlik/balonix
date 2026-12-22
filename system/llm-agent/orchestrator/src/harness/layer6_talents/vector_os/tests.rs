use super::exec::{pick_next_pw_endpoint, PwEndpoint};
use super::*;
use std::collections::HashSet;

#[test]
fn specs_have_unique_ids_and_non_empty_anchors() {
    let mut seen = HashSet::new();
    for spec in VECTOR_OS_SPECS {
        assert!(seen.insert(spec.id), "duplicate vector_os id: {}", spec.id);
        assert!(
            !spec.title_de.trim().is_empty(),
            "empty title for {}",
            spec.id
        );
        assert!(
            spec.anchor.trim().len() >= 15,
            "anchor too short for {}",
            spec.id
        );
    }
}

#[test]
fn parses_structured_tool_calls() {
    assert_eq!(
        parse_vector_os_tool_call("vec_os niri.floating_toggle").map(|s| s.id),
        Some("niri.floating_toggle")
    );
    assert_eq!(
        parse_vector_os_tool_call("pipewire mic_mute_toggle").map(|s| s.id),
        Some("pw.mic_mute_toggle")
    );
    assert_eq!(
        parse_vector_os_tool_call("niri overview_toggle").map(|s| s.id),
        Some("niri.overview_toggle")
    );
    assert_eq!(
        parse_vector_os_tool_call("media_ctrl next_track").map(|s| s.id),
        Some("media.next_track")
    );
    assert_eq!(
        parse_vector_os_tool_call("shell reload").map(|s| s.id),
        Some("shell.reload")
    );
    assert_eq!(
        parse_vector_os_tool_call("ags reload").map(|s| s.id),
        Some("shell.reload")
    );
    assert_eq!(
        parse_vector_os_tool_call("ags restart").map(|s| s.id),
        Some("shell.reload")
    );
    assert_eq!(
        parse_vector_os_tool_call("vec_os shell.reload").map(|s| s.id),
        Some("shell.reload")
    );
    assert!(find_spec("shell.reload").is_some());
    assert!(parse_vector_os_tool_call("unknown foo").is_none());
}

#[test]
fn parses_pw_dump_endpoints_and_active_streams() {
    let sample = r#"[
        {"id": 42, "type": "PipeWire:Interface:Node", "info": {"state": "idle", "props": {"media.class": "Audio/Sink", "node.name": "alsa_out_1", "node.description": "USB DAC"}}},
        {"id": 55, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Audio/Sink", "node.name": "bluez_out_2", "node.description": "Bluetooth Headphones"}}},
        {"id": 88, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Output/Audio", "application.name": "Spotify"}}},
        {"id": 91, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Audio", "application.name": "Discord"}}},
        {"id": 99, "type": "PipeWire:Interface:Node", "info": {"state": "suspended", "props": {"media.class": "Stream/Input/Audio", "application.name": "IdleApp"}}}
    ]"#;

    let sinks = parse_pw_dump_endpoints(sample, "Audio/Sink");
    assert_eq!(sinks.len(), 2);
    assert_eq!(sinks[0].id, 42);
    assert_eq!(sinks[1].description, "Bluetooth Headphones");

    let streams = parse_pw_dump_active_streams(sample);
    assert_eq!(streams.playback, vec!["Spotify"]);
    assert_eq!(streams.capture_mic, vec!["Discord"]);
    assert!(streams.capture_video.is_empty());
}

#[test]
fn formats_niri_windows_grouped_by_output() {
    let wins = r#"[
        {"id": 1, "app_id": "firefox", "title": "Docs", "workspace_id": 10, "is_focused": true},
        {"id": 2, "app_id": "ghostty", "title": "shell", "workspace_id": 20, "is_focused": false}
    ]"#;
    let ws = r#"[
        {"id": 10, "output": "OUT-A"},
        {"id": 20, "output": "OUT-B"}
    ]"#;
    let out = format_niri_windows_summary(wins, ws);
    assert!(out.contains("OUT-A (1)"));
    assert!(out.contains("`firefox` — Docs (aktiv)"));
    assert!(out.contains("OUT-B (1)"));
    assert!(out.contains("`ghostty`"));
}

#[test]
fn parses_niri_focused_window_state_for_idempotent_actions() {
    // kein fokussiertes Fenster bzw. kaputtes JSON -> Zustand unbekannt
    assert!(parse_niri_focused_window("{}").is_none());
    assert!(parse_niri_focused_window("kaputt").is_none());

    let tiled = parse_niri_focused_window(
        r#"{"id":31,"title":"Herdr","app_id":"herdr-app","is_floating":false}"#,
    )
    .expect("tiled window");
    assert!(!tiled.is_floating);
    assert_eq!(tiled.fullscreen_mode, None);
    assert!(!tiled.is_fullscreen());

    let floating =
        parse_niri_focused_window(r#"{"id":7,"is_floating":true,"fullscreen_mode":"fullscreen"}"#)
            .expect("floating fullscreen");
    assert!(floating.is_floating);
    assert!(floating.is_fullscreen());

    // maximiert ist kein echtes Vollbild
    let maximized =
        parse_niri_focused_window(r#"{"id":8,"is_floating":false,"fullscreen_mode":"maximized"}"#)
            .expect("maximized");
    assert!(!maximized.is_fullscreen());
}

#[test]
fn cycle_pw_endpoint_picks_first_device_when_current_is_unknown() {
    let eps = vec![
        PwEndpoint {
            id: 10,
            description: "First".into(),
        },
        PwEndpoint {
            id: 20,
            description: "Second".into(),
        },
    ];
    assert_eq!(pick_next_pw_endpoint(&eps, None).unwrap().id, 10);
    assert_eq!(pick_next_pw_endpoint(&eps, Some(999)).unwrap().id, 10);
    assert_eq!(pick_next_pw_endpoint(&eps, Some(10)).unwrap().id, 20);
    assert_eq!(pick_next_pw_endpoint(&eps, Some(20)).unwrap().id, 10);
    assert!(pick_next_pw_endpoint(&[], None).is_none());
}
