# ── BalonixOS — Local Agent (Level 2) ───────────────────────────────────
#
# The LLM agent runtime: orchestrator binary + skill registry.
# On-Demand llama-server (gemma-4-e2b + embeddinggemma-2) is configured below.
#
# Frontend: AGS/Astal (Level 3 shell)

{ config, pkgs, lib, ... }:

let
  # Single source of truth: the orchestrator is ALWAYS the declarative Nix build.
  # Never fall back to a mutable `target/release` artifact from the repo — a stale
  # dev binary silently shadowing the Nix package breaks reproducibility and can
  # run outdated security/routing logic.
  balonixOrchestrator = pkgs.rustPlatform.buildRustPackage rec {
    pname = "balonixos-orchestrator";
    version = "0.2.0";
    # Include configs/balo alongside the crate because compile-time include_str!
    # embeds stage0-cues, app-verbs, appearance-intent, and i18n catalogs.
    src = lib.fileset.toSource {
      root = ../..;
      fileset = lib.fileset.unions [
        ../../system/llm-agent/orchestrator
        ../../configs/balo
      ];
    };
    sourceRoot = "source/system/llm-agent/orchestrator";
    cargoLock.lockFile = ../../system/llm-agent/orchestrator/Cargo.lock;
    doCheck = false;
    meta = {
      description = "BalonixOS Agent Orchestrator — validates Intent DSL from LLM";
      license = lib.licenses.mit;
    };
  };

  # Deklarative Generierung des Aktions-Katalogs (rein deterministisch, ohne LLM/Netzwerk):
  # Garantiert jedem BalonixOS-Nutzer ab Boot 1 eine aktuelle `/etc/balonixos/catalog.json`.
  balonixCatalogJson = pkgs.runCommand "balonix-catalog.json" {
    nativeBuildInputs = [ pkgs.python3 ];
  } ''
    python3 ${../../experience/settings}/catalog.py --out "$out"
  '';

  # Deklarativ gepacktes llama-server-Steuerungsskript im /nix/store:
  # unabhängig von /etc/balonix oder ~/balonixOS/scripts/ai und kompatibel mit TemporaryFileSystem=/home.
  balonixLlamaServer = pkgs.writeShellScriptBin "balonix-llama-server" (
    builtins.readFile ../../scripts/ai/balonix-llama-server.sh
  );

  hasDistroIntentIndex =
    builtins.pathExists ./data/intent-index.json
    && builtins.pathExists ./data/intent-index.f32;
