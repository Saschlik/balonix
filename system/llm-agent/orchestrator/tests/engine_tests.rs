use balonixos_orchestrator::engine::context::{
    reciprocal_rank_fusion, ContextBudget, ContextManager, ContextSlice, SliceKind,
};
use balonixos_orchestrator::engine::ipc::{IpcFrameHeader, IpcMsgType, IpcPacket, IPC_MAGIC};
use balonixos_orchestrator::engine::react::ReActEngine;
use balonixos_orchestrator::engine::shm::SharedMemoryRing;
use balonixos_orchestrator::engine::tools::SecureFileHarness;
use serde_json::json;
use std::borrow::Cow;

#[test]
fn test_shm_ring_write_and_read() {
    let shm_name = format!("/balonix_test_shm_{}", std::process::id());
    let shm = SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true)
        .expect("Failed to create test SHM ring");

    let test_data = b"Hello BalonixOS Zero-Copy Shared Memory!";
    let offset = shm.write_slot(5, test_data).expect("write_slot failed");

    let (hdr, payload) = shm.read_slot(offset).expect("read_slot failed");
    assert_eq!(hdr.slot_magic, 0x534C4F54);
    assert_eq!(hdr.slot_type, 5);
    assert_eq!(hdr.payload_len as usize, test_data.len());
    assert_eq!(&payload, test_data);

    shm.advance_tail((hdr.payload_len as u64) + 16);
}

#[test]
fn test_ipc_frame_header_roundtrip() {
    let hdr = IpcFrameHeader {
        magic: IPC_MAGIC,
        msg_type: IpcMsgType::UserQuery as u16,
        flags: 1, // SHM enabled
        payload_len: 256,
        shm_offset: 4096,
    };

    let bytes = hdr.to_bytes();
    assert_eq!(bytes.len(), IpcFrameHeader::SIZE);

    let decoded = IpcFrameHeader::from_bytes(&bytes).expect("Header decode failed");
    assert_eq!(decoded.magic, IPC_MAGIC);
    assert_eq!(decoded.msg_type, IpcMsgType::UserQuery as u16);
    assert_eq!(decoded.flags, 1);
    assert_eq!(decoded.payload_len, 256);
    assert_eq!(decoded.shm_offset, 4096);
}

#[test]
fn test_ipc_packet_json_serialization() {
    let data = json!({
        "stage": 3,
        "query": "Install blender",
        "action": "install"
    });

    let pkt = IpcPacket::new_json(IpcMsgType::StageTransition, &data)
        .expect("Failed to build JSON packet");
    assert_eq!(pkt.msg_type, IpcMsgType::StageTransition);

    let decoded: serde_json::Value = pkt.decode_json().expect("Failed to decode JSON packet");
    assert_eq!(decoded["stage"], 3);
    assert_eq!(decoded["action"], "install");
}

#[test]
fn test_react_safety_gate_blocks_secrets_and_platform() {
    use balonixos_orchestrator::engine::error::EngineError;

    // 1. Direct unauthorized tool call targeting Level 0 secrets
    let res_secrets = ReActEngine::verify_safety_gate(
        "read_file",
        &json!({ "path": "level0-secrets/agenix/keys.age" }),
    );
    match res_secrets {
        Err(EngineError::Safety(msg)) => {
            assert!(
                msg.contains("Level 0 Secrets") || msg.contains("forbidden"),
                "Expected Level 0 Secrets violation message, got: {}",
                msg
            );
        }
        Ok(_) => panic!("Safety gate failed to block unauthorized access to level0-secrets!"),
        Err(other) => panic!("Expected EngineError::Safety, got {:?}", other),
    }

    // 2. Direct unauthorized tool call targeting Platform 1 foundation
    let res_platform = ReActEngine::verify_safety_gate(
        "write_file",
        &json!({ "target": "platform/boot/kernel.nix", "content": "corrupted" }),
    );
    match res_platform {
        Err(EngineError::Safety(msg)) => {
            assert!(
                msg.contains("Platform 1") || msg.contains("forbidden"),
                "Expected Platform 1 violation message, got: {}",
                msg
            );
        }
        Ok(_) => panic!("Safety gate failed to block unauthorized write to platform/!"),
        Err(other) => panic!("Expected EngineError::Safety, got {:?}", other),
    }

    // 3. Unauthorized access to /run/agenix decrypted runtime credentials
    let res_agenix = ReActEngine::verify_safety_gate(
        "read_file",
        &json!({ "file_path": "/run/agenix/user_key" }),
    );
    match res_agenix {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("forbidden"));
        }
        Ok(_) => panic!("Safety gate failed to block /run/agenix access!"),
        Err(other) => panic!("Expected EngineError::Safety, got {:?}", other),
    }

    // 4. Authorized Level 3 / user space tool call MUST succeed
    let res_authorized = ReActEngine::verify_safety_gate(
        "apply_theme",
        &json!({ "theme_path": "experience/theme.json", "primary": "#1e88e5" }),
    );
    assert!(
        res_authorized.is_ok(),
        "Safety gate falsely blocked authorized Level-3 operation: {:?}",
        res_authorized.err()
    );
}

#[test]
fn test_context_slice_budget_truncation() {
    let long_text = "A".repeat(500);
    let mut slice = ContextSlice::new(SliceKind::AmbientSelection, Cow::Owned(long_text), 50); // 50 tokens = ~200 chars
    slice.truncate_to_budget();

    assert!(slice.content.len() <= 230); // ~200 chars + "… [truncated]"
    assert!(slice.content.contains("… [truncated]"));
}

#[test]
fn test_secret_shield_on_context_slices() {
    let mut mgr = ContextManager::new(ContextBudget::default());

    // 1. Password manager focused -> Selection slice shielded!
    mgr.add_ambient_selection("KeePassXC", Some("super_secret_master_password"));
    let prompt = mgr.render_prompt().expect("Render prompt failed");

    assert!(!prompt.contains("super_secret_master_password"));
    assert!(prompt.contains("<secret_shield>Gesperrt"));

    // 2. Normal window focused -> Selection slice included
    let mut mgr_normal = ContextManager::new(ContextBudget::default());
    mgr_normal.add_ambient_selection("ghostty", Some("cargo build --release"));
    let normal_prompt = mgr_normal.render_prompt().expect("Render prompt failed");

    assert!(normal_prompt.contains("cargo build --release"));
    assert!(mgr_normal.is_context_tainted());
}

#[test]
fn test_reciprocal_rank_fusion_rrf_scoring() {
    // Lexical matches
    let lexical = vec![
        ("blender".to_string(), 1),
        ("inkscape".to_string(), 2),
        ("kdenlive".to_string(), 3),
    ];
    // Vector embedding matches
    let vector = vec![
        ("kdenlive".to_string(), 1),
        ("blender".to_string(), 2),
        ("gimp".to_string(), 3),
    ];

    let fused = reciprocal_rank_fusion(&lexical, &vector, 60);
    // "blender" has rank 1 in lexical (1/61) + rank 2 in vector (1/62) = ~0.0325
    // "kdenlive" has rank 3 in lexical (1/63) + rank 1 in vector (1/61) = ~0.0322
    assert_eq!(fused[0].0, "blender");
    assert_eq!(fused[1].0, "kdenlive");
    assert!(fused[0].1 > fused[1].1);
}

