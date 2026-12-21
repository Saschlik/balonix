use evdev::InputEventKind;
use rand::seq::SliceRandom;
use rand::Rng;
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Source};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::mpsc;

#[derive(Deserialize, Debug)]
struct Config {
    defaults: Vec<String>,
    mappings: HashMap<String, String>,
}

#[derive(Clone)]
struct DecodedSound {
    samples: Arc<Vec<i16>>,
    channels: u16,
    sample_rate: u32,
}

enum AudioCmd {
    PlayInput(Arc<DecodedSound>),
    PlayEvent {
        name: String,
        sound: Arc<DecodedSound>,
        volume_scale: f32,
        humanize: bool,
    },
    Reconnect,
    SetVolume(f32),
    SetEventVolume(f32),
    SetHumanize(bool),
}

fn resolve_config_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let default_cfg = PathBuf::from(&home).join(".config/clickclick");
    if default_cfg.exists() || fs::create_dir_all(&default_cfg).is_ok() {
        default_cfg
    } else {
        PathBuf::from(".")
    }
}

fn resolve_socket_path() -> PathBuf {
    if let Ok(runtime) = env::var("XDG_RUNTIME_DIR") {
        let trimmed = runtime.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("clickclick.sock");
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/clickclick-{}.sock", uid))
}

fn load_volume_value(config_dir: &Path, filename: &str, env_var: &str, default: f32) -> f32 {
    let parse_vol = |raw: &str| -> Option<f32> {
        raw.trim().parse::<f32>().ok().map(|v| {
            if v > 2.0 {
                (v / 100.0).clamp(0.0, 2.0)
            } else {
                v.clamp(0.0, 2.0)
            }
        })
    };
    if let Ok(content) = fs::read_to_string(config_dir.join(filename)) {
        if let Some(v) = parse_vol(&content) {
            return v;
        }
    }
    if let Ok(env_v) = env::var(env_var) {
        if let Some(v) = parse_vol(&env_v) {
            return v;
        }
    }
    default
}

fn load_bool_config(config_dir: &Path, filename: &str, env_var: &str, default: bool) -> bool {
    let parse_bool = |raw: &str| -> bool {
        let val = raw.trim().to_lowercase();
        val == "true" || val == "1" || val == "on" || val == "yes"
    };
    if let Ok(content) = fs::read_to_string(config_dir.join(filename)) {
        return parse_bool(&content);
    }
    if let Ok(env_v) = env::var(env_var) {
        return parse_bool(&env_v);
    }
    default
}

fn load_volume_config(config_dir: &Path) -> f32 {
    load_volume_value(config_dir, "volume.txt", "CLICKCLICK_VOLUME", 0.75)
}

fn load_event_volume(config_dir: &Path) -> f32 {
    load_volume_value(config_dir, "event_volume.txt", "CLICKCLICK_EVENT_VOLUME", 0.65)
}

fn load_humanize_config(config_dir: &Path) -> bool {
    load_bool_config(config_dir, "humanize.txt", "CLICKCLICK_HUMANIZE", true)
}

fn load_mice_config(config_dir: &Path) -> bool {
    load_bool_config(config_dir, "enable_mice.txt", "ENABLE_MICE", true)
}

fn load_input_enabled(config_dir: &Path) -> bool {
    load_bool_config(config_dir, "enabled.txt", "CLICKCLICK_INPUT_ENABLED", true)
}

fn load_events_enabled(config_dir: &Path) -> bool {
    load_bool_config(config_dir, "enable_events.txt", "CLICKCLICK_EVENTS_ENABLED", true)
}

fn dir_has_audio_files(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("ogg") {
                    return true;
                }
            }
        }
    }
    false
}