in
{
  imports = [
    ./installed-packages.nix
    ./managed-network.nix
    ./recipes
    ./voice.nix
  ];

  options.balonix.agent.protectedApps = lib.mkOption {
    type = lib.types.listOf lib.types.str;
    default = [
      "systemd"
      "niri"
      "dbus-daemon"
      "dbus-broker"
      "pipewire"
      "pipewire-pulse"
      "wireplumber"
      "xwayland-satellite"
      "xwayland"
      "balonixos-orche"
      "balo-immune"
      "login"
      "agetty"
      "sshd"
      "balo"
      "herdr"
      "ghostty"
      "agy"
      "hermes"
      "wlsunset"
    ];
    description = "Geschützte System-, Desktop- und Agenten-Anwendungen (app_id / comm), die der Agent niemals beenden darf (ADR-0014).";
  };

  options.balonix.agent.rerankStages = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "BalonixOS Stage-2 Cross-Encoder Reranker (CPU-only, Port 8091, ~270 MB PSS, startet nur wenn GGUF vorhanden ist).";
    };
    port = lib.mkOption {
      type = lib.types.port;
      default = 8091;
      description = "Localhost-Port für den optionalen Rerank-Server.";
    };
    modelPath = lib.mkOption {
      type = lib.types.str;
      default = "%h/.local/share/balonix/models/mmarco-v2-Q8_0.gguf";
      description = "Pfad zum lokalen Cross-Encoder-GGUF-Modell.";
    };
  };

  config = {
    # ── Orchestrator binary ───────────────────────────────────────────────
    # Build the Rust orchestrator and put it in PATH.
    # This is the security layer: validates Intent DSL before Nix changes.
    environment.systemPackages = [
      balonixOrchestrator
      balonixLlamaServer
      (pkgs.writeShellScriptBin "balonixos-agent" (builtins.readFile ./scripts/balonixos-agent))
      (pkgs.writeShellScriptBin "balo-engine" (builtins.readFile ./scripts/balo-engine))
      (pkgs.writeShellScriptBin "balo-harness" ''
        exec balonixos-orchestrator harness "$@"
      '')
      (pkgs.writeShellScriptBin "balo" ''
        exec balo-engine "$@"
      '')
      (pkgs.writeShellScriptBin "balo-plumber" ''
        exec balonixos-orchestrator plumber "$@"
      '')
      (pkgs.writeShellScriptBin "balo-factotum" ''
        exec balonixos-orchestrator factotum "$@"
      '')
      (pkgs.writeShellScriptBin "balo-venti" ''
        exec balonixos-orchestrator venti "$@"
      '')
    ];

    # ── Protected Apps Policy (ADR-0014) ──────────────────────────────────
    environment.etc."balonixos/protected-apps.json".text = builtins.toJSON {
      version = 1;
      protectedApps = config.balonix.agent.protectedApps;
    };

    # ── Declarative Action Catalog & Prebuilt OS Intent Vector Index ──────
    # `/etc/balonixos/catalog.json` wird bei jedem NixOS-Build deterministisch erzeugt.
    # Der zugehörige Vektor-Index (SHA-256-geprüft) liefert neuen Nutzern sofortigen
    # Stage-1-Betrieb ab Boot 1; bei lokalem Drift baut Balo ihn automatisch nach.
    environment.etc."balonixos/catalog.json".source = balonixCatalogJson;
    environment.etc."balonixos/intent-index.json" = lib.mkIf hasDistroIntentIndex {
      source = ./data/intent-index.json;
    };
    environment.etc."balonixos/intent-index.f32" = lib.mkIf hasDistroIntentIndex {
      source = ./data/intent-index.f32;
    };

  # ── Skill Registry ────────────────────────────────────────────────────
  # Write the skill registry as a JSON file the orchestrator can read.
  environment.etc."balonixos/skills.json".text = builtins.toJSON {
    version = "1";
    skills = {
      InstallApplications = {
        description = "Install NixOS packages by name";
        params = {
          apps = { type = "array"; required = true; };
          scope = { type = "string"; default = "system"; enum = ["user" "system"]; };
        };
      };
      UninstallApplications = {
        description = "Uninstall NixOS packages by name";
        params = {
          apps = { type = "array"; required = true; };
          scope = { type = "string"; default = "system"; enum = ["user" "system"]; };
        };
      };
      InstallCapability = {
        description = "Install a high-level system capability stack (e.g. streaming-obs, video-editing, audio-studio)";
        params = {
          capability = { type = "string"; required = true; enum = ["streaming-obs" "video-editing" "audio-studio" "gaming-stack"]; };
          encoder = { type = "string"; default = "nvenc"; enum = ["nvenc" "vaapi" "software"]; };
        };
      };
      ConfigureNiriKdl = {
        description = "Modify Niri KDL window manager settings (keybindings, input, window rules)";
        params = {
          target = { type = "string"; required = true; enum = ["keybinds" "input" "window-rules" "layout" "outputs"]; };
          action = { type = "string"; required = true; enum = ["add" "remove" "set"]; };
          kdl_snippet = { type = "string"; required = true; };
        };
      };
      ConfigureAudio = {
        description = "Switch audio profile (music, call, recording, gaming)";
        params = {
          profile = { type = "string"; required = true; enum = ["music" "call" "recording" "gaming"]; };
          device = { type = "string"; default = "auto"; };
        };
      };
      SetupStreamingWorkstation = {
        description = "Install streaming setup (OBS, codecs, etc.)";
        params = {
          platforms = { type = "array"; default = ["twitch" "youtube"]; };
          encoder = { type = "string"; required = true; enum = ["nvenc" "vaapi" "software"]; };
          codecs = { type = "array"; default = ["h264" "hevc" "aac"]; };
        };
      };
      SwitchProfile = {
        description = "Switch system profile (security, gaming, creator, etc.)";
        params = {
          profile = { type = "string"; required = true; enum = ["creator-secure" "office" "gaming" "minimal"]; };
        };
      };
      ExplainSystem = {
        description = "Get information about a system component (read-only, no changes)";
        params = {
          topic = { type = "string"; required = true; };
          detail = { type = "string"; default = "status"; };
        };
      };
      ConfigureNetworkPort = {
        description = "Open or close firewall network ports (TCP/UDP) with security disclaimer";
        params = {
          port = { type = "integer"; required = true; };
          protocol = { type = "string"; default = "tcp"; enum = ["tcp" "udp"]; };
          action = { type = "string"; default = "open"; enum = ["open" "close"]; };
          comment = { type = "string"; default = ""; };
        };
      };
      RunScript = {
        description = "Run a pre-approved script by name";
        params = {
          name = { type = "string"; required = true; };
          args = { type = "array"; default = []; };
        };
      };
    };
  };

  # ── Balonix Hybrid Harness Socket Daemon (Level 2 System Service) ─────
  # Provides the real-time Unix domain socket (/run/user/$UID/balonix-harness.sock)
  # and POSIX shared memory ring buffer (/dev/shm/balonix_shm_$UID, 16 MiB)
  # for AGS/Astal Omni-Bar, pop-launcher, and desktop tools.
  systemd.user.services.balonix-harness = {
    description = "BalonixOS Native 8-Layer Hybrid Agent Harness Socket Daemon";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    partOf = [ "graphical-session.target" ];
    environment = lib.mkIf config.balonix.agent.rerankStages.enable {
      BALONIX_RERANK = "on";
      BALONIX_RERANK_PORT = toString config.balonix.agent.rerankStages.port;
    };
    path = with pkgs; [
      bash
      coreutils
      python3
      curl
      procps
      systemd
      piper-tts
      pipewire
      wireplumber
      espeak-ng
      wl-clipboard
      playerctl
      hyprpicker
      config.programs.niri.package
    ];
    serviceConfig = {
      ExecStart = "${pkgs.writeShellScript "start-balonix-harness" ''
        exec ${balonixOrchestrator}/bin/balonixos-orchestrator harness socket-daemon
      ''}";
      Restart = "on-failure";
      RestartSec = "1s";
      Slice = "app-graphical.slice";

      # ── Cgroups v2 Resource-Limits ──
      # 16 MiB POSIX SHM + Tokio async channels + vector cache headroom
      MemoryMax = "512M";
      MemoryHigh = "384M";
      MemorySwapMax = "0";
      CPUWeight = 100;
      IOWeight = 80;
      OOMScoreAdjust = (-100);

      # ── POSIX SHM & UDS Isolation (Default-Deny ProtectHome = "tmpfs") ──
      UMask = "0077";
      ProtectSystem = "strict";
      # Kein ProtectHome="tmpfs": das mountet auch /run/user leer, damit ist
      # %t (/run/user/$UID) im Namespace nicht mehr vorhanden -> systemd bricht
      # mit 226/NAMESPACE ab und der Harness-Socket wäre ohnehin unerreichbar.
      # TemporaryFileSystem=/home leert nur /home; die BindPaths-Allowlist holt
      # die freigegebenen Pfade gezielt zurück (Default-Deny bleibt erhalten).
      TemporaryFileSystem = [ "/home" ];
      ReadWritePaths = [
        "%t"
        "/dev/shm"
      ];
      BindPaths = [
        "-%h/.config/balonix"
        "-%h/.config/pipewire"
        "-%h/Notizen"
        "-%h/.local/share/balonix"
        "-%h/.local/state/balonix"
        "-%h/.cache/balonix"
        "-%h/balonixOS/state"
        "-%h/balonix-personal/settings"
        "-%h/balonixOS/configs"
      ];
      BindReadOnlyPaths = [
        "-%h/balonixOS/settings"
        "-%h/balonixOS/flake.nix"
        "-%h/balonixOS/flake.lock"
        "-%h/balonixOS/experience"
        "-%h/balonixOS/scripts"
        "-%h/balonixOS/system"
        "-%h/balonixOS/profiles"
        "-%h/balonixOS/talents.d"
        "-%h/balonixOS/hosts"
        "-%h/balonixOS/docs"
        "-%h/balonixOS/pkgs"
        "-%h/balonix-personal/flake.nix"
        "-%h/balonix-personal/flake.lock"
        "-%h/.config/matugen"
        "-%h/.local/share/applications"
        "-%h/.local/share/recently-used.xbel"
        "-%h/.nix-profile"
        "-%h/models"
        "-%h/Projects"
        "-%h/Documents"
        "-%h/Pictures"
        "-%h/Downloads"
      ];
      InaccessiblePaths = [
        "-/etc/ssh/agenix_ed25519"
        "-/run/agenix"
        "-/etc/balonix/level0-secrets"
        "-/etc/balonix/platform"
        "-/etc/balonix-personal/level0-secrets"
      ];
      PrivateTmp = true;
      ProtectKernelTunables = true;
      ProtectControlGroups = true;
      RestrictRealtime = true;
      LockPersonality = true;

      # ── Namespaces & Network Jail ──
      NoNewPrivileges = true;
      CapabilityBoundingSet = "";
      AmbientCapabilities = "";
      RestrictNamespaces = [ "cgroup" "ipc" "net" "uts" ];
      RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      IPAddressDeny = "any";
      IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
    };
  };

  # ── Local AI Engine Service (Strictly On-Demand / 100% Standby Axiom) ──
  # Never autostarted in the background. Started on-demand by Layer 2 of
  # balonixos-orchestrator and returned to standby when inference finishes.
  systemd.user.services.balonix-llama-server = {
    description = "BalonixOS Local AI Engine (On-Demand llama-server with Gemma 4 E2B)";
    after = [ "graphical-session.target" ];
    path = with pkgs; [
      bash
      coreutils
      curl
      procps
      gnugrep
      gnused
      findutils
      llama-cpp
    ];
    serviceConfig = {
      Type = "forking";
      ExecStart = "${balonixLlamaServer}/bin/balonix-llama-server start";
      ExecStop = "${balonixLlamaServer}/bin/balonix-llama-server stop";
      Restart = "no";
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      # siehe balonix-harness: ProtectHome="tmpfs" leert /run/user → %t unschreibbar
      TemporaryFileSystem = [ "/home" ];
      ProtectKernelTunables = true;
      RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      IPAddressDeny = "any";
      IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
      MemoryMax = "8G";
      Slice = "app-graphical.slice";
      ReadWritePaths = [ "%t" "/tmp" ];
      BindReadOnlyPaths = [
        "-%h/balonixOS/scripts/ai"
        "-%h/.local/share/balonix/models"
        "-%h/models"
      ];
      BindPaths = [
        "-%h/.cache"
        "-%h/.local/state/balonix"
      ];
      InaccessiblePaths = [
        "-/etc/ssh/agenix_ed25519"
        "-/run/agenix"
      ];
    };
  };

  # ── Embedding Engine (Stufe 1: Vektor-Routing, CPU-only, 0 MiB VRAM) ──
  # Läuft mit `--device none --n-gpu-layers 0` rein auf der CPU (0 MiB VRAM,
  # kein dGPU-Wakeup; frisch geladen ~506 MiB RSS / ~140 MiB privat, zzgl.
  # ~16 MiB RAM für die 4 Rust-Daemons), damit Vektorbefehle ohne Gemma 4 laufen.
  systemd.user.services.balonix-embed-server = {
    description = "BalonixOS Embedding Engine (embeddinggemma-2, semantic routing)";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    partOf = [ "graphical-session.target" ];
    path = with pkgs; [
      bash
      coreutils
      curl
      procps
      gnugrep
      gnused
      findutils
      llama-cpp
    ];
    environment = {
      BALONIX_LLAMA_PORT = "8090";
      BALONIX_LLAMA_EMBEDDINGS = "1";
      BALONIX_IDLE_TIMEOUT = "0";
    };
    serviceConfig = {
      Type = "forking";
      ExecStart = "${balonixLlamaServer}/bin/balonix-llama-server start";
      ExecStop = "${balonixLlamaServer}/bin/balonix-llama-server stop";
      Restart = "on-failure";
      RestartSec = "3s";
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      # siehe balonix-harness: ProtectHome="tmpfs" leert /run/user → %t unschreibbar
      TemporaryFileSystem = [ "/home" ];
      ProtectKernelTunables = true;
      RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      IPAddressDeny = "any";
      IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
      MemoryMax = "8G";
      Slice = "app-graphical.slice";
      ReadWritePaths = [ "%t" "/tmp" ];
      BindReadOnlyPaths = [
        "-%h/balonixOS/scripts/ai"
        "-%h/.local/share/balonix/models"
        "-%h/models"
      ];
      BindPaths = [
        "-%h/.cache"
        "-%h/.local/state/balonix"
      ];
      InaccessiblePaths = [
        "-/etc/ssh/agenix_ed25519"
        "-/run/agenix"
      ];
    };
  };

  # ── Optional Stage-2 Reranker Service (CPU-only, Port 8091, Opt-in) ──────
  systemd.user.services.balonix-rerank-server = lib.mkIf config.balonix.agent.rerankStages.enable {
    description = "BalonixOS Stage-2 Cross-Encoder Reranker (CPU-only)";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    partOf = [ "graphical-session.target" ];
    unitConfig = {
      ConditionPathExists = config.balonix.agent.rerankStages.modelPath;
    };
    serviceConfig = {
      Environment = [ "VK_ICD_FILENAMES=/dev/null" ];
      ExecStart = "${pkgs.llama-cpp}/bin/llama-server -m ${config.balonix.agent.rerankStages.modelPath} --host 127.0.0.1 --port ${toString config.balonix.agent.rerankStages.port} --reranking --pooling rank --device none --n-gpu-layers 0 -t 6 -np 1 -c 256 -b 256 -ub 256 --no-webui";
      Restart = "on-failure";
      RestartSec = "3s";
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      # siehe balonix-harness: ProtectHome="tmpfs" leert /run/user → %t unschreibbar
      TemporaryFileSystem = [ "/home" ];
      ProtectKernelTunables = true;
      RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      IPAddressDeny = "any";
      IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
      MemoryMax = "384M";
      Slice = "app-graphical.slice";
      ReadWritePaths = [ "%t" "/tmp" ];
      BindReadOnlyPaths = [
        "-%h/.local/share/balonix/models"
        "-%h/models"
      ];
      BindPaths = [
        "-%h/.cache"
        "-%h/.local/state/balonix"
      ];
      InaccessiblePaths = [
        "-/etc/ssh/agenix_ed25519"
        "-/run/agenix"
      ];
    };
  };
  };
}
