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
          # builds evaluate under a predicate scoped to those three names so
          # the strict unfree refusal keeps covering everything else (#396).
          workspaceMembers = [
            "hakurei-agent"
            "hakurei-app"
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
            exec ${hakurei-app}/bin/hakurei-app "$@"
          '';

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
              Env = [ "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt" ];
              ExposedPorts = {
                "50051/tcp" = { };
              };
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
              # #258: devlib-generated CI — skaffold profile enables
              # github.workflows.skaffold (container build/push) and puts
              # skaffold on PATH; all workflow YAML becomes generated
              # (devlib:github:workflows:install) instead of hand-maintained
              # copies pinned to stale revs.
              devlib.devenvModules.skaffold
              devlib.devenvModules.shell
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
              ({ lib, ... }: { git-hooks.hooks.clippy.enable = lib.mkForce false; })
              # zizmor's self-repository audit suggests GitHub's `$/` uses:
              # syntax, but actionlint (running in the same treefmt gate) does
              # not parse it yet (rhysd/actionlint#711), so adopting it trades
              # one finding for another. Regenerate devlib's zizmor config
              # plus the rule disable and override the formatter options.
              (
                { lib, pkgs, ... }:
                let
                  zizmorConfig = (pkgs.formats.yaml { }).generate "zizmor.yml" {
                    rules = {
                      artipacked.disable = true;
                      secrets-outside-env.disable = true;
                      unpinned-uses.disable = true;
                      self-repository.disable = true;
                    };
                  };
                in
                {
                  # The dropped shikanime-studio import activated devlib's
                  # github integration, which enabled the treefmt zizmor
                  # program and its workflow includes; restore it here.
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
            # Container build/push pipeline (machines convention): wharf
            # builds `<name>-oci-image` from the flake and pushes to ghcr.
            # The generated Release workflow gains a skaffold job (needs
            # nix) so images publish on every main push — tag-gating only
            # the GitHub Release job. Referencing an absent
            # CACHIX_AUTH_TOKEN secret renders empty: the required-secret
            # check passes and nix/setup skips the cachix login.
            github.settings.workflows = {
              integration.jobs.skaffold = {
                needs = [ "nix" ];
                secrets = {
                  CACHIX_AUTH_TOKEN = "\${{ secrets.CACHIX_AUTH_TOKEN }}";
                  OPERATOR_PRIVATE_KEY = "\${{ secrets.OPERATOR_PRIVATE_KEY }}";
                };
              };
              release.jobs.skaffold = {
                needs = [ "nix" ];
                secrets = {
                  CACHIX_AUTH_TOKEN = "\${{ secrets.CACHIX_AUTH_TOKEN }}";
                  OPERATOR_PRIVATE_KEY = "\${{ secrets.OPERATOR_PRIVATE_KEY }}";
                };
              };
              # devlib's generator emits `with.otel-endpoint: ${{ inputs.otel-endpoint }}`
              # unconditionally but never declares the workflow_call input —
              # GitHub startup_failures on it (upstream devlib bug). Declare
              # the input here; the empty default keeps OTLP off.
              skaffold.on.workflow_call = {
                inputs.otel-endpoint = {
                  description = "OTLP collector endpoint for tracing";
                  required = false;
                  type = "string";
                  default = "";
                };
                secrets.CACHIX_AUTH_TOKEN.required = true;
              };
            };
            github.workflows.skaffold.settings.setup-nix = {
              extra-platforms = "arm64";
              cachix-auth-token = "\${{ secrets.CACHIX_AUTH_TOKEN }}";
            };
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