fn resolve_events_dir(config_dir: &Path) -> Option<PathBuf> {
    let mut candidates = vec![
        config_dir.join("events/active"),
        config_dir.join("events/balonix"),
    ];
    let direct_events = config_dir.join("events");
    if dir_has_audio_files(&direct_events) {
        candidates.push(direct_events);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            candidates.push(bin_dir.join("../share/clickclick/events/balonix"));
            candidates.push(bin_dir.join("../events/balonix"));
        }
    }
    candidates.push(PathBuf::from("events/balonix"));
    candidates.push(PathBuf::from("/run/current-system/sw/share/clickclick/events/balonix"));
    candidates.push(PathBuf::from("/usr/local/share/clickclick/events/balonix"));
    candidates.push(PathBuf::from("/usr/share/clickclick/events/balonix"));

    candidates.into_iter().find(|p| p.is_dir() && dir_has_audio_files(p))
}

fn decode_sound_file(path: &Path) -> Option<Arc<DecodedSound>> {
    match fs::read(path) {
        Ok(bytes) => match Decoder::new(Cursor::new(bytes)) {
            Ok(decoder) => {
                let channels = decoder.channels();
                let sample_rate = decoder.sample_rate();
                let samples: Vec<i16> = decoder.collect();
                Some(Arc::new(DecodedSound {
                    samples: Arc::new(samples),
                    channels,
                    sample_rate,
                }))
            }
            Err(e) => {
                eprintln!("\x1b[1;33m[WARN]\x1b[0m Failed to decode {:?}: {:?}", path, e);
                None
            }
        },
        Err(e) => {
            eprintln!("\x1b[1;33m[WARN]\x1b[0m Failed to read {:?}: {:?}", path, e);
            None
        }
    }
}

fn load_event_sounds(events_dir: &Path) -> HashMap<String, Arc<DecodedSound>> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir(events_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(ext) = p.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("wav") && !ext.eq_ignore_ascii_case("ogg") {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(decoded) = decode_sound_file(&p) {
            map.insert(stem.to_lowercase(), decoded);
        }
    }
    map
}

fn play_with_reconnect(
    stream: &mut Option<OutputStream>,
    stream_handle: &mut Option<OutputStreamHandle>,
    try_connect: &dyn Fn() -> (Option<OutputStream>, Option<OutputStreamHandle>),
    sound: &DecodedSound,
    speed: f32,
    eff_vol: f32,
) {
    if stream_handle.is_none() {
        let (s, h) = try_connect();
        *stream = s;
        *stream_handle = h;
    }

    let make_source = || {
        SamplesBuffer::new(sound.channels, sound.sample_rate, sound.samples.as_ref().clone())
            .speed(speed)
            .amplify(eff_vol)
    };

    if let Some(ref handle) = stream_handle {
        if let Err(e) = handle.play_raw(make_source().convert_samples()) {
            eprintln!("\x1b[1;33m[WARN]\x1b[0m Play error: {:?}. Reconnecting audio stream...", e);
            *stream = None;
            *stream_handle = None;
            let (s, h) = try_connect();
            *stream = s;
            *stream_handle = h;
            if let Some(ref handle2) = stream_handle {
                let _ = handle2.play_raw(make_source().convert_samples());
            }
        }
    }
}