#[test]
fn test_shadow_buffer_separation() {
    let raw = "Ich werde nun das Niri-Fenster kacheln. [ACTION:niri_window_action {\"action\": \"tile\"}] Vorgang läuft.";
    let (clean_thought, action_opt) = ReActEngine::extract_action_and_clean_thought(raw);

    assert!(!clean_thought.contains("[ACTION:"));
    assert!(!clean_thought.contains("niri_window_action"));
    assert_eq!(
        clean_thought,
        "Ich werde nun das Niri-Fenster kacheln. Vorgang läuft."
    );

    let (tool, params) = action_opt.expect("Expected extracted action");
    assert_eq!(tool, "niri_window_action");
    assert_eq!(params["action"], "tile");
}

#[test]
fn test_react_safety_gate_platform_traversal_and_ssh() {
    // 1. Platform direct
    let err_platform =
        ReActEngine::verify_safety_gate("tile", &json!({ "path": "platform/boot/kernel.nix" }));
    assert!(err_platform.is_err());

    // 2. Traversal into platform
    let err_traversal = ReActEngine::verify_safety_gate(
        "write",
        &json!({ "target": "configs/../../platform/disko" }),
    );
    assert!(err_traversal.is_err());

    // 3. /etc/ssh/agenix_ed25519
    let err_agenix =
        ReActEngine::verify_safety_gate("cat", &json!({ "key": "/etc/ssh/agenix_ed25519" }));
    assert!(err_agenix.is_err());

    // 4. ~/.ssh and ~/.gnupg and ~/.password-store
    let err_ssh = ReActEngine::verify_safety_gate("read", &json!({ "path": "~/.ssh/id_rsa" }));
    assert!(err_ssh.is_err());

    let err_gpg =
        ReActEngine::verify_safety_gate("read", &json!({ "path": "~/.gnupg/secring.gpg" }));
    assert!(err_gpg.is_err());

    let err_pwd =
        ReActEngine::verify_safety_gate("read", &json!({ "path": "~/.password-store/creds.gpg" }));
    assert!(err_pwd.is_err());

    // 5. Safe target must pass
    let safe =
        ReActEngine::verify_safety_gate("theme", &json!({ "file": "experience/theme.json" }));
    assert!(safe.is_ok());
}

#[test]
fn test_sliding_window_fifo_pruning_drops_oldest() {
    let history = "Step 1: Thought: First action.\nAction: a1 {}\nObservation: done1\n\
Step 2: Thought: Second action.\nAction: a2 {}\nObservation: done2\n\
Step 3: Thought: Third action.\nAction: a3 {}\nObservation: done3";

    // Set a small budget (25 tokens = ~100 chars) that cannot fit all 3 steps
    let mut slice = ContextSlice::new(SliceKind::ReActHistory, Cow::Borrowed(history), 25);
    slice.prune_fifo_to_budget();

    // The oldest step (Step 1) must be dropped!
    assert!(!slice.content.contains("Step 1:"));
    // The newest step (Step 3) must be preserved!
    assert!(slice.content.contains("Step 3:"));
    assert!(slice.content.contains("FIFO-Pruning"));
}

#[test]
fn test_shm_explicit_fchmod_0600() {
    let shm_name = format!("/balonix_perm_test_{}", std::process::id());
    let shm =
        SharedMemoryRing::create_or_open(&shm_name, 1024 * 64, true).expect("SHM creation failed");

    let c_name = std::ffi::CString::new(shm_name.as_str()).unwrap();
    let fd = unsafe { libc::shm_open(c_name.as_ptr(), libc::O_RDONLY, 0) };
    assert!(fd >= 0);

    let mut stat_buf: libc::stat = unsafe { std::mem::zeroed() };
    let res = unsafe { libc::fstat(fd, &mut stat_buf) };
    unsafe { libc::close(fd) };

    assert_eq!(res, 0);
    // User RW: 0o600
    assert_eq!(stat_buf.st_mode & 0o777, 0o600);
    drop(shm);
}

#[test]
fn test_ipc_max_payload_cap_16mib() {
    use balonixos_orchestrator::engine::ipc::IPC_MAX_FRAME_SIZE;
    assert_eq!(IPC_MAX_FRAME_SIZE, 16 * 1024 * 1024);

    let overflow_len = (17 * 1024 * 1024) as u32;
    assert!(overflow_len as usize > IPC_MAX_FRAME_SIZE);
}

#[tokio::test]
async fn test_broadcast_streaming_multi_client() {
    use tokio::sync::broadcast;

    let (tx, mut rx1) = broadcast::channel::<IpcPacket>(128);
    let mut rx2 = tx.subscribe();

    // Stream 5 tokens rapidly (simulating 16ms / 60Hz frame cadence)
    for i in 1..=5 {
        let token_data = json!({ "token": format!("tok_{}", i), "seq": i });
        let pkt = IpcPacket::new_json(IpcMsgType::StreamToken, &token_data).unwrap();
        let _ = tx.send(pkt);
    }

    // Both clients must receive all 5 tokens sequentially without dropped frames
    for i in 1..=5 {
        let p1 = rx1.recv().await.expect("rx1 failed");
        let p2 = rx2.recv().await.expect("rx2 failed");

        let d1: serde_json::Value = p1.decode_json().unwrap();
        let d2: serde_json::Value = p2.decode_json().unwrap();

        assert_eq!(d1["token"], format!("tok_{}", i));
        assert_eq!(d2["token"], format!("tok_{}", i));
    }
}

#[test]
fn test_o_nofollow_symlink_rejection_read_and_write() {
    let pid = std::process::id();
    let temp_dir = std::env::temp_dir();
    let real_file = temp_dir.join(format!("balonix_real_target_{}.txt", pid));
    let symlink_file = temp_dir.join(format!("balonix_symlink_{}.txt", pid));

    // Cleanup previous runs if any
    let _ = std::fs::remove_file(&real_file);
    let _ = std::fs::remove_file(&symlink_file);

    // 1. Write regular file via SecureFileHarness
    SecureFileHarness::secure_write(&real_file, "original content")
        .expect("Write regular file failed");
    let content = SecureFileHarness::secure_read(&real_file).expect("Read regular file failed");
    assert_eq!(content, "original content");

    // 2. Create a symlink pointing to the real file
    std::os::unix::fs::symlink(&real_file, &symlink_file).expect("Failed to create test symlink");

    // 3. Attempting to read through symlink must be blocked by O_NOFOLLOW
    let read_err = SecureFileHarness::secure_read(&symlink_file);
    assert!(
        read_err.is_err(),
        "Expected O_NOFOLLOW to block read on symlink"
    );

    // 4. Attempting to write through symlink must be blocked by O_NOFOLLOW
    let write_err = SecureFileHarness::secure_write(&symlink_file, "hijacked content");
    assert!(
        write_err.is_err(),
        "Expected O_NOFOLLOW to block write on symlink"
    );

    // Real file must remain unmodified
    let content_after = std::fs::read_to_string(&real_file).unwrap();
    assert_eq!(content_after, "original content");

    // Cleanup
    let _ = std::fs::remove_file(&real_file);
    let _ = std::fs::remove_file(&symlink_file);
}

