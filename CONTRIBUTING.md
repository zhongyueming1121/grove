# Contributing to Grove

Grove’s source code is publicly visible. Please review the [license notice](LICENSE) and discuss licensing terms with the maintainer before submitting code. Please read the [code of conduct](CODE_OF_CONDUCT.md) and [security policy](SECURITY.md).

## Make a focused change

1. Reproduce the problem with a disposable repository. For a multi-repository task, give two worktrees the same [task ID](docs/labels.md).
2. Create a branch from `main`. Keep changes specific to the problem. Add a regression test that fails without the fix.
3. Run the checks below. For changes to desktop interactions, try a narrow window and a scaled display. Use only synthetic data in screenshots.
4. Describe the behavior before and after, list the platforms actually tested, and call out untested cases. Keep build output, local settings, chat history, machine paths and private remotes out of commits.

## Where to start

| Area | Files |
| --- | --- |
| Repository discovery and refresh | `src/scan.rs`, `src/scan/`, `src/discovery.rs` |
| Worktree labels, filtering and grouping | `src/model.rs`, `src/query.rs`, `src/hub.rs` |
| Desktop views and preferences | `src/ui/`, `src/config.rs`, `src/theme.rs` |
| Editor launch and session discovery | `src/launcher/`, `src/sessions/`, `src/terminal/` |
| Change detection, delivery checks and cleanup | `src/changes.rs`, `src/delivery.rs`, `src/cleanup.rs` |

## Checks

Start with the [platform prerequisites](README.md#build-and-run). Install the stable toolchain with Rustfmt and Clippy, then run the commands from the project root.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo clippy --locked --all-targets --features driver -- -D warnings
cargo test --locked --features driver
```

The `driver` feature enables UI automation for tests. Leave it off when building an app for everyday use. Some tests are ignored by default because they need an explicit fixture, a local test session or significant disk space. Run them individually with their documented prerequisites.

### Inventory test on macOS

Install Node.js and Python 3. Use a terminal with Git available. The generator prints the temporary directory on its first line and the worktree count on its last line. It creates 108 synthetic worktrees across 28 repositories. The date assertions use UTC+8.

```sh
fixture_log=$(mktemp)
python3 tests/fixtures.py > "$fixture_log"
export GROVE_FIXTURE="$(head -n 1 "$fixture_log")/workspace"
TZ=Asia/Shanghai cargo test --locked --features driver --test snapshot -- --ignored
```

Review that temporary directory before removing it. Never point cleanup tests at active checkouts.

### Desktop tests on Windows

Use a graphical x64 Windows session, PowerShell 7, Python 3, Node.js and the toolchain listed in the README. For the snapshot test, use a test environment with the UTC+8 time zone. This suite launches native windows and writes logs to the selected output directory.

```powershell
.\tests\windows_acceptance.ps1 -Output "$env:TEMP\GroveAcceptance"
```

## Check language switching

Build a debug binary with `cargo build --locked --features driver` and run `python3 tests/language.py target/debug/grove` (on Windows, use `python tests/language.py target/debug/grove.exe`). This test uses a temporary settings profile. Distribution builds must omit the driver.

## Package a local build

- **macOS** — run `bash package-mac.sh` in a graphical session to build for the host architecture. To build for Intel on Apple silicon, run `rustup target add x86_64-apple-darwin` and then `bash package-mac.sh x64`. Pass `arm64` for Apple silicon. The script creates an ad hoc signed app and a separate disk image for each architecture. These builds are not notarized.
- **Windows x64** — install WiX Toolset 3.14 and run `.\package-windows.ps1 -WixBin "$env:WIX\bin"` in PowerShell 7 to create an MSI.

Both scripts write to `dist/` by default. Inspect the accompanying SHA-256 checksum before distributing a build. Packaging does not publish a release.

The app icons are included. The optional `tools/mac-icon.swift` artwork utility requires a separately supplied 1254 × 1254 source PNG. Normal builds and packaging use the checked-in icons directly.
