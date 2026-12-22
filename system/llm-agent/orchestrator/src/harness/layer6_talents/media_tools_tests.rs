use super::*;

#[test]
fn parses_media_convert_and_screenshot() {
    assert_eq!(
        MediaToolsIntent::parse_tool("media convert ~/Pictures/raw.png | webp"),
        Some(MediaToolsIntent::Convert {
            input_path: "~/Pictures/raw.png".into(),
            target_ext: "webp".into(),
        })
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("media convert foo.png | exe"),
        None
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("screenshot window"),
        Some(MediaToolsIntent::Screenshot("window".into()))
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("speak stop"),
        Some(MediaToolsIntent::SpeakStop)
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("stop speak"),
        Some(MediaToolsIntent::SpeakStop)
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("speak selection"),
        Some(MediaToolsIntent::SpeakSelection)
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("speak Hallo Welt"),
        Some(MediaToolsIntent::Speak("Hallo Welt".into()))
    );
}

#[test]
fn avoids_clobbering_existing_output() {
    let p = Path::new("/tmp/nonexistent_balonix_media_dir/image.png");
    let out = non_clobbering_output_path(p, "webp");
    assert!(out.ends_with("image.webp"));
}

#[test]
fn parses_batch_and_organize_intents() {
    assert_eq!(
        MediaToolsIntent::parse_tool("media batch ~/Pictures/Export | webp max_width=1920"),
        Some(MediaToolsIntent::BatchConvert {
            dir_path: "~/Pictures/Export".into(),
            target_ext: "webp".into(),
            max_width: Some(1920),
            max_mb: None,
        })
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("media batch ~/Videos | mp4 max_mb=10"),
        Some(MediaToolsIntent::BatchConvert {
            dir_path: "~/Videos".into(),
            target_ext: "mp4".into(),
            max_width: None,
            max_mb: Some(10),
        })
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("organize preview ~/Downloads"),
        Some(MediaToolsIntent::OrganizePreview {
            dir_path: "~/Downloads".into()
        })
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("organize apply ~/Downloads"),
        Some(MediaToolsIntent::OrganizeApply {
            dir_path: "~/Downloads".into()
        })
    );
    assert_eq!(
        MediaToolsIntent::parse_tool("organize undo"),
        Some(MediaToolsIntent::OrganizeUndo)
    );
}

#[test]
fn organize_preview_apply_and_undo_roundtrip() {
    let tmp = std::env::temp_dir().join(format!("balonix-org-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let inbox = tmp.join("Inbox");
    fs::create_dir_all(&inbox).unwrap();
    fs::write(inbox.join("foto.png"), b"png").unwrap();
    fs::write(inbox.join("rechnung.pdf"), b"pdf").unwrap();
    fs::write(inbox.join(".hidden"), b"ignore").unwrap();

    let home = tmp.to_string_lossy().to_string();
    let inbox_str = inbox.to_string_lossy().to_string();

    // Preview leaves files untouched
    let preview = execute_media_tools_intent(
        &home,
        &MediaToolsIntent::OrganizePreview {
            dir_path: inbox_str.clone(),
        },
    )
    .unwrap();
    assert!(preview.contains("Bilder/"));
    assert!(preview.contains("PDFs/"));
    assert!(inbox.join("foto.png").exists());

    // Apply moves files cleanly
    let prev_xdg = std::env::var_os("XDG_DATA_HOME");
    std::env::set_var("XDG_DATA_HOME", tmp.join("xdg_data"));
    let applied = execute_media_tools_intent(
        &home,
        &MediaToolsIntent::OrganizeApply {
            dir_path: inbox_str,
        },
    )
    .unwrap();
    assert!(applied.contains("2 Datei(en)"));
    assert!(!inbox.join("foto.png").exists());
    assert!(inbox.join("Bilder/foto.png").exists());
    assert!(inbox.join("PDFs/rechnung.pdf").exists());
    assert!(inbox.join(".hidden").exists());

    // Undo restores original locations
    let undone = execute_media_tools_intent(&home, &MediaToolsIntent::OrganizeUndo).unwrap();
    assert!(undone.contains("2 Datei(en)"));
    assert!(inbox.join("foto.png").exists());
    assert!(inbox.join("rechnung.pdf").exists());

    match prev_xdg {
        Some(v) => std::env::set_var("XDG_DATA_HOME", v),
        None => std::env::remove_var("XDG_DATA_HOME"),
    }
    let _ = fs::remove_dir_all(&tmp);
}
