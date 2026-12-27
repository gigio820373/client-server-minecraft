# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Cairn creates and manages Minecraft Java servers on the user's own computer. User-facing text, docs and release notes
are in Italian; code, comments and commit messages are in English. `docs/SVILUPPO.md` is the feature-by-feature
developer guide with the known limits, `docs/DESIGN.md` the reference design, and `docs/client-improvements/` (where
present) the register of known problems, tests and measures.

## Commands

The engine is a Cargo workspace; the Windows app is Tauri 2 with React in `apps/desktop`.

```sh
# The interface must be built before any cargo step that includes cairn-desktop: Tauri embeds dist/.
cd apps/desktop && npm ci && npm run build      # check-rpc.mjs + tsc + vite
npm test                                        # vitest; one file: npx vitest run test/hooks.test.tsx -t "name"
npm run tauri dev                               # needs cairnd, cairn and cairn-shim next to cairn-desktop

cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace                # required before the e2e tests: they start the real binaries
cargo test --locked --workspace
cargo test -p cairn-daemon snapshots::          # one module
cargo test -p cairn-e2e --test lifecycle daemon_crash_and_reattach
```

Add `--exclude cairn-desktop` to work on the engine without building the interface.

- **Real servers:** `CAIRN_ACCEPT_EULA=1 cargo test -p cairn-e2e --test real_servers -- --ignored --nocapture` downloads
  Minecraft and accepts its EULA. Run it only when the user has accepted the EULA.
- **Windows installer:** `crea-installer.bat`, or build the engine in release, copy `cairnd`, `cairn` and `cairn-shim`
  to `apps/desktop/src-tauri/binaries/<name>-x86_64-pc-windows-msvc.exe`, then
  `npm run tauri build -- --config src-tauri/installer.conf.json`.
- **macOS:** `bash build-mac.command` tests, builds and packages the DMG. Needs Apple Silicon, macOS 26 and Xcode 26.
- **Android** (`apps/android`): `python3 fetch-jre.py` first (packs a Java runtime into the assets), then
  `./gradlew assembleDeviceRelease` where the wrapper is present, otherwise Gradle 8.11.1. The `x64` flavor exists only
  for the emulator. `connected*` tasks install on every attached device: set `ANDROID_SERIAL`.
- **In-game plugin** (`crates/daemon/bridge`): `sh test.sh`; after changing the Java sources run `sh build.sh` and commit
  `CairnBridge.jar`, which the daemon embeds with `include_bytes!`.

`CAIRN_HOME` moves the data folder (default `%LOCALAPPDATA%\Cairn`, `~/Library/Application Support/Cairn`). Always set it
to a temporary folder when running Cairn by hand, so that the user's servers are not touched.

## Architecture

```
Tauri app / SwiftUI app / CLI ── JSON-RPC over WebSocket framing ── cairnd ── SQLite, vault, java, snapshots
                                 (named pipe or Unix socket)          │ one JSON line per request
                                                                 cairn-shim, one per server ── java
```

- **The shim owns the game process**, its stdin and `console.log`. The daemon can crash, exit with `--detach` or be
  updated while servers run, and finds them again through the files in `run/`. "Is it running" is always answered by
  asking the shim, never from stored state.
- **Clients hold no logic.** Everything goes through `dispatch` in `crates/daemon/src/server.rs`; request types are in
  `crates/protocol/src/rpc.rs`. Long work is a job (`jobs.rs`) that clients poll with `job.get`.
- **`Manager`** (`instances.rs`) is split into `impl` blocks across the daemon's modules. `transition` (tokio mutex)
  serialises start, delete and refresh; `busy`, taken with `claim`, marks files being copied or replaced.
- **OS differences live behind `PlatformAdapter`** (`crates/platform`, implemented in `platform-windows` and
  `platform-macos`, chosen by `crates/host`). A new method needs both implementations.
- **Downloads go through `vault`**, which checks digests and stores by content. JARs may be hard-linked into servers, so
  vault files are read-only by contract.
- **Backups** (`snapshots.rs`) are content-addressed blobs plus a JSON index per snapshot. Changes to a server's content
  take a backup first (`back_up_before_change`).
- **Android and iOS do not use the Rust engine.** Android runs a bundled Termux OpenJDK from Kotlin (`Engine.kt`); iOS has
  its own native host. They talk to computers only through the encrypted phone link (`link.rs`, `Link.kt`,
  `LinkClient.swift`), whose three implementations must stay compatible.

### Things that must change together

- A new RPC method used by the Windows interface: `dispatch`, the `METHODS` allow list in
  `apps/desktop/src-tauri/src/main.rs` (checked by `check-rpc.mjs`), the hand-written mirror `apps/desktop/src/types.ts`,
  and `Models.swift` for the Mac.
- Database schema: append a file to `crates/store/migrations` and to `MIGRATIONS`; never edit a released one.
- Version: `Cargo.toml`, `apps/desktop/package.json` and `apps/desktop/src-tauri/tauri.conf.json`. Android has its own.

### Constraints that look like mistakes

- `instance.create` runs arbitrary programs, so it is deliberately missing from `METHODS`: only the CLI may use it.
- A server with `online-mode=false` must listen on loopback only (`guard.rs`), and opening the network, a router port or
  accepting the EULA always needs an explicit action by the user.
- Android's `targetSdk` stays at 28: from 29 the system forbids running the unpacked Java.
- On Windows the installer's default folder is also the data folder: the uninstaller must never delete it recursively.
- Servers on Windows get `-Djdk.net.unixdomain.tmpdir=<missing folder>` on purpose (see `jvm_args`).

## Releases

- Pushing a `v*` tag publishes a public release, with notes from `docs/novita/<tag>.md`.
- A push to `main` that touches `apps/android/**` republishes the public `android-beta`.
- The apps are not signed with paid certificates; the macOS signature is ad hoc.
