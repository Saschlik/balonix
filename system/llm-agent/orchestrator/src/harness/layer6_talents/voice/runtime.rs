//! Piper TTS & Whisper STT process orchestration and CLI subcommands.

use super::*;

pub(super) fn notify(title: &str, body: &str, timeout_ms: u32) {
    if let Some(bin) = find_executable(&["notify-send"]) {
        let _ = Command::new(bin)
            .args([
                "-t",
                &timeout_ms.to_string(),
                "-h",
                "string:x-canonical-private-synchronous:balonix-voice",
                "-a",
                "Balo Voice",
                title,
                body,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn format_pid_identity(pid: u32) -> String {
    match crate::harness::layer6_talents::apps_exec::read_proc_starttime(pid) {
        Some(st) => format!("{pid}:{st}"),
        None => pid.to_string(),
    }
}

fn parse_pid_identity(tok: &str) -> Option<(i32, Option<u64>)> {
    if let Some((pid_s, st_s)) = tok.split_once(':') {
        let pid = pid_s.parse::<i32>().ok().filter(|&p| p > 1)?;
        let st = st_s.parse::<u64>().ok()?;
        Some((pid, Some(st)))
    } else {
        let pid = tok.parse::<i32>().ok().filter(|&p| p > 1)?;
        Some((pid, None))
    }
}

fn pid_matches_identity(pid: i32, expected_starttime: Option<u64>) -> bool {
    if pid <= 1 {
        return false;
    }
    let Some((state, actual_st)) =
        crate::harness::layer6_talents::apps_exec::read_proc_state_and_starttime(pid as u32)
    else {
        return false;
    };
    if state == 'Z' {
        return false;
    }
    // Fail-closed bei PID-Reuse: wenn eine Startzeit gespeichert wurde, muss sie exakt stimmen.
    match expected_starttime {
        Some(exp) => actual_st == exp,
        None => {
            // Legacy-PID ohne Startzeit: nur bekannte Voice-Hilfsprozesse signalisieren.
            fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|c| {
                    let c = c.trim().trim_start_matches('.').to_lowercase();
                    [
                        "piper",
                        "pw-play",
                        "pw-record",
                        "espeak",
                        "spd-say",
                        "python",
                    ]
                    .iter()
                    .any(|p| c.starts_with(p))
                })
                .unwrap_or(false)
        }
    }
}

fn kill_pid_identity_cleanly(pid: i32, expected_starttime: Option<u64>) {
    if !pid_matches_identity(pid, expected_starttime) {
        return;
    }
    send_signal(pid, libc::SIGTERM);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(800) {
        if !pid_matches_identity(pid, expected_starttime) {
            return;
        }
        thread::sleep(Duration::from_millis(40));
    }
    if pid_matches_identity(pid, expected_starttime) {
        send_signal(pid, libc::SIGKILL);
    }
}

/// Einziger Signal-Sendepunkt dieses Moduls (R-01: genau ein Sicherheitsblock).
fn send_signal(pid: i32, sig: libc::c_int) {
    // SAFETY: `kill` mit gültiger PID und gültiger Signalnummer; Rückgabewert wird bewusst ignoriert,
    // weil ein bereits beendeter Prozess als Erfolg gilt.
    unsafe {
        libc::kill(pid, sig);
    }
}

fn maybe_pause_media(voice_dir: &Path) {
    let Some(playerctl) = find_executable(&["playerctl"]) else {
        return;
    };
    let Ok(out) = Command::new(&playerctl).arg("status").output() else {
        return;
    };
    if out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "Playing" {
        let _ = Command::new(&playerctl).arg("pause").status();
        let _ = write_private_file(&voice_dir.join("media_paused.flag"), "1");
    }
}

fn maybe_resume_media(voice_dir: &Path) {
    let flag = voice_dir.join("media_paused.flag");
    if flag.exists() {
        let _ = fs::remove_file(&flag);
        if let Some(playerctl) = find_executable(&["playerctl"]) {
            let _ = Command::new(playerctl).arg("play").status();
        }
    }
}

/// Bricht laufende TTS-Sprachausgabe augenblicklich ab.
pub fn stop_speaking() -> Result<(), String> {
    let voice_dir = ensure_voice_runtime_dir()?;
    let pid_file = voice_dir.join("tts.pid");
    if let Ok(raw) = fs::read_to_string(&pid_file) {
        for tok in raw.split_whitespace() {
            if let Some((pid, st)) = parse_pid_identity(tok) {
                kill_pid_identity_cleanly(pid, st);
            }
        }
    }
    let _ = fs::remove_file(&pid_file);
    maybe_resume_media(&voice_dir);
    Ok(())
}

/// Liest Text nach SecretShield-Filterung und Markdown-Glättung über Piper (oder Fallback) vor.
pub fn speak_text(home_dir: &str, raw_text: &str, opts: &SpeakOptions) -> Result<String, String> {
    let cfg = VoiceConfig::load(home_dir);
    if !cfg.tts.enabled {
        return Ok("Sprachausgabe (TTS) ist in den Einstellungen deaktiviert.".to_string());
    }
    if opts.if_auto && !cfg.tts.auto_speak_on_voice {
        return Ok("Auto-Vorlesen ist deaktiviert.".to_string());
    }

    let _ = stop_speaking();

    let clean_md = clean_markdown_for_speech(raw_text);
    let safe_text = redact_secrets_for_speech(&clean_md);
    let bounded: String = safe_text.chars().take(MAX_SPEECH_CHARS).collect();
    let trimmed = bounded.trim();
    if trimmed.is_empty() {
        return Ok("Kein vorlesbarer Text vorhanden.".to_string());
    }

    let voice_dir = ensure_voice_runtime_dir()?;
    if cfg.tts.auto_pause_media {
        maybe_pause_media(&voice_dir);
    }

    let voice_id = opts.voice_override.as_deref().unwrap_or(&cfg.tts.voice);
    let speed = opts.speed_override.unwrap_or(cfg.tts.speed);

    let result = if let (Some(piper_bin), Some(pw_play_bin)) = (
        find_executable(&["piper", "piper-tts"]),
        find_executable(&["pw-play"]),
    ) {
        match ensure_piper_voice(home_dir, voice_id, opts.allow_download) {
            Ok((onnx_path, json_path)) => speak_with_piper(
                &piper_bin,
                &pw_play_bin,
                &onnx_path,
                &json_path,
                trimmed,
                speed,
                &voice_dir,
            ),
            Err(err) => {
                speak_fallback(trimmed, &voice_dir).map_err(|fb| format!("{} / {}", err, fb))
            }
        }
    } else {
        speak_fallback(trimmed, &voice_dir)
    };

    let _ = fs::remove_file(voice_dir.join("tts.pid"));
    if cfg.tts.auto_pause_media {
        maybe_resume_media(&voice_dir);
    }
    result
}

fn speak_with_piper(
    piper_bin: &str,
    pw_play_bin: &str,
    onnx_path: &Path,
    json_path: &Path,
    text: &str,
    speed: f32,
    voice_dir: &Path,
) -> Result<String, String> {
    let sample_rate = fs::read_to_string(json_path)
        .map(|s| parse_piper_sample_rate(&s))
        .unwrap_or(DEFAULT_PIPER_SAMPLE_RATE);
    let length_scale = format!("{:.3}", speed_to_length_scale(speed));
    let pid_file = voice_dir.join("tts.pid");

    for chunk in split_sentences(text, MAX_CHUNK_CHARS) {
        let mut piper_child = Command::new(piper_bin)
            .args([
                "--model",
                &onnx_path.to_string_lossy(),
                "--length_scale",
                &length_scale,
                "--output-raw",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Piper-Start fehlgeschlagen: {}", e))?;

        let piper_pid = piper_child.id();
        if let Some(mut stdin) = piper_child.stdin.take() {
            let _ = writeln!(stdin, "{}", chunk);
        }
        let Some(piper_stdout) = piper_child.stdout.take() else {
            let _ = piper_child.kill();
            return Err("Piper lieferte keinen Audio-Stream.".to_string());
        };

        let mut play_child = Command::new(pw_play_bin)
            .args([
                "--raw",
                "--rate",
                &sample_rate.to_string(),
                "--channels",
                "1",
                "--format",
                "s16",
                "-",
            ])
            .stdin(Stdio::from(piper_stdout))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                let _ = piper_child.kill();
                format!("pw-play Start fehlgeschlagen: {}", e)
            })?;

        let play_pid = play_child.id();
        let _ = write_private_file(
            &pid_file,
            &format!(
                "{} {}",
                format_pid_identity(piper_pid),
                format_pid_identity(play_pid)
            ),
        );

        let play_status = play_child
            .wait()
            .map_err(|e| format!("Wiedergabe-Fehler: {}", e))?;
        let _ = piper_child.wait();

        // Wenn `tts.pid` von außen (durch `stop_speaking`) gelöscht wurde, sauber abbrechen.
        if !pid_file.exists() || !play_status.success() {
            return Ok("✓ ⏹ Sprachausgabe gestoppt.".to_string());
        }
    }

    Ok("✓ 🔊 Text wurde lokal über Piper vorgelesen.".to_string())
}

fn speak_fallback(text: &str, voice_dir: &Path) -> Result<String, String> {
    let pid_file = voice_dir.join("tts.pid");
    if let Some(espeak) = find_executable(&["espeak-ng"]) {
        let mut child = Command::new(espeak)
            .args(["-v", "de", "--", text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("espeak-ng Start fehlgeschlagen: {}", e))?;
        let _ = write_private_file(&pid_file, &format_pid_identity(child.id()));
        let _ = child.wait();
        return Ok("✓ 🔊 Text über Fallback (`espeak-ng`) vorgelesen.".to_string());
    }
    if let Some(spd) = find_executable(&["spd-say"]) {
        let mut child = Command::new(spd)
            .args(["-w", "-l", "de", "--", text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spd-say Start fehlgeschlagen: {}", e))?;
        let _ = write_private_file(&pid_file, &format_pid_identity(child.id()));
        let _ = child.wait();
        return Ok("✓ 🔊 Text über Fallback (`spd-say`) vorgelesen.".to_string());
    }
    Err("Keine lokale TTS-Engine gefunden (piper, espeak-ng oder spd-say fehlt).".to_string())
}

/// Liest die aktuelle X11/Wayland-Auswahl (`wl-paste --primary`) oder Zwischenablage vor.
pub fn speak_selection(home_dir: &str) -> Result<String, String> {
    let wl_paste =
        find_executable(&["wl-paste"]).ok_or_else(|| "`wl-paste` nicht gefunden.".to_string())?;
    let primary = Command::new(&wl_paste)
        .args(["--primary", "--no-newline"])
        .output();
    let mut text = primary
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    if text.is_empty() {
        let clip = Command::new(&wl_paste).arg("--no-newline").output();
        text = clip
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
    }

    if text.is_empty() {
        return Err("Weder Textauswahl noch Zwischenablage enthält Text zum Vorlesen.".to_string());
    }
    speak_text(home_dir, &text, &SpeakOptions::default())
}

/// Führt `whisper-cli` als Einmal-Prozess aus (Finish-to-Standby = 0 MB VRAM nach Beendigung).
pub fn transcribe_wav(home_dir: &str, wav_path: &Path, cfg: &SttConfig) -> Result<String, String> {
    let meta = fs::metadata(wav_path).map_err(|_| "Aufnahme-Datei fehlt.".to_string())?;
    if meta.len() < 1000 {
        return Ok(String::new());
    }

    let whisper_bin = find_executable(&["whisper-cli"])
        .ok_or_else(|| "`whisper-cli` nicht installiert.".to_string())?;
    let model_path = ensure_whisper_model(home_dir, &cfg.model, true)?;

    let lang = match cfg.language.trim().to_lowercase().as_str() {
        "de" => "de",
        "en" => "en",
        _ => "auto",
    };

    let mut cmd = Command::new(&whisper_bin);
    cmd.args([
        "-m",
        &model_path.to_string_lossy(),
        "-f",
        &wav_path.to_string_lossy(),
        "-np",
        "-nt",
        "-t",
        "4",
        "-l",
        lang,
    ]);
    if lang == "auto" {
        cmd.args([
            "--prompt",
            "Hallo, das ist ein Gespräch auf Deutsch oder Englisch.",
        ]);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Whisper-Ausführung fehlgeschlagen: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "Whisper beendet mit Fehler: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }

    Ok(clean_whisper_transcript(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

fn clean_whisper_transcript(raw: &str) -> String {
    let mut parts = Vec::new();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        if (s.starts_with('*') && s.ends_with('*'))
            || (s.starts_with('[') && s.ends_with(']'))
            || (s.starts_with('(') && s.ends_with(')'))
        {
            continue;
        }
        parts.push(s);
    }
    parts.join(" ").trim().to_string()
}

/// Globales Toggle-Diktat ohne `/dev/input`-Polling:
/// Erster Aufruf startet `pw-record`, zweiter Aufruf stoppt, transkribiert und tippt per `wtype`.
pub fn dictate_toggle(home_dir: &str) -> Result<String, String> {
    let cfg = VoiceConfig::load(home_dir);
    if !cfg.stt.enabled {
        notify(
            "Balo Diktat",
            "Spracheingabe ist in den Einstellungen deaktiviert.",
            2500,
        );
        return Ok("STT deaktiviert.".to_string());
    }

    let voice_dir = ensure_voice_runtime_dir()?;
    let pid_file = voice_dir.join("dictate.pid");
    let wav_file = voice_dir.join("dictate.wav");

    if let Ok(raw_pid) = fs::read_to_string(&pid_file) {
        if let Some((pid, st)) = parse_pid_identity(raw_pid.trim()) {
            if pid_matches_identity(pid, st) {
                kill_pid_identity_cleanly(pid, st);
                let _ = fs::remove_file(&pid_file);
                notify("⏳ Transkribiere…", "Whisper verarbeitet Audio…", 5000);

                let text = transcribe_wav(home_dir, &wav_file, &cfg.stt)?;
                let _ = fs::remove_file(&wav_file);
                if cfg.stt.auto_pause_media {
                    maybe_resume_media(&voice_dir);
                }

                if text.is_empty() {
                    notify("— Keine Sprache", "Es wurde kein Text erkannt.", 2000);
                    return Ok(String::new());
                }

                notify("✓ Eingefügt", &text, 3000);
                if let Some(wtype) = find_executable(&["wtype"]) {
                    let typed = Command::new(wtype)
                        .args(["--", &format!("{} ", text)])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if typed {
                        return Ok(text);
                    }
                }
                if let Some(wl_copy) = find_executable(&["wl-copy"]) {
                    let _ = Command::new(wl_copy).arg(&text).status();
                }
                return Ok(text);
            }
        }
        let _ = fs::remove_file(&pid_file);
    }

    if cfg.stt.auto_pause_media {
        maybe_pause_media(&voice_dir);
    }
    let _ = fs::remove_file(&wav_file);

    let pw_record = find_executable(&["pw-record"])
        .ok_or_else(|| "`pw-record` (PipeWire) nicht gefunden.".to_string())?;
    let child = Command::new(pw_record)
        .args([
            "--rate",
            "16000",
            "--channels",
            "1",
            &wav_file.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Aufnahme-Start fehlgeschlagen: {}", e))?;

    write_private_file(&pid_file, &format_pid_identity(child.id()))?;
    notify(
        "🎙 Diktat aktiv",
        "Shortcut erneut drücken zum Transkribieren & Einfügen…",
        20000,
    );
    Ok("recording".to_string())
}

/// Startet die Aufnahme für die Astal-Pill-Omni-Bar.
pub fn pill_start(home_dir: &str) -> Result<serde_json::Value, String> {
    let cfg = VoiceConfig::load(home_dir);
    if !cfg.stt.enabled {
        return Ok(serde_json::json!({"ok": false, "recording": false, "error": "STT disabled"}));
    }
    let voice_dir = ensure_voice_runtime_dir()?;
    let pid_file = voice_dir.join("pill.pid");
    let wav_file = voice_dir.join("pill.wav");

    if let Ok(raw_pid) = fs::read_to_string(&pid_file) {
        if let Some((pid, st)) = parse_pid_identity(raw_pid.trim()) {
            if pid_matches_identity(pid, st) {
                return Ok(serde_json::json!({"ok": true, "recording": true}));
            }
        }
    }

    if cfg.stt.auto_pause_media {
        maybe_pause_media(&voice_dir);
    }
    let _ = fs::remove_file(&wav_file);

    let pw_record =
        find_executable(&["pw-record"]).ok_or_else(|| "`pw-record` nicht gefunden.".to_string())?;
    let child = Command::new(pw_record)
        .args([
            "--rate",
            "16000",
            "--channels",
            "1",
            &wav_file.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Aufnahme-Start fehlgeschlagen: {}", e))?;

    write_private_file(&pid_file, &format_pid_identity(child.id()))?;
    Ok(serde_json::json!({"ok": true, "recording": true}))
}

/// Stoppt die Pill-Aufnahme, transkribiert lokal und löscht das Audio sofort wieder.
pub fn pill_stop(home_dir: &str) -> Result<serde_json::Value, String> {
    let cfg = VoiceConfig::load(home_dir);
    let voice_dir = ensure_voice_runtime_dir()?;
    let pid_file = voice_dir.join("pill.pid");
    let wav_file = voice_dir.join("pill.wav");

    if let Ok(raw_pid) = fs::read_to_string(&pid_file) {
        if let Some((pid, st)) = parse_pid_identity(raw_pid.trim()) {
            kill_pid_identity_cleanly(pid, st);
        }
        let _ = fs::remove_file(&pid_file);
    }

    let text = if wav_file.exists() {
        transcribe_wav(home_dir, &wav_file, &cfg.stt).unwrap_or_default()
    } else {
        String::new()
    };
    let _ = fs::remove_file(&wav_file);
    if cfg.stt.auto_pause_media {
        maybe_resume_media(&voice_dir);
    }

    Ok(serde_json::json!({"ok": true, "text": text}))
}

/// Liefert den aktuellen Status von STT/TTS als strukturiertes JSON.
pub fn status_json(home_dir: &str) -> serde_json::Value {
    let cfg = VoiceConfig::load(home_dir);
    let runtime = ensure_voice_runtime_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let (stt_file, _) = resolve_whisper_model_spec(&cfg.stt.model);
    let stt_ready = models_base_dir(home_dir).join(stt_file).is_file();
    let (tts_id, _) = resolve_piper_voice_spec(&cfg.tts.voice).unwrap_or((
        "de_DE-thorsten-medium",
        "de/de_DE/thorsten/medium/de_DE-thorsten-medium",
    ));
    let tts_ready = piper_models_dir(home_dir)
        .join(format!("{}.onnx", tts_id))
        .is_file();

    serde_json::json!({
        "ok": true,
        "runtime_dir": runtime,
        "binaries": {
            "whisper_cli": find_executable(&["whisper-cli"]),
            "piper": find_executable(&["piper", "piper-tts"]),
            "pw_record": find_executable(&["pw-record"]),
            "pw_play": find_executable(&["pw-play"]),
            "wtype": find_executable(&["wtype"]),
            "espeak_ng": find_executable(&["espeak-ng"]),
            "spd_say": find_executable(&["spd-say"]),
        },
        "stt": {
            "enabled": cfg.stt.enabled,
            "model": cfg.stt.model,
            "language": cfg.stt.language,
            "model_installed": stt_ready,
        },
        "tts": {
            "enabled": cfg.tts.enabled,
            "voice": cfg.tts.voice,
            "speed": cfg.tts.speed,
            "auto_speak_on_voice": cfg.tts.auto_speak_on_voice,
            "voice_installed": tts_ready,
        }
    })
}

/// CLI-Einstiegspunkt für `balonixos-orchestrator voice ...` bzw. `balonix-voice ...`.
pub fn handle_cli(args: &[String]) {
    let home_dir = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");

    match sub {
        "status" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&status_json(&home_dir)).unwrap()
            );
        }
        "dictate" => match dictate_toggle(&home_dir) {
            Ok(out) => {
                if !out.is_empty() && out != "recording" {
                    println!("{}", out);
                }
            }
            Err(e) => {
                eprintln!("Fehler: {}", e);
                std::process::exit(1);
            }
        },
        "pill-start" => match pill_start(&home_dir) {
            Ok(val) => println!("{}", val),
            Err(e) => {
                println!("{}", serde_json::json!({"ok": false, "error": e}));
                std::process::exit(1);
            }
        },
        "pill-stop" => match pill_stop(&home_dir) {
            Ok(val) => println!("{}", val),
            Err(e) => {
                println!(
                    "{}",
                    serde_json::json!({"ok": false, "text": "", "error": e})
                );
                std::process::exit(1);
            }
        },
        "stop" => {
            if let Err(e) = stop_speaking() {
                eprintln!("Fehler: {}", e);
                std::process::exit(1);
            }
        }
        "speak" => {
            let mut opts = SpeakOptions::default();
            let mut selection = false;
            let mut text_parts = Vec::new();
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--if-auto" => opts.if_auto = true,
                    "--selection" => selection = true,
                    "--no-download" => opts.allow_download = false,
                    "--voice" => {
                        if let Some(v) = args.get(i + 1) {
                            opts.voice_override = Some(v.clone());
                            i += 1;
                        }
                    }
                    "--speed" => {
                        if let Some(v) = args.get(i + 1) {
                            if let Ok(sp) = v.parse::<f32>() {
                                opts.speed_override = Some(sp);
                            }
                            i += 1;
                        }
                    }
                    other => text_parts.push(other.to_string()),
                }
                i += 1;
            }
            let res = if selection {
                speak_selection(&home_dir)
            } else {
                speak_text(&home_dir, &text_parts.join(" "), &opts)
            };
            match res {
                Ok(msg) => println!("{}", msg),
                Err(e) => {
                    eprintln!("Fehler: {}", e);
                    std::process::exit(1);
                }
            }
        }
        "download-stt" => {
            let model = args.get(1).map(|s| s.as_str()).unwrap_or("small");
            match ensure_whisper_model(&home_dir, model, true) {
                Ok(p) => println!("✓ Modell bereit: {}", p.display()),
                Err(e) => {
                    eprintln!("Fehler: {}", e);
                    std::process::exit(1);
                }
            }
        }
        "download-voice" => {
            let voice = args
                .get(1)
                .map(|s| s.as_str())
                .unwrap_or("de_DE-thorsten-medium");
            match ensure_piper_voice(&home_dir, voice, true) {
                Ok((onnx, _)) => println!("✓ Stimme bereit: {}", onnx.display()),
                Err(e) => {
                    eprintln!("Fehler: {}", e);
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("Verwendung: balonix-voice <status|dictate|pill-start|pill-stop|speak|stop|download-stt|download-voice>");
            std::process::exit(2);
        }
    }
}
