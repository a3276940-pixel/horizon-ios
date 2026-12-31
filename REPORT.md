# Server audit report

## Run summary
- Branch `port/1.21.5-merged`; starting commit `6fee8f0ac`; verified local commit `8e9a19750`.
- No push was made.
- `cargo check -p horizon-server -p horizon-server-files -p horizon-server-mods -p horizon-telemetry -j 4`: passed.
- Baseline tests before edits: `horizon-server` 137 passed, 6 failed, 1 ignored; `horizon-server-mods` 37 passed; `horizon-server-files` 16 passed; `horizon-telemetry` 45 passed, 1 ignored; telemetry-server integration 7 passed.

## Fixed
1. Server advertised stale game version `26.3` although this port is Minecraft 1.21.5/protocol 770. Commit `8e9a19750` uses the shared version for the UDP query, management status, help/MCP descriptions, and uses the shared version for prepared resource directories and tests.
   - Tests: query 13/13, management status 1/1, resource lookup 2/2.
   - `cargo clippy -p horizon-server --bin horizon-server -j 4`: passed.

## Remaining baseline issues
- Supervisor config tests disagree with runtime defaults: chat filter and anticheat tests expect enabled, but both defaults are disabled; the vanilla defaults test expects whitelist=true while runtime returns false. Resolve against 1.21.5's `DedicatedServerProperties` and project policy before changing code or tests.
- Broader server documentation and comments still contain 26.3 references. Audit which are actual user-facing stale text versus historical notes; the server release target needs to be explicit.
- Full supervisor test suite was 137/143 passing before the version fix; three resource/status failures were fixed by `8e9a19750`; the three config failures remain. Re-run the full suite to confirm.
- No TODO/FIXME/unimplemented markers found in the four requested server crates. Panic results found in this scan were test assertions or explicit startup fatal errors.

## Next
- Verify 1.21.5 server.properties defaults using the pinned vanilla jar/reference harness; resolve the three config test failures.
- Search remaining server crates/docs for stale 26.3/protocol values and update only those that refer to this port's actual game version.
- Re-run all four crate test suites and clippy after fixes; finish with a clean `git diff --check`.
