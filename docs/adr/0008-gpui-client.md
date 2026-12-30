# ADR-0008: gpui as the hakurei-app UI framework

Status: Accepted

Date: 2026-11-30

Supersedes: ADR-0005 (Bevy for the app crate)

## Context

ADR-0005 chose Bevy for `hakurei-app` by explicit request to exercise the sim
seam. The client is now a real thin client: auth, character select, deck,
HUD, and a real-time battle view. An evaluation of what Bevy actually buys
today (gpui migration epic #424):

- Battle view (`grid.rs`, `camera.rs`, `battle_fx.rs`): `bevy_sprite` /
  `bevy_render` sprite batching, particles, isometric camera on wgpu.
- Windowing and input: `bevy_winit`, mouse/touch.
- Menus and HUD: `bevy_ui`; accessibility via `accesskit_winit`.

The menu/HUD/auth surface is conventional retained-mode UI, where gpui
(Zed's GPU-accelerated retained-mode framework) is stronger: layout, text,
styling, input, and its own accesskit integration. The battle renderer is a
bounded job for a tactical grid (sprites + particles + camera — a few
hundred lines of wgpu), not a reason to keep a full engine. Keeping Bevy
*and* gpui would mean two window/event-loop stacks fighting over one
window, which is the worst of both worlds.

## Decision

`hakurei-app` migrates to gpui:

- All UI chrome (auth, character select, deck, HUD) is native gpui views.
- The real-time battle view renders through a custom gpui element backed by
  a shared wgpu device; grid, camera, and particles are hand-rolled (#432).
- Bevy, winit, and the naga_oil ponytail leave `hakurei-app` (#435). The
  server (Tokio + Tonic) and `hakurei-client` are unchanged.

Platform matrix: Windows (windows-gnu cross target in CI), macOS (Metal),
Linux (Vulkan; X11/Wayland system deps land in the nix shell, #434). The
build spike (#426) must prove a gpui window compiles and runs on all three
targets before the shell port (#428) commits. Fallback if the spike fails on
a target: gpui UI plus a raw wgpu battle-canvas module — still no Bevy.
Keeping Bevy only for non-UI rendering is rejected (two event loops, one
window).

Sim-loop note: gpui's frame scheduling is editor-style, not a fixed-timestep
game loop; the sim tick is driven from the gpui window's frame callback,
decoupled from the render rate (#428).

## Consequences

- One framework, one event loop, one input stack in `hakurei-app`; UI dev
  speed comes from gpui's retained model.
- The battle renderer is hand-rolled on wgpu inside a gpui element (#432).
- The naga_oil ponytail comment in `hakurei-app/Cargo.toml` goes away with
  Bevy (#435).
- CI cross-builds gpui for windows-gnu and the nix dev shell gains gpui's
  Linux system deps (#434).
- Since ADR-0018, the client for Windows and macOS is built on those systems, as
  gpui compiles its shaders with their tools.
- ADR-0005 is superseded; the transport crates (Tonic server,
  `hakurei-client`) are unaffected.
