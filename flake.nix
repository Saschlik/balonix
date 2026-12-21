{
  description = "BalonixOS – a deterministic, NixOS-based Linux distribution";

  nixConfig = {
    extra-substituters = [
      "https://niri.cachix.org"
      "https://cache.forall.systems"
    ];
    extra-trusted-public-keys = [
      "niri.cachix.org-1:Wv0OmO7PsuocRKzfDoJ3mulSl7Z6oezYhGhR+3W2964="
      "cache.forall.systems:5PmD7QO4MSF8YgyRZtkSGXRDo96H3bybIf2SsQh8ScI="
    ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    niri = {
      url = "github:sodiboo/niri-flake";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # ── AGS / Astal (Level 3 Desktop Shell) ─────────────────────────────
    # nixpkgs no longer packages the AGS/Astal ecosystem, so we consume the
    # upstream flakes directly. `ags` follows our `astal` input to guarantee
    # that the CLI and the Astal libraries are built from the same revision.
    ags = {
      url = "github:Aylur/ags";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.astal.follows = "astal";
    };
    # Gepinnt auf den letzten Stand mit `/lang/gjs`, bis `configs/astal/` von
    # Legacy-Astal-GJS-Bindings auf AGS v3 (`ags/gtk4` / gnim) migriert wird.
    astal = {
      url = "github:Aylur/astal/cbcd9f49dd6b9638dc5623b56cc6e1e0a60b593e";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # ── agenix: Secret-Management (Level 0) ─────────────────────────────
    # Encrypted secrets at rest, decrypted to /run/agenix at boot.
    # Docs: https://github.com/ryantm/agenix
    agenix = {
      url = "github:ryantm/agenix";
      inputs.nixpkgs.follows = "nixpkgs";
      # home-manager input is optional — we use NixOS module only
    };

    # ── Lanzaboote: Secure Boot & Measured UKI (Level 1) ─────────────────
    # Signiert Unified Kernel Images (UKI) und verwaltet systemd-pcrlock Policies.
    lanzaboote = {
      url = "github:nix-community/lanzaboote/v1.2.0";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # ── Niri Canvas: Visual Multi-Monitor Layout Manager (Level 3) ──────
    # Standalone MPL-2.0 GTK4/Libadwaita display manager for Niri.
    niri-canvas = {
      url = "github:Saschlik/niri-canvas";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # ── Nix Shelf: App-Store-Inspired Package Storefront (Level 3) ──────
    # Standalone MPL-2.0 GTK4/Libadwaita package store for NixOS.
    nix-shelf = {
      url = "github:Saschlik/nix-shelf";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, ... } @ inputs: {
    # ── Reusable BalonixOS System Builder ────────────────────────────────
    lib = {
      mkBalonixSystem = { host ? ./hosts/example, system ? "x86_64-linux", extraModules ? [ ], extraInputs ? { } }:
        nixpkgs.lib.nixosSystem {
          inherit system;
          specialArgs = { inputs = inputs // extraInputs; };
          modules = [
            inputs.home-manager.nixosModules.home-manager
            inputs.agenix.nixosModules.default
            inputs.lanzaboote.nixosModules.lanzaboote
            ./platform/boot/secure-boot.nix
            ./platform/storage/hibernation.nix
            host
          ] ++ extraModules;
        };
    };

    # ── Generic example / local ISO-installed host configuration ───────
    nixosConfigurations.desktop = self.lib.mkBalonixSystem {
      host =
        if builtins.pathExists ./hosts/desktop/default.nix
        then ./hosts/desktop
        else ./hosts/example;
    };

    nixosConfigurations.example = self.lib.mkBalonixSystem {
      host = ./hosts/example;
    };

    # ── Installer ISO (build with: nix build .#iso) ────────────────────
    nixosConfigurations.iso = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      specialArgs = { inherit inputs; };
      modules = [
        ./platform/installer/iso.nix
      ];
    };

    # ── Distribution modules (BalonixOS as a reusable OS layer) ────────
    # Private host repos (like balonix-personal) consume BalonixOS cleanly via:
    #   inputs.balonix.url = "git+file:///home/<user>/balonixOS?ref=alpha";
    nixosModules = {
      default      = ./profiles/base.nix;
      balonix      = ./profiles/base.nix;
      base         = ./profiles/base.nix;
      desktop      = ./profiles/desktop.nix;
      creator      = ./profiles/creator.nix;
      developer    = ./profiles/developer.nix;
      gaming       = ./profiles/gaming.nix;
      systemdBoot  = ./platform/boot/systemd-boot.nix;
      luksTpm2     = ./platform/storage/luks-tpm2.nix;
      kernelStable = ./platform/kernel/stable.nix;
      contracts    = ./platform/contracts/pre-approved-scripts.nix;
      secureBoot   = ./platform/boot/secure-boot.nix;
      hibernation  = ./platform/storage/hibernation.nix;
      vpn          = ./system/network/vpn.nix;
      droidcam     = ./system/services/droidcam.nix;
      nvidia       = ./system/nvidia/default.nix;
      llmAgent     = ./system/llm-agent/runtime.nix;
    };

    # ── Packages (x86_64-linux & aarch64-linux) ─────────────────────────
    packages = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (system:
      nixpkgs.lib.optionalAttrs (system == "x86_64-linux") {
        iso = self.nixosConfigurations.iso.config.system.build.isoImage;
      }
    );

    # ── DevShell: tools for working with BalonixOS itself (x86_64 & ARM64) ──
    # Complete development toolchain for Rust orchestrator, Nix modules,
    # Python services, and UI prototyping. Loaded via `nix develop`.
    devShells = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
      in
      {
        default = pkgs.mkShell {
          packages = with pkgs; [
            # Version Control & Cryptography
            git
            age
            ssh-to-age
            rage

            # Rust Systems Toolchain (Orchestrator, Crates, Daemons)
            rustc
            cargo
            rust-analyzer
            clippy
            rustfmt
            stdenv.cc

            # Nix Language Tooling
            nixd
            statix
            deadnix
            nixpkgs-fmt

            # Python & Scripting Tooling
            python3
            ruff
            shellcheck
            inotify-tools
          ];

          shellHook = ''
            echo "🌌 ══════════════════════════════════════════════════════════"
            echo "   Willkommen in der BalonixOS Entwickler-Umgebung (DevShell)"
            echo "══════════════════════════════════════════════════════════════"
            echo "  🦀 Rust:       $(rustc --version 2>/dev/null || echo 'bereit') | cargo $(cargo --version 2>/dev/null | cut -d' ' -f2 || echo 'bereit')"
            echo "  ❄️  Nix Linter: statix $(statix --version 2>/dev/null || echo 'bereit') | nixd LSP"
            echo "  🐍 Python:     $(python3 --version 2>/dev/null || echo 'bereit') | ruff $(ruff --version 2>/dev/null || echo 'bereit')"
            echo "  🔐 Secrets:    age & rage Verschlüsselung geladen"
            echo "──────────────────────────────────────────────────────────────"
            echo "  Befehle:"
            echo "    • balonix dev check      → Schneller Pre-Flight-Test (<3s)"
            echo "    • balonix dev watch      → Live-UI Watcher (AGS/Astal/Niri)"
            echo "    • cargo test (in system/llm-agent/orchestrator)"
            echo "══════════════════════════════════════════════════════════════"

            # Git Hooks automatisch einrichten, falls noch nicht aktiv
            if [ -d .git ] && [ -x scripts/install-git-hooks.sh ]; then
              bash scripts/install-git-hooks.sh >/dev/null 2>&1 || true
            fi
          '';
        };
      }
    );
  };
}
