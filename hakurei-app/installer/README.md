# hakurei-app Windows installer (#207 box 2)

Per-user NSIS installer: no elevation, installs to
`%LOCALAPPDATA%\Programs\hakurei`, creates a Start-menu entry under the
current user's Start Menu, and registers an uninstaller with per-user
Add/Remove Programs entries.

The installer ships only `hakurei-app.exe` — sprites are embedded in the
binary (#207 box 4), the server address persists to the OS app-data config
(#207 box 5), and the shortcut icon comes from the exe's embedded resource
(#207 box 3).

## Build

Requires: a `x86_64-pc-windows-gnu` toolchain with `windres` on PATH (the
build script embeds icon/version metadata) and [NSIS](https://nsis.sourceforge.io)
(`makensis`) 3.x.

```sh
cargo build --release -p hakurei-app --target x86_64-pc-windows-gnu
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/hakurei-app.exe" hakurei-app/installer/
cd hakurei-app/installer && makensis hakurei-app.nsi
```

Output: `hakurei-app/installer/hakurei-app-setup.exe`.

Silent install / uninstall (used for verification):

```sh
./hakurei-app-setup.exe /S
"$LOCALAPPDATA/Programs/hakurei/hakurei-uninstall.exe" /S
```

## CI

Producing the installer on CI requires a `windows-*` runner, tracked in

## 209. The script is pure NSIS with no local tool assumptions, so the CI

step is the same `makensis hakurei-app.nsi` invocation after the release
build. Until the runner exists, this build path is local-only — the #207
box 2 checkbox stays unchecked until a CI-produced artifact lands.