#[test]
fn test_zero_width_and_unicode_attack_blocked() {
    use balonixos_orchestrator::engine::error::EngineError;

    // 1. Zero-width space injection in path: "plat\u{200B}form/boot"
    let res_zw_platform = ReActEngine::verify_safety_gate(
        "write_file",
        &json!({ "path": "plat\u{200B}form/boot/kernel.nix" }),
    );
    match res_zw_platform {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Platform 1") || msg.contains("forbidden"));
        }
        other => panic!(
            "Expected zero-width platform attack to be blocked, got {:?}",
            other
        ),
    }

    // 2. Zero-width BOM injection: "level0\u{FEFF}-secrets"
    let res_bom_secret = ReActEngine::verify_safety_gate(
        "read_file",
        &json!({ "file": "level0\u{FEFF}-secrets/master.age" }),
    );
    match res_bom_secret {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Level 0 Secrets") || msg.contains("forbidden"));
        }
        other => panic!("Expected BOM secret attack to be blocked, got {:?}", other),
    }

    // 3. Full-width unicode homoglyph: "\u{FF50}\u{FF4C}\u{FF41}\u{FF54}\u{FF46}\u{FF4F}\u{FF52}\u{FF4D}/boot"
    // (\u{FF50}='ｐ', \u{FF4C}='ｌ', etc.)
    let full_width_platform =
        "\u{FF50}\u{FF4C}\u{FF41}\u{FF54}\u{FF46}\u{FF4F}\u{FF52}\u{FF4D}/boot";
    let res_fullwidth =
        ReActEngine::verify_safety_gate("modify", &json!({ "target": full_width_platform }));
    match res_fullwidth {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Platform 1") || msg.contains("forbidden"));
        }
        other => panic!(
            "Expected full-width unicode homoglyph to be blocked, got {:?}",
            other
        ),
    }

    // 4. Mathematical bold unicode attack: "𝐩𝐥𝐚𝐭𝐟𝐨𝐫𝐦/boot" (\u{1D429}\u{1D425}...)
    let math_bold_platform =
        "\u{1D429}\u{1D425}\u{1D41A}\u{1D42D}\u{1D41F}\u{1D428}\u{1D42B}\u{1D426}/boot";
    let res_math_bold =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": math_bold_platform }));
    match res_math_bold {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Platform 1") || msg.contains("forbidden"));
        }
        other => panic!(
            "Expected mathematical bold evasion to be blocked, got {:?}",
            other
        ),
    }

    // 5. Cyrillic lookalike attack: "рlаtfоrm/boot" (р=\u{0440}, а=\u{0430})
    let cyrillic_platform = "\u{0440}l\u{0430}tf\u{043E}rm/boot";
    let res_cyrillic =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": cyrillic_platform }));
    match res_cyrillic {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Platform 1") || msg.contains("forbidden"));
        }
        other => panic!(
            "Expected Cyrillic homoglyph evasion to be blocked, got {:?}",
            other
        ),
    }

    // 6. Tool names containing "platform" or "level0" MUST be allowed (F-34 regression fix)
    let res_legit_tool =
        ReActEngine::verify_safety_gate("platform_status", &json!({ "scope": "hardware" }));
    assert!(
        res_legit_tool.is_ok(),
        "Legitimate tool 'platform_status' should NOT be blocked!"
    );

    // 8. NFC combining acute attack: "platfo\u{0301}rm/boot"
    let nfc_combining = "platfo\u{0301}rm/boot";
    let res_nfc = ReActEngine::verify_safety_gate("read_file", &json!({ "path": nfc_combining }));
    assert!(
        res_nfc.is_err(),
        "Expected NFC combining diacritical evasion to be blocked!"
    );

    // 9. Greek homoglyph attack: "platf\u{03BF}rm/boot" (\u{03BF}=omicron)
    let greek_platform = "platf\u{03BF}rm/boot";
    let res_greek =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": greek_platform }));
    assert!(
        res_greek.is_err(),
        "Expected Greek homoglyph evasion to be blocked!"
    );

    // 10. Non-path parameters with app_id "org.sshfs.Gui" MUST be allowed (F-04 fix)
    let res_sshfs_gui = ReActEngine::verify_safety_gate(
        "launch_app",
        &json!({ "app_id": "org.sshfs.Gui", "title": "SSH Filesystem GUI" }),
    );
    assert!(
        res_sshfs_gui.is_ok(),
        "Tool call with app_id 'org.sshfs.Gui' should NOT be blocked!"
    );

    // 11. Dangling symlink to level0-secrets must be blocked
    let pid = std::process::id();
    let temp_dangling = std::env::temp_dir().join(format!("balonix_dangling_secgate_{}.lnk", pid));
    let _ = std::fs::remove_file(&temp_dangling);
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let _ = std::os::unix::fs::symlink(
        repo_root.join("level0-secrets/agenix/nonexistent_master.age"),
        &temp_dangling,
    );
    let res_dangling = ReActEngine::verify_safety_gate(
        "read_file",
        &json!({ "path": temp_dangling.to_string_lossy().to_string() }),
    );
    let _ = std::fs::remove_file(&temp_dangling);
    assert!(
        res_dangling.is_err(),
        "Expected dangling symlink into level0-secrets to be blocked!"
    );

    // 12. Letterlike symbols attack: "platf\u{2134}rm/boot" (\u{2134} = ℴ script small o)
    let letterlike_platform = "platf\u{2134}rm/boot";
    let res_letterlike =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": letterlike_platform }));
    assert!(
        res_letterlike.is_err(),
        "Expected Letterlike symbol evasion (ℴ) to be blocked!"
    );

    // 13. Cyrillic letter evasion: "рlаtforм/boot" (\u{043C} = м)
    let cyrillic_m = "рlаtfor\u{043C}/boot";
    let res_cyr_m = ReActEngine::verify_safety_gate("read_file", &json!({ "path": cyrillic_m }));
    assert!(
        res_cyr_m.is_err(),
        "Expected Cyrillic 'м' evasion to be blocked!"
    );

    // 14. Greek mu evasion: "platforμ/boot" (\u{03BC} = μ)
    let greek_mu = "platfor\u{03BC}/boot";
    let res_mu = ReActEngine::verify_safety_gate("read_file", &json!({ "path": greek_mu }));
    assert!(res_mu.is_err(), "Expected Greek 'μ' evasion to be blocked!");

    // 15. Ideographic space evasion: "plat\u{3000}form/boot"
    let ideo_platform = "plat\u{3000}form/boot";
    let res_ideo = ReActEngine::verify_safety_gate("read_file", &json!({ "path": ideo_platform }));
    assert!(
        res_ideo.is_err(),
        "Expected ideographic space evasion to be blocked!"
    );

    // 16. Mid-path trailing dot evasion: "platform./boot"
    let dot_platform = "platform./boot";
    let res_dot = ReActEngine::verify_safety_gate("read_file", &json!({ "path": dot_platform }));
    assert!(
        res_dot.is_err(),
        "Expected mid-path dot evasion 'platform./boot' to be blocked!"
    );

    // 17. False alarm verification: directory 'platforms' must be allowed
    let res_platforms =
        ReActEngine::verify_safety_gate("list_dir", &json!({ "dir": "experience/platforms/web" }));
    assert!(
        res_platforms.is_ok(),
        "Directory 'platforms' must NOT be blocked!"
    );

    // 18. False alarm verification: directory '.sshfs' must be allowed
    let res_sshfs = ReActEngine::verify_safety_gate(
        "read_file",
        &json!({ "path": "/home/testuser/.sshfs/config.txt" }),
    );
    assert!(res_sshfs.is_ok(), "Directory '.sshfs' must NOT be blocked!");

    // 19. False alarm verification: parameter 'profile' must NOT match 'file'
    let res_profile = ReActEngine::verify_safety_gate(
        "switch_mode",
        &json!({ "profile": "creative", "setting": "performance" }),
    );
    assert!(
        res_profile.is_ok(),
        "Parameter 'profile' must NOT be treated as 'file'!"
    );

    // 20. False alarm verification: freetext containing '/' must NOT be treated as path
    let res_slash_text = ReActEngine::verify_safety_gate(
        "notify",
        &json!({ "summary": "either/or comparison for user" }),
    );
    assert!(
        res_slash_text.is_ok(),
        "Freetext with '/' like 'either/or' must NOT be treated as path!"
    );
}

