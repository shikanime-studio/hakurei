{
  inputs = {
    devenv = {
      url = "github:cachix/devenv";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    devlib = {
      url = "github:shikanime-labs/devlib";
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

    wharf = {
      url = "github:shikanime-labs/wharf";
      inputs = {
        devenv.follows = "devenv";
        devlib.follows = "devlib";
        flake-parts.follows = "flake-parts";
        git-hooks.follows = "git-hooks";
        nixpkgs.follows = "nixpkgs";
        treefmt-nix.follows = "treefmt-nix";
      };
    };
  };

  nixConfig = {
    extra-substituters = [
      "https://cachix.cachix.org"
      "https://devenv.cachix.org"
      "https://shikanime-studio.cachix.org"
      "https://shikanime-labs.cachix.org"
      "https://nix-community.cachix.org"
    ];
    extra-trusted-public-keys = [
      "cachix.cachix.org-1:eWNHQldwUO7G2VkjpnjDbWwy4KQ/HNxht7H4SSoMckM="
      "devenv.cachix.org-1:w1cLUi8dv3hnoSPGAuibQv+f9TZLr6cv/Hm9XgU50cw="
      "shikanime-studio.cachix.org-1:KxV6aDFU81wzoR9u6pF1uq0dQbUuKbodOSP8/EJHXO0="
      "shikanime-labs.cachix.org-1:ZaVsINKHNJYGzOvNLqwQn3siqkGiFmHyZB5ywqUqpcU="
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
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
        {
          lib,
          pkgs,
          system,
          ...
        }:
        let
          # Libraries wgpu/winit dlopen at runtime — needed both on PATH and in
          # LD_LIBRARY_PATH, so bind once.
          graphicsLibs = with pkgs; [
            fontconfig
            freetype
            libx11
            libxcb
            libxcursor
            libxi
            libxkbcommon
            libxrandr
            vulkan-loader
            wayland
          ];

          # nixpkgs classifies BSL-1.1 as unfree; the workspace's own member
          # builds evaluate under a predicate scoped to those names so
          # the strict unfree refusal keeps covering everything else (#396).
          workspaceMembers = [
            "hakurei-agent"
            "hakurei-app"
            "hakurei-downloads"
            "hakurei-gameserver-operator"
            "hakurei-server"
          ];
          workspacePkgs = import pkgs.path {
            inherit system;
            config.allowUnfreePredicate = pkg: builtins.elem (lib.getName pkg) workspaceMembers;
          };

          # Shared arguments for workspace-member builds. protoc feeds
          # tonic-build's codegen (same reason it sits on the devenv PATH);
          # the lockfile pins every workspace member to identical dep
          # versions, so building one member still resolves through the
          # shared closure. Tests are skipped here because several of them
          # bind loopback sockets (gRPC harnesses), which the build sandbox
          # denies; the CI Checks pipeline remains the test authority.
          commonRustArgs = {
            src = lib.cleanSource ./.;
            cargoLock.lockFile = ./Cargo.lock;
            nativeBuildInputs = [ workspacePkgs.protobuf ];
            env.PROTOC = "${workspacePkgs.protobuf}/bin/protoc";
            doCheck = false;
          };

          hakurei-server = workspacePkgs.rustPlatform.buildRustPackage (
            commonRustArgs
            // {
              pname = "hakurei-server";
              version = "0.1.0";
              buildAndTestSubdir = "hakurei-server";
              meta = {
                description = "Hakurei world-sim gRPC server (BattleService wire)";
                license = lib.licenses.bsl11;
                mainProgram = "hakurei-server";
              };
            }
          );

          hakurei-agent = workspacePkgs.rustPlatform.buildRustPackage (
            commonRustArgs
            // {
              pname = "hakurei-agent";
              version = "0.1.0";
              buildAndTestSubdir = "hakurei-agent";
              meta = {
                description = "Pluggable-brain battle agent runner for hakurei";
                license = lib.licenses.bsl11;
                mainProgram = "hakurei-agent";
              };
            }
          );

          hakurei-downloads = workspacePkgs.rustPlatform.buildRustPackage (
            commonRustArgs
            // {
              pname = "hakurei-downloads";
              version = "0.1.0";
              buildAndTestSubdir = "hakurei-downloads";
              # nixpkgs links zstd-sys to its own zstd.
              nativeBuildInputs = commonRustArgs.nativeBuildInputs ++ [ workspacePkgs.pkg-config ];
              buildInputs = [ workspacePkgs.zstd ];
              meta = {
                description = "Download server for the Hakurei launcher and game";
                license = lib.licenses.bsl11;
                mainProgram = "hakurei-downloads";
              };
            }
          );

          hakurei-gameserver-operator = workspacePkgs.rustPlatform.buildRustPackage (
            commonRustArgs
            // {
              pname = "hakurei-gameserver-operator";
              version = "0.1.0";
              buildAndTestSubdir = "hakurei-gameserver-operator";
              meta = {
                description = "Kubernetes operator for clusters of game servers";
                license = lib.licenses.bsl11;
                mainProgram = "hakurei-gameserver-operator";
              };
            }
          );

          # #209/#207: the Bevy client as a package + installable desktop
          # artifact. wgpu/winit dlopen graphics libs at runtime, so the bin
          # is wrapped with an LD_LIBRARY_PATH pointing at the same closure
          # the devenv shell uses (see graphicsLibs above).
          hakurei-app = workspacePkgs.rustPlatform.buildRustPackage (
            commonRustArgs
            // {
              pname = "hakurei-app";
              version = "0.1.0";
              buildAndTestSubdir = "hakurei-app";
              doCheck = false;
              # alsa-sys (cpal <- bevy_audio) and libudev-sys (bevy_gilrs)
              # shell out to pkg-config from build.rs; the devenv shell has
              # them on PATH but a package build needs them declared.
              nativeBuildInputs = commonRustArgs.nativeBuildInputs ++ [ workspacePkgs.pkg-config ];
              buildInputs = lib.optionals workspacePkgs.stdenv.hostPlatform.isLinux (
                [
                  workspacePkgs.alsa-lib
                  workspacePkgs.udev
                ]
                ++ graphicsLibs
              );
            }
          );

          hakurei-app-wrapped = pkgs.writeShellScriptBin "hakurei-app" ''
            export LD_LIBRARY_PATH="${
              pkgs.lib.makeLibraryPath (
                with pkgs;
                [
                  libx11
                  libxcursor
                  libxi
                  libxkbcommon
                  libxrandr
                  vulkan-loader
                  wayland
                ]
              )
            }:''${LD_LIBRARY_PATH:-}"
            export HAKUREI_CONTENT="${./hakurei-app/assets/content}"
            export HAKUREI_PACKS="${./packs}"
            exec ${hakurei-app}/bin/hakurei-app "$@"
          '';

          # What the server needs of the content packs: all but the pictures.
          packs = lib.fileset.toSource {
            root = ./packs;
            fileset = lib.fileset.fileFilter (file: !file.hasExt "png") ./packs;
          };

          # Distroless-style OCI image derived from the server's Nix
          # closure: no Dockerfile, no dependency redeclaration. Runs
          # in-memory (no DATABASE_URL); persistence stays an env concern.
          # cacert covers OIDC discovery over TLS when SSO_* env is set.
          # Evaluated on every system (the derivation evals fine on darwin;
          # only its build needs Linux). Machines convention: wharf builds
          # and pushes `<name>-oci-image` to ghcr on every main push.
          hakurei-server-oci-image = pkgs.dockerTools.buildImage {
            name = "hakurei-server";
            copyToRoot = pkgs.buildEnv {
              name = "hakurei-server-image-root";
              paths = [
                hakurei-server
                pkgs.cacert
              ];
              pathsToLink = [
                "/bin"
                "/etc"
              ];
            };
            config = {
              Cmd = [
                "/bin/hakurei-server"
                "--addr"
                "0.0.0.0:50051"
              ];
              Env = [
                "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
                "HAKUREI_PACKS=${packs}"
              ];
              ExposedPorts = {
                "50051/tcp" = { };
              };
            };
          };

          # The download server without a release. The release workflow puts the
          # client's builds on top, as Nix can't build them for Windows and
          # macOS (ADR-0018).
          hakurei-downloads-oci-image = pkgs.dockerTools.buildImage {
            name = "hakurei-downloads-server";
            copyToRoot = pkgs.buildEnv {
              name = "hakurei-downloads-image-root";
              paths = [
                hakurei-downloads
                pkgs.cacert
              ];
              pathsToLink = [
                "/bin"
                "/etc"
              ];
            };
            config = {
              Cmd = [
                "/bin/hakurei-downloads"
                "--addr"
                "0.0.0.0:8080"
              ];
              Env = [
                "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
                "HAKUREI_RELEASE=/release"
              ];
              ExposedPorts = {
                "8080/tcp" = { };
              };
              User = "65532:65532";
            };
          };

          # cacert covers an OTLP endpoint over TLS.
          hakurei-gameserver-operator-oci-image = pkgs.dockerTools.buildImage {
            name = "hakurei-gameserver-operator";
            copyToRoot = pkgs.buildEnv {
              name = "hakurei-gameserver-operator-image-root";
              paths = [
                hakurei-gameserver-operator
                pkgs.cacert
              ];
              pathsToLink = [
                "/bin"
                "/etc"
              ];
            };
            config = {
              Entrypoint = [ "/bin/hakurei-gameserver-operator" ];
              Env = [ "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt" ];
            };
          };
        in
        {
          packages = {
            inherit
              hakurei-server
              hakurei-agent
              hakurei-app
              hakurei-app-wrapped
              hakurei-downloads
              hakurei-downloads-oci-image
              hakurei-gameserver-operator
              hakurei-gameserver-operator-oci-image
              hakurei-server-oci-image
              ;
          };

          devenv.shells.default = {
            # devenv defaults its root to builtins.getEnv "PWD" (flake-compat
            # module) — empty under the pure eval `nix flake show` uses, which
            # trips the shell's root assertion (#414). Keep PWD when the
            # consumer provides one (--no-pure-eval devshells), fall back to
            # the flake source path for pure evaluation.
            devenv.root =
              let
                pwd = builtins.getEnv "PWD";
              in
              if pwd != "" then pwd else builtins.toString ./.;
            imports = [
              devlib.devenvModules.git
              devlib.devenvModules.nix
              devlib.devenvModules.rust
              devlib.devenvModules.skaffold
              devlib.devenvModules.shell
              # clippy needs crates.io in the `nix flake check` sandbox and git-hooks'
              # `cargoDeps` can't vendor virtual-workspace member deps, so drop
              # clippy from the CI check only. Local clippy still runs via the
              # devShell `git-hooks` hook on every `git commit`/check-in.
              ({ lib, ... }: { git-hooks.hooks.clippy.enable = lib.mkForce false; })
              # Audit the workflows, minus the rules the org-wide copies break.
              (
                { lib, pkgs, ... }:
                let
                  zizmorConfig = (pkgs.formats.yaml { }).generate "zizmor.yml" {
                    rules = {
                      artipacked.disable = true;
                      secrets-outside-env.disable = true;
                      unpinned-uses.disable = true;
                    };
                  };
                in
                {
                  treefmt.config.programs.zizmor = {
                    enable = true;
                    includes = [
                      ".github/workflows/*.yml"
                      ".github/workflows/*.yaml"
                      ".github/actions/**/*.yml"
                      ".github/actions/**/*.yaml"
                      "**/action.yml"
                      "**/action.yaml"
                    ];
                  };
                  treefmt.config.settings.formatter.zizmor.options = lib.mkForce [
                    "--config"
                    "${zizmorConfig}"
                    "--offline"
                  ];
                }
              )
              # The nixpkgs bump adds treefmt-nix's dyff formatter for YAML:
              # `--restructure` re-sorts mapping keys and drops comments
              # (skaffold.yaml loses the nix-attr resolution note). Comments
              # are load-bearing here, so drop dyff; oxfmt still normalizes
              # YAML style.
              (
                _:
                let
                  dyffExcludes = [
                    "*.yaml"
                    "*.yml"
                  ];
                in
                {
                  treefmt.config.settings.formatter.dyff-json.excludes = dyffExcludes;
                  treefmt.config.settings.formatter.dyff-yaml.excludes = dyffExcludes;
                }
              )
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
              inputs.wharf.packages.${pkgs.system}.default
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
