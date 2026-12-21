use balonixos_orchestrator::plan9::crypto::{ct_eq, hmac_sha256_hex, sha256_hex, SecretBytes};
use balonixos_orchestrator::plan9::factotum::daemon::FactotumIntent;
use balonixos_orchestrator::plan9::factotum::{
    FactotumPolicy, FactotumRequest, FactotumVault, PolicyRule,
};
use balonixos_orchestrator::plan9::plumber::daemon::PlumberIntent;
use balonixos_orchestrator::plan9::plumber::{
    execute_verdict, parse_color, route_message, PlumbMessage, PlumbVerdict, TextEmbedder,
};
use balonixos_orchestrator::plan9::venti::daemon::VentiIntent;
use balonixos_orchestrator::plan9::venti::semantic::search_snapshots;
use balonixos_orchestrator::plan9::venti::VentiStore;
use balonixos_orchestrator::plan9::{
    send_jsonl_request, serve_private_jsonl_socket, PeerIdentity, MAX_JSONL_LINE_BYTES,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "balonix_plan9_test_{}_{}_{}",
            prefix,
            std::process::id(),
            id
        ));
        fs::create_dir_all(&dir).unwrap();
        Self { path: dir }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct MockEmbedder {
    dim_calendar: bool,
    ambiguous_mode: bool,
}

impl TextEmbedder for MockEmbedder {
    fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        let low = text.to_lowercase();
        if self.ambiguous_mode {
            return Ok(vec![0.7, 0.7, 0.0]);
        }
        if low.contains("termin")
            || low.contains("kalender")
            || low.contains("besprechung")
            || low.contains("meeting")
        {
            Ok(vec![1.0, 0.0, 0.0, 0.0])
        } else if low.contains("plakat")
            || low.contains("flyer")
            || low.contains("druck")
            || low.contains("dpi")
            || low.contains("pixel")
            || low.contains("layout")
        {
            Ok(vec![0.0, 1.0, 0.0, 0.0])
        } else if low.contains("biografie") || low.contains("wikipedia") {
            Ok(vec![0.0, 0.0, 1.0, 0.0])
        } else if self.dim_calendar {
            Ok(vec![0.8, 0.1, 0.0, 0.0])
        } else {
            Ok(vec![0.0, 0.0, 0.0, 1.0])
        }
    }
}

#[test]
fn crypto_rfc4231_hmac_and_secret_redaction() {
    // RFC 4231 Test Case 2: Key = "Jefe", Data = "what do ya want for nothing?"
    let mac = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        mac,
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert!(ct_eq(mac.as_bytes(), mac.as_bytes()));
    assert!(!ct_eq(mac.as_bytes(), b"5bdcc146"));

    let s_buf = SecretBytes::new(b"top-value-bytes".to_vec());
    assert_eq!(format!("{:?}", s_buf), "[REDACTED]");
    assert_eq!(format!("{}", s_buf), "[REDACTED]");
    assert_eq!(s_buf.fingerprint_prefix().len(), 12);
    assert!(!sha256_hex(b"plan9").is_empty());
}

#[test]
fn plumber_routes_colors_urls_files_and_blocks_secrets() {
    let tmp = TempDirGuard::new("plumber");
    let home = tmp.path.to_string_lossy().to_string();

    // Design color HEX + WCAG contrast
    let col = parse_color("#FF6B4A").expect("HEX color should parse");
    assert_eq!(col.hex, "#FF6B4A");
    assert!(col.contrast_on_dark > col.contrast_on_light);

    // OKLCH color support
    assert!(parse_color("oklch(0.7 0.15 45)").is_some());

    // Color verdict & dry-run execution
    let msg_color = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: "rgb(20, 30, 40)".into(),
        dry_run: true,
    };
    let verdict_color = route_message(&home, &msg_color, None);
    match &verdict_color {
        PlumbVerdict::Routed {
            tier,
            port_id,
            color,
            ..
        } => {
            assert_eq!(*tier, 1);
            assert_eq!(port_id, "design_color");
            assert_eq!(color.as_ref().unwrap().hex, "#141E28");
        }
        other => panic!("Unexpected verdict: {:?}", other),
    }
    assert!(execute_verdict(&home, &verdict_color, true)
        .unwrap()
        .starts_with("Dry-Run:"));

    // URL routing
    let msg_url = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: "https://nixos.org/manual".into(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home, &msg_url, None),
        PlumbVerdict::Routed { port_id, .. } if port_id == "web_open"
    ));

    // Local file:line:col routing
    let sample_file = tmp.path.join("notes.rs");
    fs::write(&sample_file, "fn main() {}\n").unwrap();
    let msg_file = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: format!("{}:12:4", sample_file.display()),
        dry_run: true,
    };
    match route_message(&home, &msg_file, None) {
        PlumbVerdict::Routed {
            port_id,
            line,
            column,
            ..
        } => {
            assert_eq!(port_id, "editor_open");
            assert_eq!(line, Some(12));
            assert_eq!(column, Some(4));
        }
        other => panic!("Expected editor_open, got {:?}", other),
    }

    // Zero-Leak blocks credential-shaped strings
    let dummy_gh = concat!("ghp_", "0123456789", "abcdefghij", "klmnopqrst", "uvwxyz");
    let msg_leak = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: dummy_gh.to_string(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home, &msg_leak, None),
        PlumbVerdict::BlockedSecret { .. }
    ));

    // Ring 0 / Ring 1 paths blocked
    let msg_forbidden = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: "/home/user/.ssh/id_ed25519".into(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home, &msg_forbidden, None),
        PlumbVerdict::BlockedForbiddenPath { .. }
    ));
}