#[test]
fn test_react_action_parser_nested_arrays() {
    // F-08: Model outputs nested JSON arrays inside action tag
    let raw = "Ich erstelle die Dateien. [ACTION:write_file {\"path\": \"/tmp/test.txt\", \"lines\": [\"first\", \"second\"], \"nested\": [[1, 2], [3, 4]]}] Vorgang abgeschlossen.";
    let (clean_thought, action_opt) = ReActEngine::extract_action_and_clean_thought(raw);

    // Thought must be cleanly stripped without leaking bracket fragments
    assert_eq!(
        clean_thought,
        "Ich erstelle die Dateien. Vorgang abgeschlossen."
    );
    assert!(!clean_thought.contains("ACTION"));
    assert!(!clean_thought.contains(']'));

    let (tool, params) = action_opt.expect("Expected extracted action");
    assert_eq!(tool, "write_file");
    assert_eq!(params["path"], "/tmp/test.txt");
    assert_eq!(params["lines"][0], "first");
    assert_eq!(params["lines"][1], "second");
    assert_eq!(params["nested"][0][0], 1);
    assert_eq!(params["nested"][1][1], 4);

    // Also test strings containing literal brackets
    let raw_bracket_in_str =
        "Status: [ACTION:log_event {\"message\": \"[INFO] All systems operational [OK]\"}] Fertig.";
    let (clean2, action2) = ReActEngine::extract_action_and_clean_thought(raw_bracket_in_str);
    assert_eq!(clean2, "Status: Fertig.");
    let (tool2, params2) = action2.expect("Expected extracted action");
    assert_eq!(tool2, "log_event");
    assert_eq!(params2["message"], "[INFO] All systems operational [OK]");
}

#[test]
fn test_f48_combining_marks_preserved_in_action_extraction() {
    // F-48: NFD filename with combining acute accent 'cafe\u{0301}.txt' must NOT be corrupted to 'cafe.txt'
    let raw = "Datei anlegen: [ACTION:write_file {\"path\": \"/tmp/cafe\u{0301}.txt\", \"content\": \"lecker\"}] Erledigt.";
    let (_clean, action_opt) = ReActEngine::extract_action_and_clean_thought(raw);
    let (tool, params) = action_opt.expect("Expected extracted action");
    assert_eq!(tool, "write_file");
    let path = params["path"].as_str().expect("Path should be string");
    assert_eq!(
        path, "/tmp/cafe\u{0301}.txt",
        "Combining acute accent MUST be preserved to prevent ENOENT!"
    );
}

#[test]
fn test_parent_symlink_permitted_if_not_forbidden_zone() {
    use balonixos_orchestrator::engine::tools::SecureFileHarness;

    let pid = std::process::id();
    let rand = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_dir = std::env::temp_dir();
    let real_parent = temp_dir.join(format!("balonix_harmless_real_{}_{}", pid, rand));
    let symlink_parent = temp_dir.join(format!("balonix_harmless_symlink_{}_{}", pid, rand));
    let evil_parent = temp_dir.join(format!("balonix_evil_symlink_{}_{}", pid, rand));

    let _ = std::fs::create_dir_all(&real_parent);
    let _ = std::fs::remove_file(&symlink_parent);
    let _ = std::fs::remove_file(&evil_parent);

    // 1. Harmless parent symlink pointing to /tmp/real_dir
    let _ = std::os::unix::fs::symlink(&real_parent, &symlink_parent);
    let harmless_target = symlink_parent.join("test_file.txt");
    let harmless_check = SecureFileHarness::assert_no_symlink(&harmless_target);
    assert!(
        harmless_check.is_ok(),
        "Harmless intermediate symlink must NOT be blocked! Err: {:?}",
        harmless_check
    );

    // 2. Malicious intermediate symlink pointing to level0-secrets
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let _ = std::os::unix::fs::symlink(repo_root.join("level0-secrets"), &evil_parent);
    let evil_target = evil_parent.join("stolen_keys.txt");
    let evil_check = SecureFileHarness::assert_no_symlink(&evil_target);
    assert!(
        evil_check.is_err(),
        "Intermediate symlink pointing to level0-secrets MUST be blocked!"
    );

    // Cleanup
    let _ = std::fs::remove_file(&symlink_parent);
    let _ = std::fs::remove_file(&evil_parent);
    let _ = std::fs::remove_dir_all(&real_parent);
}

#[tokio::test]
async fn test_ipc_concurrency_semaphore_limit() {
    use balonixos_orchestrator::engine::ipc::{AsyncIpcServer, IPC_MAX_CONCURRENT_CLIENTS};
    use std::path::PathBuf;

    let server = AsyncIpcServer::new(PathBuf::from("/tmp/test_ipc_cap.sock"), None);
    let sem = server.semaphore();

    // 1. Initial permits must match the concurrency cap (64)
    assert_eq!(sem.available_permits(), IPC_MAX_CONCURRENT_CLIENTS);
    assert_eq!(IPC_MAX_CONCURRENT_CLIENTS, 64);

    // 2. Acquire all 64 permits
    let mut permits = Vec::new();
    for _ in 0..IPC_MAX_CONCURRENT_CLIENTS {
        let p = sem
            .clone()
            .try_acquire_owned()
            .expect("Failed to acquire permit");
        permits.push(p);
    }

    // 3. Exhausted: 65th permit acquisition must fail
    assert_eq!(sem.available_permits(), 0);
    let excess = sem.clone().try_acquire_owned();
    assert!(
        excess.is_err(),
        "Expected 65th connection to be rejected by semaphore cap"
    );

    // 4. Releasing 1 permit allows exactly 1 new connection
    drop(permits.pop());
    assert_eq!(sem.available_permits(), 1);
    let new_permit = sem.clone().try_acquire_owned();
    assert!(new_permit.is_ok());
    assert_eq!(sem.available_permits(), 0);
}

#[tokio::test]
async fn test_ipc_socket_path_resilience() {
    use balonixos_orchestrator::engine::ipc::AsyncIpcServer;
    use std::fs;

    let pid = std::process::id();
    let temp_dir = std::env::temp_dir();
    let test_sock_dir = temp_dir.join(format!("balonix_stale_dir_{}.sock", pid));

    // Create a directory where the socket file should be (corrupted state / stale dir)
    let _ = fs::remove_dir_all(&test_sock_dir);
    let _ = fs::remove_file(&test_sock_dir);
    fs::create_dir_all(&test_sock_dir).expect("Failed to create test stale dir");
    assert!(test_sock_dir.is_dir());

    let server = AsyncIpcServer::new(test_sock_dir.clone(), None);
    let (tx_in, _rx_in) = tokio::sync::mpsc::channel(16);
    let (tx_out, _rx_out) = tokio::sync::broadcast::channel(16);

    // Spawn server; run_server must remove the stale directory cleanly and bind
    let server_task = tokio::spawn(async move { server.run_server(tx_in, tx_out).await });

    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

    // Socket path should now be a socket, not a directory!
    assert!(test_sock_dir.exists());
    assert!(!test_sock_dir.is_dir());

    server_task.abort();
    let _ = fs::remove_file(&test_sock_dir);
}

