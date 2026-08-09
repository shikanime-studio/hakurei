{
  inputs = {
    devenv = {
      url = "github:cachix/devenv";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    devlib = {
      url = "github:shikanime-studio/devlib";
      inputs = {
        devenv.follows = "devenv";
        flake-parts.follows = "flake-parts";
        git-hooks.follows = "git-hooks";
        nixpkgs.follows = "nixpkgs";
        treefmt-nix.follows = "treefmt-nix";
      };
    };

    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };

    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nixpkgs.url = "github:nixos/nixpkgs/nixpkgs-unstable";

    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  nixConfig = {
    extra-substituters = [
      "https://cachix.cachix.org"
      "https://devenv.cachix.org"
      "https://shikanime.cachix.org"
      "https://shikanime-studio.cachix.org"
    ];
    extra-trusted-public-keys = [
      "cachix.cachix.org-1:eWNHQldwUO7G2VkjpnjDbWwy4KQ/HNxht7H4SSoMckM="
      "devenv.cachix.org-1:w1cLUi8dv3hnoSPGAuibQv+f9TZLr6cv/Hm9XgU50cw="
      "shikanime.cachix.org-1:OrpjVTH6RzYf2R97IqcTWdLRejF6+XbpFNNZJxKG8Ts="
      "shikanime-studio.cachix.org-1:KxV6aDFU81wzoR9u6pF1uq0dQbUuKbodOSP8/EJHXO0="
    ];
  };

  outputs =
    inputs@{
      devenv,
      devlib,
      flake-parts,
      git-hooks,
      treefmt-nix,
      ...
    }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      imports = [
        devenv.flakeModule
        devlib.flakeModule
        git-hooks.flakeModule
        treefmt-nix.flakeModule
      ];
      perSystem =
        { lib, pkgs, ... }:
        let
          # Libraries wgpu/winit dlopen at runtime — needed both on PATH and in
          # LD_LIBRARY_PATH, so bind once.
          graphicsLibs = with pkgs; [
            libx11
            libxcursor
            libxi
            libxkbcommon
            libxrandr
            vulkan-loader
            wayland
          ];
        in
        {
          devenv.shells.default = {
            imports = [
              devlib.devenvModules.git
              devlib.devenvModules.nix
              devlib.devenvModules.rust
              devlib.devenvModules.shell
              devlib.devenvModules.shikanime-studio
              # devlib's ghstack task installs a pre-commit hook into a hardcoded
              # `.git/hooks` path. Inside a git worktree `.git` is a *file*, so
              # that aborts `nix develop` before the toolchain is available.
              # Resolve the worktree-aware hooks dir instead (points at the
              # shared repo hooks).
              ({ config, lib, ... }: {
                tasks."devlib:ghstack:hooks:install".exec = lib.mkForce ''
                  hooksDir=$(git rev-parse --git-path hooks)
                  mkdir -p "$hooksDir"
                  printf '#!/bin/sh\n%s run --from-ref "$1" --to-ref "$2"\n' ${lib.getExe config.git-hooks.package} > "$hooksDir/pre-ghstack"
                  chmod +x "$hooksDir/pre-ghstack"
                '';
              })
              # clippy needs crates.io in the `nix flake check` sandbox and git-hooks'
              # `cargoDeps` can't vendor virtual-workspace member deps, so drop
              # clippy from the CI check only. Local clippy still runs via the
              # devShell `git-hooks` hook on every `git commit`/check-in.
              ({ lib, ... }: {
                git-hooks.hooks.clippy.enable = lib.mkForce false;
              })
            ];
            # protoc on PATH so tonic-build (hakurei-server build.rs) works
            # without a machine-local PROTOC env var.
            #
            # The Linux-only entries satisfy `-sys` crates that shell out to
            # pkg-config from their build.rs:
            #   alsa-lib -> alsa-sys    <- cpal <- rodio <- bevy_audio
            #   udev     -> libudev-sys <- gilrs-core    <- bevy_gilrs
            packages = [
              pkgs.protobuf
            ]
            ++ lib.optionals pkgs.stdenv.hostPlatform.isLinux (
              [
                pkgs.alsa-lib
                pkgs.udev
              ]
              ++ graphicsLibs
            );

            # pkg-config covers build time; these are dlopen'd at run time, so
            # without this the client compiles and then dies on libvulkan.so.1.
            # Defined on every platform (empty on Darwin) — modules access the
            # option unconditionally, and mkIf false would leave it undefined.
            env.LD_LIBRARY_PATH = lib.optionalString pkgs.stdenv.hostPlatform.isLinux (
              lib.makeLibraryPath graphicsLibs
            );
          };
        };
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
    };
}