#[test]
fn plumber_semantic_routing_ambiguity_and_custom_ports() {
    let tmp = TempDirGuard::new("plumber_sem");
    let home = tmp.path.to_string_lossy().to_string();

    let emb = MockEmbedder {
        dim_calendar: false,
        ambiguous_mode: false,
    };
    let msg = PlumbMessage {
        src: "test".into(),
        dst: None,
        wdir: None,
        kind: None,
        data: "Morgen früh Besprechung wegen Layout".into(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home, &msg, Some(&emb)),
        PlumbVerdict::Routed { tier: 2, port_id, .. } if port_id == "calendar_note"
    ));

    // Ambiguous vector similarity refuses to guess
    let amb = MockEmbedder {
        dim_calendar: false,
        ambiguous_mode: true,
    };
    assert!(matches!(
        route_message(&home, &msg, Some(&amb)),
        PlumbVerdict::Ambiguous { .. }
    ));

    // Custom port configuration (Tier 3) without shell execution
    let cfg_dir = tmp.path.join(".config/balonix");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(
        cfg_dir.join("plumber.json"),
        r#"{"ports":[{"id":"inkscape_open","label_de":"Inkscape","description":"SVG","command":["inkscape","{data}"]}]}"#,
    )
    .unwrap();
    let msg_dst = PlumbMessage {
        src: "test".into(),
        dst: Some("inkscape_open".into()),
        wdir: None,
        kind: None,
        data: "logo.svg".into(),
        dry_run: true,
    };
    assert!(matches!(
        route_message(&home, &msg_dst, None),
        PlumbVerdict::Routed { tier: 3, port_id, .. } if port_id == "inkscape_open"
    ));
}

#[test]
fn factotum_enforces_permissions_default_deny_and_hmac() {
    let tmp = TempDirGuard::new("factotum");
    let bad_file = tmp.path.join("world_readable");
    fs::write(&bad_file, "abc123\n").unwrap();
    fs::set_permissions(&bad_file, fs::Permissions::from_mode(0o644)).unwrap();

    let good_file = tmp.path.join("signing_key");
    fs::write(&good_file, "unit-test-hmac-material\n").unwrap();
    fs::set_permissions(&good_file, fs::Permissions::from_mode(0o600)).unwrap();

    let peer_other = PeerIdentity {
        uid: 1000,
        gid: 1000,
        pid: Some(4242),
        exe_path: Some("/usr/bin/curl".to_string()),
        comm: Some("curl".to_string()),
    };
    let peer_allowed = PeerIdentity {
        uid: 1000,
        gid: 1000,
        pid: Some(4243),
        exe_path: Some("/nix/store/xyz-balonixos/bin/balonixos-orchestrator".to_string()),
        comm: Some("balonixos-orche".to_string()),
    };

    let policy = FactotumPolicy {
        default_deny: true,
        rules: vec![PolicyRule {
            key_name: "signing_key".into(),
            allowed_exes: vec!["balonixos-orchestrator".into()],
            allowed_ops: vec![
                "sign_hmac".into(),
                "verify_hmac".into(),
                "derive_scoped_token".into(),
            ],
            allowed_scopes: vec!["local-ipc".into()],
        }],
    };
    let mut vault = FactotumVault::new(policy);

    // Rejects world-readable file
    assert!(vault
        .load_secret_file("bad", "hmac", &bad_file, "test")
        .is_err());
    // Accepts 0600 file
    assert!(vault
        .load_secret_file("signing_key", "hmac", &good_file, "test")
        .is_ok());

    // Default-Deny blocks unauthorized peer
    let denied = vault.authorize_and_execute(
        &peer_other,
        FactotumRequest::SignHmac {
            key: "signing_key".into(),
            message: "hello".into(),
        },
    );
    assert!(!denied.ok);

    // Authorized peer can sign and verify
    let signed = vault.authorize_and_execute(
        &peer_allowed,
        FactotumRequest::SignHmac {
            key: "signing_key".into(),
            message: "hello".into(),
        },
    );
    assert!(signed.ok);
    let sig = signed.signature_hex.unwrap();

    let verified = vault.authorize_and_execute(
        &peer_allowed,
        FactotumRequest::VerifyHmac {
            key: "signing_key".into(),
            message: "hello".into(),
            signature_hex: sig.clone(),
        },
    );
    assert_eq!(verified.verified, Some(true));

    // Tampered message fails verification
    let tampered = vault.authorize_and_execute(
        &peer_allowed,
        FactotumRequest::VerifyHmac {
            key: "signing_key".into(),
            message: "tampered".into(),
            signature_hex: sig,
        },
    );
    assert_eq!(tampered.verified, Some(false));

    // Scoped token works for allowed scope and blocks disallowed scope
    let scoped_ok = vault.authorize_and_execute(
        &peer_allowed,
        FactotumRequest::DeriveScopedToken {
            key: "signing_key".into(),
            scope: "local-ipc".into(),
            ttl_secs: 300,
        },
    );
    assert!(scoped_ok.ok && scoped_ok.scoped_token.is_some());
    let scoped_denied = vault.authorize_and_execute(
        &peer_allowed,
        FactotumRequest::DeriveScopedToken {
            key: "signing_key".into(),
            scope: "admin-all".into(),
            ttl_secs: 300,
        },
    );
    assert!(!scoped_denied.ok);

    // ListKeys never leaks raw material
    let listed = vault.authorize_and_execute(&peer_other, FactotumRequest::ListKeys);
    assert!(listed.ok);
    let keys = listed.keys.unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].name, "signing_key");
}