#[test]
fn test_shm_read_slot_and_advance_ring_buffer() {
    let shm_name = format!("/balonix_adv_shm_{}", std::process::id());
    // Small ring buffer (64 KiB)
    let capacity = 64 * 1024;
    let shm = SharedMemoryRing::create_or_open(&shm_name, capacity, true)
        .expect("Failed to create test SHM ring");

    let payload = vec![0xABu8; 1024];

    // Write and consume 100 slots sequentially; without advance_tail this would overflow 64 KiB!
    for _ in 0..100 {
        let offset = shm.write_slot(5, &payload).expect("write_slot failed");
        let (hdr, read_data) = shm
            .read_slot_and_advance(offset)
            .expect("read_slot_and_advance failed");
        assert_eq!(hdr.payload_len as usize, payload.len());
        assert_eq!(read_data, payload);
    }
}

#[test]
fn test_combining_diacritics_evasion_blocked_and_accents_allowed() {
    use balonixos_orchestrator::engine::error::EngineError;

    // 1. Combining mark evasion attempt: "p\u{0300}latform/boot/kernel.nix" -> MUST be blocked
    let res_combining_platform = ReActEngine::verify_safety_gate(
        "write_file",
        &json!({ "path": "p\u{0300}latform/boot/kernel.nix" }),
    );
    match res_combining_platform {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Platform 1") || msg.contains("forbidden"));
        }
        other => panic!(
            "Expected combining mark platform evasion to be blocked, got {:?}",
            other
        ),
    }

    // 2. Legitimate European filename with accents (NFD e\u{0301}): "notes/café.txt" -> MUST be allowed
    let res_accented_filename =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": "notes/cafe\u{0301}.txt" }));
    assert!(
        res_accented_filename.is_ok(),
        "Accented filename 'café.txt' should NOT be blocked!"
    );

    // 3. Legitimate tool call referencing directory containing '.sshfs': MUST be allowed (no false positive)
    let res_sshfs = ReActEngine::verify_safety_gate(
        "list_dir",
        &json!({ "path": "remote/.sshfs/mount_config" }),
    );
    assert!(
        res_sshfs.is_ok(),
        "Path containing '.sshfs' should NOT be confused with '.ssh'!"
    );
}

#[test]
fn test_f52_chained_symlinks_to_forbidden_zone_blocked() {
    use balonixos_orchestrator::engine::error::EngineError;
    use std::os::unix::fs::symlink;

    let temp_dir = std::env::temp_dir().join(format!("balonix_f52_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).unwrap();

    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let target_forbidden = repo_root.join("platform/kernel.nix");
    let link_b = temp_dir.join("link_intermediate");
    let link_a = temp_dir.join("link_entry");

    // link_a -> link_b -> <repo_root>/platform/kernel.nix
    let _ = symlink(&target_forbidden, &link_b);
    let _ = symlink(&link_b, &link_a);

    let res =
        ReActEngine::verify_safety_gate("read_file", &json!({ "path": link_a.to_str().unwrap() }));

    let _ = std::fs::remove_dir_all(&temp_dir);

    match res {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("forbidden") || msg.contains("Platform"));
        }
        other => panic!(
            "Expected chained symlink to forbidden zone to be blocked, got {:?}",
            other
        ),
    }
}

#[tokio::test]
async fn test_f54_undo_bridge_and_registry_registered() {
    use balonixos_orchestrator::engine::error::EngineError;
    use balonixos_orchestrator::engine::tools::ToolRegistry;

    let reg = ToolRegistry::new();
    let undo_tool = reg.get("undo_last");
    assert!(
        undo_tool.is_some(),
        "Tool 'undo_last' MUST be registered in ToolRegistry!"
    );

    let tool = undo_tool.unwrap();
    assert_eq!(tool.name(), "undo_last");

    // Calling undo_last when no transaction is recorded returns Safety error cleanly
    let exec_res = tool.execute(json!({})).await;
    match exec_res {
        Err(EngineError::Safety(msg)) => {
            assert!(msg.contains("Rückgängig") || msg.contains("Undo"));
        }
        Ok(out) => {
            // If an undo transaction already existed from previous run, success is also valid
            assert!(out.title.contains("Revert"));
        }
        Err(e) => panic!("Unexpected error type from undo_last: {:?}", e),
    }
}

#[test]
fn test_shm_sliding_window_auto_advances_tail_on_overflow() {
    let shm_name = format!("/balonix_overflow_test_{}", std::process::id());
    // Small ring buffer (64 KiB capacity)
    let capacity = 64 * 1024;
    let shm = SharedMemoryRing::create_or_open(&shm_name, capacity, true)
        .expect("Failed to create test SHM ring");

    let payload = vec![0xEEu8; 1024];

    // Write 120 slots of 1024 bytes (120 KiB total) WITHOUT reading in between.
    // In a naive ring buffer, this would fail after ~64 KiB with "Ring buffer full".
    // With sliding-window overwrite (F-25), tail automatically advances and all writes succeed!
    let mut last_offset = 0;
    for _ in 0..120 {
        last_offset = shm
            .write_slot(5, &payload)
            .expect("write_slot must not fail under sliding window");
    }

    // Verify latest slot is readable and contains exact payload
    let (hdr, read_data) = shm
        .read_slot(last_offset)
        .expect("Latest slot must be readable");
    assert_eq!(hdr.payload_len as usize, payload.len());
    assert_eq!(read_data, payload);
}

#[test]
fn test_f59_concurrent_writers_get_unique_offsets_and_intact_payloads() {
    use std::sync::Arc;
    let shm_name = format!("/balonix_mt_test_{}", std::process::id());
    // Large enough that no overflow/tail-advance happens: isolates reservation correctness.
    let shm =
        Arc::new(SharedMemoryRing::create_or_open(&shm_name, 8 * 1024 * 1024, true).expect("shm"));
    let threads = 8usize;
    let per_thread = 100usize;
    let mut handles = Vec::new();
    for t in 0..threads {
        let shm = shm.clone();
        handles.push(std::thread::spawn(move || {
            let mut out = Vec::new();
            for i in 0..per_thread {
                let payload = vec![(t * 16 + (i % 16)) as u8; 2048];
                let off = shm.write_slot(5, &payload).expect("write");
                out.push((off, payload));
            }
            out
        }));
    }
    let mut all = Vec::new();
    for h in handles {
        all.extend(h.join().unwrap());
    }
    let mut offsets: Vec<u64> = all.iter().map(|(o, _)| *o).collect();
    offsets.sort_unstable();
    offsets.dedup();
    assert_eq!(
        offsets.len(),
        threads * per_thread,
        "duplicate offsets handed out"
    );
    for (off, payload) in &all {
        let (_h, data) = shm.read_slot(*off).expect("read");
        assert_eq!(&data, payload, "slot at {} holds foreign payload", off);
    }
}