fn start_audio_engine(
    initial_volume: f32,
    initial_event_volume: f32,
    initial_humanize: bool,
) -> mpsc::UnboundedSender<AudioCmd> {
    let (tx, mut rx) = mpsc::unbounded_channel::<AudioCmd>();

    std::thread::spawn(move || {
        let try_connect = || -> (Option<OutputStream>, Option<OutputStreamHandle>) {
            match OutputStream::try_default() {
                Ok((s, h)) => (Some(s), Some(h)),
                Err(e) => {
                    eprintln!("\x1b[1;33m[WARN]\x1b[0m Audio output open error: {:?}", e);
                    (None, None)
                }
            }
        };

        let (_s, _h) = try_connect();
        let mut stream: Option<OutputStream> = _s;
        let mut stream_handle: Option<OutputStreamHandle> = _h;
        let mut volume = initial_volume;
        let mut event_volume = initial_event_volume;
        let mut humanize = initial_humanize;
        let mut last_event_played: HashMap<String, Instant> = HashMap::new();

        while let Some(cmd) = rx.blocking_recv() {
            match cmd {
                AudioCmd::PlayInput(sound) => {
                    let mut rng = rand::thread_rng();
                    let speed = if humanize { rng.gen_range(0.975..1.025) } else { 1.0 };
                    let vol_jitter = if humanize { rng.gen_range(0.95..1.05) } else { 1.0 };
                    let eff_vol = (volume * vol_jitter).clamp(0.0, 2.0);
                    play_with_reconnect(&mut stream, &mut stream_handle, &try_connect, &sound, speed, eff_vol);
                }
                AudioCmd::PlayEvent {
                    name,
                    sound,
                    volume_scale,
                    humanize: ev_humanize,
                } => {
                    let cooldown = if name == "volume_tick" {
                        Duration::from_millis(35)
                    } else {
                        Duration::from_millis(70)
                    };
                    let now = Instant::now();
                    if let Some(prev) = last_event_played.get(&name) {
                        if now.duration_since(*prev) < cooldown {
                            continue;
                        }
                    }
                    last_event_played.insert(name, now);

                    let (speed, vol_jitter) = if ev_humanize {
                        let mut rng = rand::thread_rng();
                        (rng.gen_range(0.985..1.015), rng.gen_range(0.97..1.03))
                    } else {
                        (1.0, 1.0)
                    };
                    let eff_vol = (event_volume * volume_scale * vol_jitter).clamp(0.0, 2.0);
                    if eff_vol <= 0.0001 {
                        continue;
                    }
                    play_with_reconnect(&mut stream, &mut stream_handle, &try_connect, &sound, speed, eff_vol);
                }
                AudioCmd::Reconnect => {
                    println!("\x1b[1;34m[AUDIO]\x1b[0m Reconnecting audio output stream (SIGUSR1 / Sink Change)...");
                    stream = None;
                    stream_handle = None;
                    let (s, h) = try_connect();
                    stream = s;
                    stream_handle = h;
                    if stream_handle.is_some() {
                        println!("\x1b[1;32m[+]\x1b[0m Audio output reconnected successfully.");
                    }
                }
                AudioCmd::SetVolume(v) => {
                    println!("\x1b[1;36m[AUDIO]\x1b[0m Input volume updated: {:.2}", v);
                    volume = v;
                }
                AudioCmd::SetEventVolume(v) => {
                    println!("\x1b[1;36m[AUDIO]\x1b[0m Event volume updated: {:.2}", v);
                    event_volume = v;
                }
                AudioCmd::SetHumanize(h) => {
                    println!("\x1b[1;36m[AUDIO]\x1b[0m Humanize mode: {}", h);
                    humanize = h;
                }
            }
        }
    });

    tx
}

fn reload_runtime_config(
    config_dir: &Path,
    input_enabled: &AtomicBool,
    enable_mice: &AtomicBool,
    events_enabled: &AtomicBool,
    audio_tx: &mpsc::UnboundedSender<AudioCmd>,
) {
    let inp = load_input_enabled(config_dir);
    let m = load_mice_config(config_dir);
    let ev = load_events_enabled(config_dir);
    let v = load_volume_config(config_dir);
    let ev_v = load_event_volume(config_dir);
    let h = load_humanize_config(config_dir);

    input_enabled.store(inp, Ordering::Relaxed);
    enable_mice.store(m, Ordering::Relaxed);
    events_enabled.store(ev, Ordering::Relaxed);

    println!(
        "\x1b[1;36m[RELOAD]\x1b[0m Input: {}, Mice: {}, Events: {}, Vol: {:.2}, EventVol: {:.2}, Humanize: {}",
        inp, m, ev, v, ev_v, h
    );
    let _ = audio_tx.send(AudioCmd::SetVolume(v));
    let _ = audio_tx.send(AudioCmd::SetEventVolume(ev_v));
    let _ = audio_tx.send(AudioCmd::SetHumanize(h));
}

