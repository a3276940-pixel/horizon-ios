# HANDOFF.md

## Current state
- Branch: `port/1.21.5-merged`; starting commit `6fee8f0ac`.
- Latest local commit: `8e9a19750 Server: advertise Minecraft 1.21.5 and find its resources`.
- Working tree contains only this handoff/report (untracked at time of writing); no push made.
- Rust toolchain: cargo 1.99.1, rustc 1.99.1.
- Correct telemetry package name is `horizon-telemetry`.

## Baseline and verification
- `cargo check -p horizon-server -p horizon-server-files -p horizon-server-mods -p horizon-telemetry -j 4`: PASS.
- Baseline tests: supervisor 137 pass / 6 fail / 1 ignored; server-mods 37 pass; server-files 16 pass; telemetry 45 pass / 1 ignored; telemetry-server integration 7 pass.
- Commit 8e9a19750 fixes stale game version and resource paths. Focused tests: query 13/13, management status 1/1, resource lookup 2/2; server clippy passes.
- Remaining supervisor failures are config defaults: tests expect chat filter and anticheat enabled, and whitelist true. Confirm vanilla 1.21.5 source/defaults before changing.

## Issue backlog
1. Resolve the 3 config-default failures against the pinned 1.21.5 server code and the intended server policy.
2. Audit server-facing `26.3`/protocol 777 references in docs/comments and code; distinguish stale claims from historical compatibility notes.
3. Re-run the full four-crate test suite and clippy after fixes.

## Do not
- Never push.
- Never touch `C:\Users\ASUS\Desktop\server`.
- Scope stays in the server crates and server docs; do not edit `crates/horizon-client/src/mobs/goals.rs`; no raids.