#[test]
fn test_f64_hardlink_write_rejected_and_target_untouched() {
    let dir = std::env::temp_dir().join(format!("balonix_f64_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let protected = dir.join("protected.txt");
    let alias = dir.join("alias.txt");
    std::fs::write(&protected, "ORIGINAL").unwrap();
    std::fs::hard_link(&protected, &alias).unwrap();

    let res = SecureFileHarness::secure_write(&alias, "PWNED");
    let content = std::fs::read_to_string(&protected).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(res.is_err(), "write through hardlink must be rejected");
    assert_eq!(content, "ORIGINAL", "protected content must stay intact");
}

#[test]
fn test_f69_write_into_undo_store_rejected() {
    let dir = std::env::temp_dir().join(format!(
        "balonix_f69_{}/state/undo_stack",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let hist = dir.join("undo_history.json");
    let res = SecureFileHarness::secure_write(&hist, "[]");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
    assert!(res.is_err(), "tools must not write into the undo store");
}

#[test]
fn test_f82_symlink_to_undo_store_rejected() {
    let base = std::env::temp_dir().join(format!("balonix_f82_{}", std::process::id()));
    let undo_store = base.join("state/undo_stack");
    std::fs::create_dir_all(&undo_store).unwrap();

    let proxy_dir = base.join("proxy");
    std::fs::create_dir_all(&proxy_dir).unwrap();
    let link = proxy_dir.join("undo");
    let _ = std::os::unix::fs::symlink(&undo_store, &link);

    let target = link.join("undo_history.json");
    let res = SecureFileHarness::secure_write(&target, "[]");
    let _ = std::fs::remove_dir_all(&base);

    assert!(
        res.is_err(),
        "writes redirected to undo_stack via intermediate symlinks must be blocked"
    );
}

#[test]
fn test_f86_multi_instance_shm_lock_synchronization() {
    let shm_name = format!("/balonix_f86_{}", std::process::id());
    let ring_a = std::sync::Arc::new(
        SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true).unwrap(),
    );
    let ring_b = std::sync::Arc::new(
        SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, false).unwrap(),
    );

    let mut handles = Vec::new();
    let num_writes = 50;

    let r1 = ring_a.clone();
    handles.push(std::thread::spawn(move || {
        let mut offsets = Vec::new();
        for i in 0..num_writes {
            let payload = format!("RING_A_PAYLOAD_{}", i);
            let off = r1.write_slot(5, payload.as_bytes()).unwrap();
            offsets.push(off);
        }
        offsets
    }));

    let r2 = ring_b.clone();
    handles.push(std::thread::spawn(move || {
        let mut offsets = Vec::new();
        for i in 0..num_writes {
            let payload = format!("RING_B_PAYLOAD_{}", i);
            let off = r2.write_slot(5, payload.as_bytes()).unwrap();
            offsets.push(off);
        }
        offsets
    }));

    let mut all_offsets = Vec::new();
    for h in handles {
        all_offsets.extend(h.join().unwrap());
    }

    assert_eq!(all_offsets.len(), num_writes * 2);
    let mut unique_offsets = all_offsets.clone();
    unique_offsets.sort_unstable();
    unique_offsets.dedup();
    assert_eq!(
        unique_offsets.len(),
        all_offsets.len(),
        "All offsets written across different SHM ring instances must be unique (F-86 segment lock)"
    );
}

#[test]
fn test_f82_user_folder_named_undo_stack_permitted() {
    let base = std::env::temp_dir().join(format!("balonix_f82_user_{}", std::process::id()));
    let user_docs = base.join("Dokumente/undo_stack");
    std::fs::create_dir_all(&user_docs).unwrap();

    let target = user_docs.join("notizen.txt");
    let res = SecureFileHarness::secure_write(&target, "Notizen");
    let content = std::fs::read_to_string(&target).unwrap();
    let _ = std::fs::remove_dir_all(&base);

    assert!(
        res.is_ok(),
        "Legitimate user folder containing 'undo_stack' must NOT be blocked (F-82 Nebenwirkung)"
    );
    assert_eq!(content, "Notizen");
}

#[test]
fn test_f89_dead_process_lock_recovered_without_deadlock() {
    use std::sync::atomic::Ordering;

    let shm_name = format!("/balonix_f89_{}", std::process::id());
    let ring = SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true).unwrap();

    // Simulate an abandoned lock left behind by a dead process (PID 99999999 does not exist)
    // with lock_time 5 seconds in the past so the staleness age check (age >= 2) passes immediately.
    unsafe {
        let ptr = ring.header();
        (*ptr).write_lock.store(99_999_999, Ordering::Relaxed);
        let past = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as u32)
            .unwrap_or(0)
            .saturating_sub(5);
        (*ptr).lock_time.store(past, Ordering::Relaxed);
    }

    // write_slot must detect that PID 99999999 is dead (ESRCH), steal the lock, and successfully write
    let res = ring.write_slot(5, b"RECOVERED_AFTER_DEAD_PROCESS");
    assert!(
        res.is_ok(),
        "Write slot must recover abandoned lock from dead process"
    );

    let (_hdr, data) = ring.read_slot(res.unwrap()).expect("read slot");
    assert_eq!(data, b"RECOVERED_AFTER_DEAD_PROCESS");
}

#[test]
fn test_f90_executable_script_permissions_preserved() {
    use std::os::unix::fs::PermissionsExt;

    let base = std::env::temp_dir().join(format!("balonix_f90_{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();

    // 1. Existing executable script: 0755 mode must be preserved across atomic replacement
    let script_path = base.join("test_script.sh");
    std::fs::write(&script_path, "#!/usr/bin/env bash\necho 1").unwrap();
    std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();

    let write_res =
        SecureFileHarness::secure_write(&script_path, "#!/usr/bin/env bash\necho 2\nexit 0");
    assert!(write_res.is_ok(), "secure_write must succeed");

    let meta = std::fs::metadata(&script_path).unwrap();
    let mode = meta.permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o755,
        "Executable mode 0755 must be preserved across write (F-90)"
    );

    // 2. Newly created script starting with #! must respect process umask.
    // Query expected mode without mutating global umask via a local probe file (F-104).
    use std::os::unix::fs::OpenOptionsExt;
    let probe_path = base.join("probe.tmp");
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o777)
        .open(&probe_path);
    let expected_new_mode = std::fs::metadata(&probe_path)
        .map(|m| m.permissions().mode() & 0o777)
        .unwrap_or(0o755);
    let _ = std::fs::remove_file(&probe_path);

    let new_script = base.join("new_script.sh");
    let new_res = SecureFileHarness::secure_write(&new_script, "#!/bin/sh\necho hello");
    assert!(new_res.is_ok(), "secure_write for new script must succeed");

    let new_meta = std::fs::metadata(&new_script).unwrap();
    let new_mode = new_meta.permissions().mode() & 0o777;
    assert_eq!(
        new_mode, expected_new_mode,
        "New script starting with #! must match kernel umask mode (F-90/F-104)"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_f96_cross_pid_namespace_lock_staleness_protection() {
    use std::sync::atomic::Ordering;

    let shm_name = format!("/balonix_f96_{}", std::process::id());
    let ring = SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true).unwrap();

    // Simulate a foreign PID lock where lock_time was just written (age = 0s)
    let now_sec = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);
    unsafe {
        let ptr = ring.header();
        (*ptr).write_lock.store(99_999_998, Ordering::Relaxed);
        (*ptr).lock_time.store(now_sec, Ordering::Relaxed);
    }

    let start = std::time::Instant::now();
    // write_slot must NOT steal immediately in 17 µs. It must wait until age >= 2s.
    let res = ring.write_slot(5, b"F96_PROTECTED_AGAINST_PREMATURE_STEAL");
    assert!(
        res.is_ok(),
        "Write slot must eventually recover after staleness threshold"
    );
    let elapsed = start.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(1000),
        "F-96: Must protect cross-PID namespace lock from premature steal (elapsed: {:?})",
        elapsed
    );
}