fn start_ipc_server(
    sock_path: PathBuf,
    config_dir: PathBuf,
    event_sounds: Arc<HashMap<String, Arc<DecodedSound>>>,
    input_enabled: Arc<AtomicBool>,
    enable_mice: Arc<AtomicBool>,
    events_enabled: Arc<AtomicBool>,
    audio_tx: mpsc::UnboundedSender<AudioCmd>,
) {
    if sock_path.exists() {
        let _ = fs::remove_file(&sock_path);
    }
    if let Some(parent) = sock_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let listener = match UnixListener::bind(&sock_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("\x1b[1;33m[WARN]\x1b[0m Could not bind IPC socket {:?}: {:?}", sock_path, e);
            return;
        }
    };
    let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600));
    println!("\x1b[1;32m[IPC]\x1b[0m Listening on {:?}", sock_path);

    std::thread::spawn(move || {
        for stream_res in listener.incoming() {
            let Ok(mut stream) = stream_res else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

            let Ok(stream_read) = stream.try_clone() else {
                continue;
            };
            let mut reader = BufReader::new(stream_read);
            let mut raw_buf = Vec::with_capacity(256);
            loop {
                raw_buf.clear();
                let mut limited = (&mut reader).take(256);
                let Ok(n) = limited.read_until(b'\n', &mut raw_buf) else {
                    break;
                };
                if n == 0 {
                    break;
                }
                let line = String::from_utf8_lossy(&raw_buf);
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let mut parts = trimmed.split_whitespace();
                let Some(cmd) = parts.next() else {
                    continue;
                };
                match cmd {
                    "ping" => {
                        let _ = stream.write_all(b"pong\n");
                    }
                    "play" => {
                        if let Some(name_raw) = parts.next() {
                            let name = name_raw.to_lowercase();
                            let scale = parts
                                .next()
                                .and_then(|s| s.parse::<f32>().ok())
                                .unwrap_or(1.0)
                                .clamp(0.0, 2.0);
                            if events_enabled.load(Ordering::Relaxed) {
                                if let Some(sound) = event_sounds.get(&name) {
                                    let _ = audio_tx.send(AudioCmd::PlayEvent {
                                        name,
                                        sound: sound.clone(),
                                        volume_scale: scale,
                                        humanize: false,
                                    });
                                }
                            }
                        }
                    }
                    "reload" => {
                        reload_runtime_config(
                            &config_dir,
                            &input_enabled,
                            &enable_mice,
                            &events_enabled,
                            &audio_tx,
                        );
                    }
                    "reconnect" => {
                        let _ = audio_tx.send(AudioCmd::Reconnect);
                    }
                    _ => {}
                }
            }
        }
    });
}

fn emit_event_client(event_name: &str, scale_opt: Option<&str>) {
    let sock_path = resolve_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock_path) else {
        return;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(150)));
    let payload = match scale_opt {
        Some(s) => format!("play {} {}\n", event_name.trim(), s.trim()),
        None => format!("play {}\n", event_name.trim()),
    };
    let _ = stream.write_all(payload.as_bytes());
}

fn list_events_client() {
    let config_dir = resolve_config_dir();
    let Some(events_dir) = resolve_events_dir(&config_dir) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&events_dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let ext = p.extension().and_then(|s| s.to_str())?;
            if ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("ogg") {
                p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_lowercase())
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        println!("{}", name);
    }
}