#[test]
fn venti_deduplicates_diffs_verifies_restores_and_searches() {
    let tmp = TempDirGuard::new("venti");
    let store_root = tmp.path.join("venti_store");
    let project_dir = tmp.path.join("poster_project");
    let restore_dir = tmp.path.join("restored_out");
    fs::create_dir_all(&project_dir).unwrap();
    fs::create_dir_all(&restore_dir).unwrap();

    fs::write(
        project_dir.join("layout.txt"),
        "Plakat Layout V1 mit blauem Hintergrund",
    )
    .unwrap();
    let dummy_key = concat!("ghp_", "0123456789", "abcdefghij", "klmnopqrst", "uvwxyz");
    fs::write(project_dir.join("notes.txt"), dummy_key).unwrap();

    let store = VentiStore::new(&store_root);
    let emb = MockEmbedder {
        dim_calendar: false,
        ambiguous_mode: false,
    };

    // First seal skips credential-shaped file and stores 1 blob
    let rep1 = store
        .seal(&project_dir, "Plakat Layout Ausgangszustand", Some(&emb))
        .unwrap();
    assert_eq!(rep1.file_count, 1);
    assert_eq!(rep1.new_blobs, 1);
    assert_eq!(rep1.reused_blobs, 0);
    assert_eq!(rep1.skipped_secrets, 1);

    // Second identical seal reuses 100% of blobs (bit-exact deduplication)
    let rep2 = store
        .seal(&project_dir, "Plakat unverändert", Some(&emb))
        .unwrap();
    assert_eq!(rep2.new_blobs, 0);
    assert_eq!(rep2.reused_blobs, 1);

    // Modify + add file, then diff
    fs::write(
        project_dir.join("layout.txt"),
        "Plakat Layout V2 mit hellem Kontrast",
    )
    .unwrap();
    fs::write(project_dir.join("print.txt"), "300 DPI CMYK Export").unwrap();
    let rep3 = store
        .seal(&project_dir, "Plakat Druckstufe", Some(&emb))
        .unwrap();

    let diff = store.diff(&rep1.id, &rep3.id).unwrap();
    assert_eq!(diff.added, vec!["print.txt".to_string()]);
    assert_eq!(diff.modified, vec!["layout.txt".to_string()]);
    assert!(diff.removed.is_empty());

    // Integrity check passes
    let verify_ok = store.verify().unwrap();
    assert_eq!(verify_ok.checked_blobs, 3);
    assert!(verify_ok.corrupted.is_empty());

    // Non-clobbering restore returns original V1 content
    let restored_1 = store.restore(&rep1.id, "layout.txt", &restore_dir).unwrap();
    assert_eq!(
        fs::read_to_string(&restored_1).unwrap(),
        "Plakat Layout V1 mit blauem Hintergrund"
    );
    let restored_2 = store.restore(&rep1.id, "layout.txt", &restore_dir).unwrap();
    assert_ne!(restored_1, restored_2);

    // Hybrid semantic search and offline lexical fallback both find the snapshots
    let sem_hits = search_snapshots(&store, "Plakat Druck DPI", 5, Some(&emb));
    assert!(!sem_hits.is_empty());
    assert_eq!(sem_hits[0].mode, "hybrid_vector");

    let lex_hits = search_snapshots(&store, "Druckstufe", 5, None);
    assert!(!lex_hits.is_empty());
    assert_eq!(lex_hits[0].mode, "lexical_fallback");

    // Bit-rot detection catches corrupted blob and blocks restore
    let snap1 = store.load_snapshot(&rep1.id).unwrap();
    let score1 = &snap1.entries[0].score;
    let blob_path = store.scores_dir().join(&score1[..2]).join(score1);
    fs::write(&blob_path, b"corrupted bytes").unwrap();
    let verify_bad = store.verify().unwrap();
    assert_eq!(verify_bad.corrupted.len(), 1);
    assert!(store.restore(&rep1.id, "layout.txt", &restore_dir).is_err());
}