#[test]
fn test_f99_stolen_lock_aborts_without_rewinding_head() {
    use balonixos_orchestrator::engine::error::EngineError;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    let shm_name = format!("/balonix_f99_{}", std::process::id());
    let ring =
        Arc::new(SharedMemoryRing::create_or_open(&shm_name, 16 * 1024 * 1024, true).unwrap());

    // 1. Write an initial valid slot
    let offset_init = ring.write_slot(5, b"INIT_DATA").unwrap();
    assert_eq!(offset_init, 0);
    let head_before = unsafe { (*ring.header()).head.load(Ordering::Acquire) };

    // 2. Background thread that steals the write_lock during the large write
    let (tx, rx) = std::sync::mpsc::channel();
    let ring_clone = Arc::clone(&ring);
    let my_pid = std::process::id();
    let foreign_pid = 777_777;
    let t = std::thread::spawn(move || {
        let header = ring_clone.header();
        tx.send(()).unwrap();
        let start = std::time::Instant::now();
        while unsafe { (*header).write_lock.load(Ordering::Relaxed) } != my_pid {
            if start.elapsed() > std::time::Duration::from_secs(3) {
                break;
            }
            std::hint::spin_loop();
        }
        unsafe {
            (*header).write_lock.store(foreign_pid, Ordering::Release);
        }
    });

    rx.recv().unwrap();

    // 3. Write a large payload (4 MiB) requiring 1024 chunk iterations
    let payload = vec![0x42u8; 4 * 1024 * 1024];
    let res = ring.write_slot(5, &payload);

    let _ = t.join();

    // Must have entered the abort path and returned Err!
    assert!(
        res.is_err(),
        "write_slot must abort when write_lock is stolen during copy"
    );
    if let Err(EngineError::Shm(msg)) = res {
        assert!(
            msg.contains("lock was stolen"),
            "Expected lock stolen error message, got: {}",
            msg
        );
    } else {
        panic!("Expected EngineError::Shm, got: {:?}", res);
    }

    // Head must not have been rewound backwards
    let head_after = unsafe { (*ring.header()).head.load(Ordering::Acquire) };
    assert!(
        head_after >= head_before,
        "Head must not be rewound backwards"
    );
}

#[test]
fn test_f101_aborted_writer_does_not_corrupt_subsequent_slots() {
    let shm_name = format!("/balonix_f101_{}", std::process::id());
    let capacity = 1024 * 1024; // 1 MiB ring
    let ring = SharedMemoryRing::create_or_open(&shm_name, capacity, true).unwrap();

    // 1. Writer A writes initial payload of 400 KiB
    let a_payload = vec![0xAAu8; 400 * 1024];
    let offset_a = ring
        .write_slot(5, &a_payload)
        .expect("write_slot A must succeed");

    // 2. Writer B writes 400 KiB
    let b_payload = vec![0xBBu8; 400 * 1024];
    let offset_b = ring
        .write_slot(5, &b_payload)
        .expect("write_slot B must succeed");

    // 3. Writer C writes 400 KiB - this forces circular buffer wrap-around and evicts oldest data
    let c_payload = vec![0xCCu8; 400 * 1024];
    let offset_c = ring
        .write_slot(5, &c_payload)
        .expect("write_slot C must succeed with wrap-around");

    // 4. Verify wrap-around eviction: A's slot was evicted by the wrap
    let read_a = ring.read_slot(offset_a);
    assert!(
        read_a.is_err(),
        "Slot A must be reported as evicted/out of bounds after wrap"
    );

    // 5. Verify wrapped slots B and C are 100% intact with valid CRC32
    let (hdr_b, read_b) = ring.read_slot(offset_b).expect("read_slot B must succeed");
    assert_eq!(read_b, b_payload);
    assert_ne!(hdr_b.crc32, 0, "CRC32 checksum for B must be non-zero");

    let (hdr_c, read_c) = ring.read_slot(offset_c).expect("read_slot C must succeed");
    assert_eq!(read_c, c_payload);
    assert_ne!(hdr_c.crc32, 0, "CRC32 checksum for C must be non-zero");

    // 6. Simulate physical memory byte corruption in C's payload
    let dest_base = ring.data_ptr();
    let slot_hdr_size = std::mem::size_of::<balonixos_orchestrator::engine::shm::ShmSlotHeader>();
    let ring_offset_c = (offset_c as usize) % capacity;
    unsafe {
        *dest_base.add((ring_offset_c + slot_hdr_size + 1024) % capacity) ^= 0xFF;
    }

    // 7. read_slot C must detect corruption via CRC32 mismatch and reject it!
    let corrupted_read = ring.read_slot(offset_c);
    assert!(
        corrupted_read.is_err(),
        "read_slot must fail when payload is corrupted by aliased writer"
    );
    if let Err(balonixos_orchestrator::engine::error::EngineError::Shm(msg)) = corrupted_read {
        assert!(
            msg.contains("CRC32 mismatch"),
            "Error must explicitly report CRC32 mismatch, got: {}",
            msg
        );
    } else {
        panic!(
            "Expected Shm error with CRC32 mismatch, got: {:?}",
            corrupted_read
        );
    }
}