fn print_help() {
    let sock_path = resolve_socket_path();
    println!(
        "\x1b[1;32mClickClick Daemon (clickclickd)\x1b[0m v{} — Low-latency input & UI event acoustic feedback daemon
Usage:
  clickclickd [OPTIONS] [ASSET_DIR]

Arguments:
  [ASSET_DIR]               Path to switch preset directory containing config.json and audio files
                            (Default: ~/.config/clickclick/active or system/repo presets/balonix_cream)

Options:
  --emit <event> [scale]    Trigger a preloaded UI event sound via Unix socket and exit
  --play <event> [scale]    Alias for --emit
  --list-events             List available UI event sound names and exit
  -h, --help                Print this help message
  -V, --version             Print version information

IPC Socket:
  {:?}
  Commands: ping | play <event> [scale] | reload | reconnect

Signals:
  SIGUSR1                   Reconnect audio output stream (e.g. after PipeWire default sink switch)
  SIGUSR2                   Hot-reload input, mouse, event, and volume settings without restarting",
        env!("CARGO_PKG_VERSION"),
        sock_path
    );
}

fn resolve_default_asset_dir() -> Option<PathBuf> {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let mut candidates = vec![
        PathBuf::from(&home).join(".config/clickclick/active"),
        PathBuf::from("presets/balonix_cream"),
    ];
    if let Ok(exe) = env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            candidates.push(bin_dir.join("../share/clickclick/presets/balonix_cream"));
            candidates.push(bin_dir.join("../presets/balonix_cream"));
        }
    }
    candidates.push(PathBuf::from("/run/current-system/sw/share/clickclick/presets/balonix_cream"));
    candidates.push(PathBuf::from("/usr/local/share/clickclick/presets/balonix_cream"));
    candidates.push(PathBuf::from("/usr/share/clickclick/presets/balonix_cream"));

    candidates.into_iter().find(|p| p.join("config.json").exists())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Ok(());
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("clickclickd {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--emit" || a == "--play") {
        if let Some(ev_name) = args.get(pos + 1) {
            let scale_opt = args.get(pos + 2).map(|s| s.as_str());
            emit_event_client(ev_name, scale_opt);
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--list-events") {
        list_events_client();
        return Ok(());
    }

    // Elevate priority if permissions allow
    unsafe {
        libc::nice(-10);
    }

    let config_dir = resolve_config_dir();
    let sock_path = resolve_socket_path();

    let pid_file = config_dir.join("daemon.pid");
    let _ = fs::write(&pid_file, format!("{}\n", std::process::id()));

    let enable_trackpads = env::var("ENABLE_TRACKPADS")
        .unwrap_or_else(|_| "false".to_string())
        .to_lowercase() == "true";

    let raw_identifiers = env::var("WC_TRACKPAD_IDS").unwrap_or_else(|_| "touchpad,trackpad".to_string());
    let trackpad_keywords: Vec<String> = raw_identifiers
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let initial_volume = load_volume_config(&config_dir);
    let initial_event_volume = load_event_volume(&config_dir);
    let initial_humanize = load_humanize_config(&config_dir);
    let initial_mice = load_mice_config(&config_dir);
    let initial_input_enabled = load_input_enabled(&config_dir);
    let initial_events_enabled = load_events_enabled(&config_dir);

    let enable_mice = Arc::new(AtomicBool::new(initial_mice));
    let input_enabled = Arc::new(AtomicBool::new(initial_input_enabled));
    let events_enabled = Arc::new(AtomicBool::new(initial_events_enabled));

    println!(
        "\x1b[1;34m[INIT]\x1b[0m Input: {}, Mice: {}, Events: {}, Vol: {:.2}, EventVol: {:.2}, Humanize: {}",
        initial_input_enabled,
        initial_mice,
        initial_events_enabled,
        initial_volume,
        initial_event_volume,
        initial_humanize
    );

    let audio_tx = start_audio_engine(initial_volume, initial_event_volume, initial_humanize);

    // Preload desktop UI event sounds
    let event_sounds_map = if let Some(events_dir) = resolve_events_dir(&config_dir) {
        let loaded = load_event_sounds(&events_dir);
        println!("\x1b[1;32m[+]\x1b[0m Loaded {} UI event sounds from {:?}", loaded.len(), events_dir);
        loaded
    } else {
        HashMap::new()
    };
    let event_sounds = Arc::new(event_sounds_map);

    // Preload keyboard/mouse preset (non-fatal if UI event sounds are available)
    let asset_dir: Option<PathBuf> = if args.len() > 1 && !args[1].starts_with('-') {
        Some(PathBuf::from(&args[1]))
    } else {
        resolve_default_asset_dir()
    };

    let mut sounds: HashMap<String, Arc<DecodedSound>> = HashMap::new();
    let mut sound_cache: Vec<Option<Arc<DecodedSound>>> = vec![None; 65536];
    let mut default_sound_objs: Vec<Arc<DecodedSound>> = Vec::new();
    let mut mouse_sound: Option<Arc<DecodedSound>> = None;

    if let Some(ref dir) = asset_dir {
        let mouse_p1 = dir.join("mouse.wav");
        let mouse_p2 = dir.parent().unwrap_or_else(|| dir).join("mouse.wav");
        let target_path = if mouse_p1.exists() {
            Some(mouse_p1)
        } else if mouse_p2.exists() {
            Some(mouse_p2)
        } else {
            None
        };
        if let Some(p) = target_path {
            mouse_sound = decode_sound_file(&p);
            if mouse_sound.is_some() {
                println!("\x1b[1;32m[+]\x1b[0m Soft mouse click sound loaded: {:?}", p);
            }
        }

        let config_path = dir.join("config.json");
        if config_path.exists() {
            if let Ok(config_str) = fs::read_to_string(&config_path) {
                if let Ok(config) = serde_json::from_str::<Config>(&config_str) {
                    let mut required_sounds = HashSet::new();
                    for v in &config.defaults {
                        required_sounds.insert(v.clone());
                    }
                    for v in config.mappings.values() {
                        required_sounds.insert(v.clone());
                    }
                    for filename in required_sounds {
                        let path = dir.join(&filename);
                        if let Some(decoded) = decode_sound_file(&path) {
                            sounds.insert(filename, decoded);
                        }
                    }
                    for (code_str, filename) in config.mappings.iter() {
                        if let Ok(code) = code_str.parse::<usize>() {
                            if code < 65536 {
                                if let Some(s) = sounds.get(filename) {
                                    sound_cache[code] = Some(s.clone());
                                }
                            }
                        }
                    }
                    default_sound_objs = config
                        .defaults
                        .iter()
                        .filter_map(|f| sounds.get(f).cloned())
                        .collect();
                }
            }
        }
    }

    if sounds.is_empty() && event_sounds.is_empty() {
        eprintln!("\x1b[1;31m[ERROR]\x1b[0m Neither keyboard preset sounds nor UI event sounds could be loaded.");
        std::process::exit(1);
    }

    // Start Unix socket IPC server
    start_ipc_server(
        sock_path.clone(),
        config_dir.clone(),
        event_sounds.clone(),
        input_enabled.clone(),
        enable_mice.clone(),
        events_enabled.clone(),
        audio_tx.clone(),
    );

    // Watch for SIGUSR1 (stream reconnect)
    let audio_tx_sig1 = audio_tx.clone();
    tokio::spawn(async move {
        if let Ok(mut sig) = signal(SignalKind::user_defined1()) {
            while sig.recv().await.is_some() {
                let _ = audio_tx_sig1.send(AudioCmd::Reconnect);
            }
        }
    });

    // Watch for SIGUSR2 (config reload: input/mice/events/volumes/humanize)
    let audio_tx_sig2 = audio_tx.clone();
    let config_dir_sig = config_dir.clone();
    let input_enabled_sig = input_enabled.clone();
    let enable_mice_sig = enable_mice.clone();
    let events_enabled_sig = events_enabled.clone();
    tokio::spawn(async move {
        if let Ok(mut sig) = signal(SignalKind::user_defined2()) {
            while sig.recv().await.is_some() {
                reload_runtime_config(
                    &config_dir_sig,
                    &input_enabled_sig,
                    &enable_mice_sig,
                    &events_enabled_sig,
                    &audio_tx_sig2,
                );
            }
        }
    });

    // Watch for SIGTERM / SIGINT (cleanly remove socket and PID file)
    let sock_term = sock_path.clone();
    let pid_term = pid_file.clone();
    tokio::spawn(async move {
        if let Ok(mut sig) = signal(SignalKind::terminate()) {
            if sig.recv().await.is_some() {
                let _ = fs::remove_file(&sock_term);
                let _ = fs::remove_file(&pid_term);
                std::process::exit(0);
            }
        }
    });
    let sock_int = sock_path.clone();
    let pid_int = pid_file.clone();
    tokio::spawn(async move {
        if let Ok(mut sig) = signal(SignalKind::interrupt()) {
            if sig.recv().await.is_some() {
                let _ = fs::remove_file(&sock_int);
                let _ = fs::remove_file(&pid_int);
                std::process::exit(0);
            }
        }
    });

    let mouse_sound_arc = Arc::new(mouse_sound);
    let cache_arc = Arc::new(sound_cache);
    let defaults_arc = Arc::new(default_sound_objs);

    println!("\x1b[1;34m[CORE]\x1b[0m Engine started. Monitoring devices & IPC...");

    let mut monitored_devices = HashSet::new();
    let (tx_dead, mut rx_dead) = mpsc::unbounded_channel::<String>();

    loop {
        while let Ok(dead_path) = rx_dead.try_recv() {
            monitored_devices.remove(&dead_path);
        }

        if input_enabled.load(Ordering::Relaxed) {
            let devices = evdev::enumerate();
            for (path, device) in devices {
                let path_str = path.to_string_lossy().to_string();
                if monitored_devices.contains(&path_str) {
                    continue;
                }

                let name = device.name().unwrap_or("").to_lowercase();
                if !enable_trackpads && trackpad_keywords.iter().any(|k| name.contains(k)) {
                    continue;
                }

                if device.supported_keys().is_some() {
                    println!("\x1b[1;32m[+]\x1b[0m Connected: {}", name);
                    monitored_devices.insert(path_str.clone());

                    let cache = cache_arc.clone();
                    let defaults = defaults_arc.clone();
                    let mouse_sound = mouse_sound_arc.clone();
                    let mice_enabled = enable_mice.clone();
                    let inp_enabled = input_enabled.clone();
                    let audio_tx = audio_tx.clone();
                    let tx = tx_dead.clone();

                    if let Ok(mut event_stream) = device.into_event_stream() {
                        tokio::spawn(async move {
                            while let Ok(event) = event_stream.next_event().await {
                                if !inp_enabled.load(Ordering::Relaxed) {
                                    continue;
                                }
                                if event.value() == 1 {
                                    if let InputEventKind::Key(key) = event.kind() {
                                        let code = key.0 as usize;
                                        if (272..=319).contains(&code) {
                                            if mice_enabled.load(Ordering::Relaxed) {
                                                if let Some(ref m_sound) = *mouse_sound {
                                                    let _ = audio_tx.send(AudioCmd::PlayInput(m_sound.clone()));
                                                }
                                            }
                                            continue;
                                        }
                                        let sound_opt = if code < 65536 { cache[code].clone() } else { None };

                                        let sound = sound_opt.or_else(|| {
                                            if !defaults.is_empty() {
                                                let mut rng = rand::thread_rng();
                                                defaults.choose(&mut rng).cloned()
                                            } else {
                                                None
                                            }
                                        });

                                        if let Some(s) = sound {
                                            let _ = audio_tx.send(AudioCmd::PlayInput(s));
                                        }
                                    }
                                }
                            }
                            println!("\x1b[1;33m[-]\x1b[0m Disconnected: {}", path_str);
                            let _ = tx.send(path_str);
                        });
                    }
                }
            }
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