#[test]
fn unix_socket_peer_auth_roundtrip_and_talent_parsers() {
    let tmp = TempDirGuard::new("sock_rt");
    let sock_path = tmp.path.join("factotum.sock");

    let key_file = tmp.path.join("k1");
    fs::write(&key_file, "socket-key-data\n").unwrap();
    fs::set_permissions(&key_file, fs::Permissions::from_mode(0o600)).unwrap();

    let mut vault = FactotumVault::new(FactotumPolicy::default());
    vault
        .load_secret_file("k1", "hmac", &key_file, "test")
        .unwrap();
    let shared_vault = Arc::new(Mutex::new(vault));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    let sock_server = sock_path.clone();
    let handle = rt.spawn(async move {
        let _ = serve_private_jsonl_socket(&sock_server, MAX_JSONL_LINE_BYTES, move |peer, req| {
            let v_ref = Arc::clone(&shared_vault);
            async move {
                let parsed: FactotumRequest = serde_json::from_value(req).unwrap();
                let resp = v_ref.lock().unwrap().authorize_and_execute(&peer, parsed);
                serde_json::to_value(resp).unwrap()
            }
        })
        .await;
    });

    for _ in 0..40 {
        if sock_path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(sock_path.exists());

    let resp = send_jsonl_request(&sock_path, &serde_json::json!({ "op": "status" })).unwrap();
    assert_eq!(resp["ok"], true);
    assert_eq!(resp["status"]["key_count"], 1);
    assert_eq!(resp["status"]["ai_in_crypto_path"], false);

    handle.abort();

    // Talent parsers sanity check
    assert!(matches!(
        PlumberIntent::parse_tool("plumber preview #112233"),
        Some(Ok(PlumberIntent::Preview { .. }))
    ));
    assert!(matches!(
        FactotumIntent::parse_tool("factotum audit limit=5"),
        Some(Ok(FactotumIntent::Audit { limit: 5 }))
    ));
    assert!(matches!(
        VentiIntent::parse_tool("venti seal ~/Projects | Meilenstein"),
        Some(Ok(VentiIntent::Seal { .. }))
    ));
}

#[test]
fn venti_caps_embedding_input_and_truncates_utf8_safely() {
    struct CapCheckEmbedder {
        max_seen_chars: Arc<Mutex<usize>>,
    }
    impl TextEmbedder for CapCheckEmbedder {
        fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
            let len = text.chars().count();
            let mut g = self.max_seen_chars.lock().unwrap();
            *g = (*g).max(len);
            Ok(vec![1.0, 0.0, 0.0, 0.0])
        }
    }

    let tmp = TempDirGuard::new("venti_utf8");
    let store = VentiStore::new(tmp.path.join("store"));
    let src_dir = tmp.path.join("docs");
    fs::create_dir_all(&src_dir).unwrap();

    // > 2000 chars with German multi-byte umlauts/ß so byte-level truncate would risk panicking
    let chunk = "Größe Änderung Öffnung Straße Übung — äöüßÄÖÜ ".repeat(50);
    for i in 0..8 {
        fs::write(src_dir.join(format!("datei_{}.md", i)), &chunk).unwrap();
    }

    let max_seen = Arc::new(Mutex::new(0usize));
    let emb = CapCheckEmbedder {
        max_seen_chars: Arc::clone(&max_seen),
    };
    let rep = store
        .seal(&src_dir, "Großes deutsches Projekt", Some(&emb))
        .unwrap();
    assert!(rep.has_embedding);
    assert_eq!(rep.file_count, 8);
    let seen = *max_seen.lock().unwrap();
    assert!(seen > 0 && seen <= 900);
}