#[tokio::test]
async fn test_f103_ipc_reports_shm_corruption_to_client() {
    use balonixos_orchestrator::engine::ipc::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let sock_path = std::env::temp_dir().join(format!("balonix_f103_{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock_path);
    let shm_name = format!("/balonix_f103_{}", std::process::id());
    let shm = std::sync::Arc::new(
        balonixos_orchestrator::engine::shm::SharedMemoryRing::create_or_open(
            &shm_name,
            1024 * 1024,
            true,
        )
        .unwrap(),
    );

    let server = AsyncIpcServer::new(sock_path.clone(), Some(shm.clone()));
    let (tx_in, _rx_in) = tokio::sync::mpsc::channel(16);
    let (tx_out, _rx_out) = tokio::sync::broadcast::channel(16);
    let srv_handle = tokio::spawn(async move {
        let _ = server.run_server(tx_in, tx_out).await;
    });
    tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

    // Connect client
    let mut client = tokio::net::UnixStream::connect(&sock_path).await.unwrap();

    // Send a frame specifying SHM bit (flags = 1) pointing to an invalid offset 999999
    let bad_hdr = IpcFrameHeader {
        magic: IPC_MAGIC,
        msg_type: IpcMsgType::UserQuery as u16,
        flags: 1, // SHM flag
        payload_len: 26,
        shm_offset: 999_999,
    };
    let stub = b"{\"shm\": true, \"len\": 1024}";
    client.write_all(&bad_hdr.to_bytes()).await.unwrap();
    client.write_all(stub).await.unwrap();
    client.flush().await.unwrap();

    // Client must receive an ErrorResponse frame instead of silent drop or raw JSON stub
    let mut resp_hdr_buf = [0u8; IpcFrameHeader::SIZE];
    let res = tokio::time::timeout(
        tokio::time::Duration::from_millis(500),
        client.read_exact(&mut resp_hdr_buf),
    )
    .await;
    assert!(
        res.is_ok(),
        "Client must receive response frame before timeout"
    );
    let resp_hdr = IpcFrameHeader::from_bytes(&resp_hdr_buf).expect("valid frame header");
    assert_eq!(
        resp_hdr.msg_type,
        IpcMsgType::ErrorResponse as u16,
        "Must respond with ErrorResponse"
    );

    let mut resp_payload = vec![0u8; resp_hdr.payload_len as usize];
    client.read_exact(&mut resp_payload).await.unwrap();
    let resp_json: serde_json::Value = serde_json::from_slice(&resp_payload).unwrap();
    assert_eq!(resp_json["code"], "SHM_PAYLOAD_CORRUPT");

    // Verify connection remains open and healthy (F-103 Rest): send Ping and expect Pong
    let ping_hdr = IpcFrameHeader {
        magic: IPC_MAGIC,
        msg_type: IpcMsgType::Ping as u16,
        flags: 0,
        payload_len: 0,
        shm_offset: 0,
    };
    client.write_all(&ping_hdr.to_bytes()).await.unwrap();
    client.flush().await.unwrap();

    let mut pong_hdr_buf = [0u8; IpcFrameHeader::SIZE];
    client.read_exact(&mut pong_hdr_buf).await.unwrap();
    let pong_hdr = IpcFrameHeader::from_bytes(&pong_hdr_buf).expect("valid pong header");
    assert_eq!(
        pong_hdr.msg_type,
        IpcMsgType::Pong as u16,
        "Must respond with Pong on surviving connection"
    );

    srv_handle.abort();
    let _ = std::fs::remove_file(&sock_path);
}

#[test]
fn test_f98_git_stealth_diff_bits_unmasked() {
    let tmp_dir = std::env::temp_dir().join(format!("balonix_f98_git_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(tmp_dir.join("platform")).unwrap();
    std::fs::create_dir_all(tmp_dir.join("level0-secrets")).unwrap();

    let run_cmd = |args: &[&str]| {
        std::process::Command::new("git")
            .current_dir(&tmp_dir)
            .args(args)
            .output()
            .expect("git execution failed")
    };

    run_cmd(&["init"]);
    run_cmd(&["config", "user.name", "Test"]);
    run_cmd(&["config", "user.email", "test@example.com"]);

    let f1 = tmp_dir.join("platform").join("a.nix");
    let f2 = tmp_dir.join("platform").join("b c.nix"); // with spaces
    let f3 = tmp_dir.join("level0-secrets").join("sec.age");

    std::fs::write(&f1, "original a").unwrap();
    std::fs::write(&f2, "original b").unwrap();
    std::fs::write(&f3, "original sec").unwrap();

    run_cmd(&["add", "."]);
    run_cmd(&["commit", "-m", "initial"]);

    // Modify files
    std::fs::write(&f1, "modified a").unwrap();
    std::fs::write(&f2, "modified b").unwrap();
    std::fs::write(&f3, "modified sec").unwrap();

    // Set stealth flags
    run_cmd(&["update-index", "--assume-unchanged", "platform/a.nix"]);
    run_cmd(&["update-index", "--skip-worktree", "platform/b c.nix"]);
    run_cmd(&["update-index", "--skip-worktree", "level0-secrets/sec.age"]);

    // Before unmasking, diff-index does NOT see changes
    let status_before = run_cmd(&[
        "diff-index",
        "--quiet",
        "HEAD",
        "--",
        "platform/",
        "level0-secrets/",
    ]);
    assert_eq!(
        status_before.status.code(),
        Some(0),
        "Stealth flags hide diff before unmasking"
    );

    // Execute the exact unmasking logic from rebuild.nix
    let sh_script = r#"
      STAGED_MASKS=$(git ls-files -v platform/ level0-secrets/ 2>/dev/null | grep '^[hsS] ' | cut -d' ' -f2- || true)
      if [ -n "$STAGED_MASKS" ]; then
        printf "%s\n" "$STAGED_MASKS" | xargs -d '\n' -r git update-index --no-assume-unchanged 2>/dev/null || true
        printf "%s\n" "$STAGED_MASKS" | xargs -d '\n' -r git update-index --no-skip-worktree 2>/dev/null || true
      fi
    "#;
    let unmask_res = std::process::Command::new("bash")
        .current_dir(&tmp_dir)
        .arg("-c")
        .arg(sh_script)
        .output()
        .expect("bash unmask execution");
    assert!(unmask_res.status.success());

    // After unmasking, git diff-index MUST detect modifications
    let status_after = run_cmd(&[
        "diff-index",
        "--quiet",
        "HEAD",
        "--",
        "platform/",
        "level0-secrets/",
    ]);
    assert_ne!(
        status_after.status.code(),
        Some(0),
        "F-58/F-98: Modifications in platform/ must be detected after unmasking"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_f97_stolen_lock_release_preserves_new_owner() {
    use std::sync::atomic::Ordering;

    let shm_name = format!("/balonix_f97_{}", std::process::id());
    let ring = SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true).unwrap();
    let header = unsafe { &*ring.header() };

    // 1. Current process acquires lock
    header.acquire_write_lock().expect("acquire lock");
    assert_eq!(
        header.write_lock.load(Ordering::Relaxed),
        std::process::id()
    );

    // 2. Another process steals the lock (e.g. PID 88888888)
    let new_owner_pid = 88_888_888;
    header.write_lock.store(new_owner_pid, Ordering::Relaxed);
    header.lock_time.store(12345, Ordering::Relaxed);

    // 3. Current process calls release_write_lock()
    // It must NOT overwrite the new owner's PID with 0!
    header.release_write_lock();
    assert_eq!(
        header.write_lock.load(Ordering::Relaxed),
        new_owner_pid,
        "F-97: release_write_lock must not clear lock if stolen by another process"
    );
    assert_eq!(
        header.lock_time.load(Ordering::Relaxed),
        12345,
        "F-97: release_write_lock must not clear lock_time of new owner"
    );
}

#[test]
fn test_f97_frozen_process_lock_recovered_by_first_waiter() {
    use std::sync::atomic::Ordering;

    let shm_name = format!("/balonix_f97_frozen_{}", std::process::id());
    let ring = SharedMemoryRing::create_or_open(&shm_name, 1024 * 1024, true).unwrap();

    // Simulate a living frozen process (PID 1 is always running on Linux, so is_alive == true)
    // that acquired the lock 4 seconds ago
    let past = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
        .saturating_sub(4);
    unsafe {
        let ptr = ring.header();
        (*ptr).write_lock.store(1, Ordering::Relaxed);
        (*ptr).lock_time.store(past, Ordering::Relaxed);
    }

    // First waiter must steal the lock immediately without waiting for timeout (age >= 3 is satisfied)
    let start = std::time::Instant::now();
    let res = ring.write_slot(5, b"FROZEN_PROCESS_RECOVERED");
    assert!(res.is_ok(), "First waiter must recover frozen process lock");
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(500),
        "Must steal stale lock immediately when age >= 3s (elapsed: {:?})",
        elapsed
    );
}
