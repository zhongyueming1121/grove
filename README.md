<p align="center"><img src="assets/grove.png" alt="Grove" width="80" height="80"></p>

# Grove

*All your worktrees, in one place.*

English · [简体中文](README.zh-CN.md) · [Worktree labels](docs/labels.md) · [Development](CONTRIBUTING.md)

Grove is a native desktop app for people who switch between Git worktrees. Start with a task, see which repositories changed, and reopen the right checkout in its editor. Grove is built with Rust, GPUI, GPUI Kit and SQLite. The interface supports English and Simplified Chinese. To switch from the default Chinese interface, open the gear icon, choose **通用 (General) → 界面语言 / Language → English**, then click **Save**. Cancel restores the previous language.

## Download

[Download Grove](https://github.com/zhongyueming1121/grove/releases/latest) · Choose **macOS arm64** for Apple silicon, **macOS x64** for an Intel Mac, or **Windows x64** for a 64-bit Intel or AMD PC.

## A task across three repositories

Suppose an order export needs a Java API, a web client and a Go worker. Give the three worktrees the same `taskId` and distinct names. One task now shows all three checkouts. Expand it to see which ones changed, open the API in IntelliJ IDEA, or jump to the worker in GoLand. A multi-module Maven project opens at its root.

- **Find the right checkout.** Search by task, branch, iteration or module. Switch between tasks and worktrees, group results and filter by recent commit or folder creation time.
- **Resume work.** Favorite a task, reopen its project or link a local AI session. Review an automatic match and correct it manually when needed.
- **Review changes.** Inspect uncommitted changes and local commits separately. Run a Git delivery check before deciding which worktrees to remove.
- **Make it yours.** Set an editor by language or project, enable or disable shortcuts, and install a [custom theme](themes).

## Build and run

Use a current stable Rust toolchain and Git. The first build downloads the dependencies pinned in `Cargo.lock`.

| Target | Additional tools |
| --- | --- |
| macOS on Apple silicon or Intel | Xcode Command Line Tools, Python 3 |
| Windows x64 | Rust MSVC x64, Visual Studio 2022 C++ Build Tools, Windows SDK with `rc.exe` and `fxc.exe`, CMake, PowerShell 7 |

```sh
git clone https://github.com/zhongyueming1121/grove.git
cd grove
cargo run --locked
```

1. Open **设置** (Settings) and add a workspace containing your repositories.
2. Review the scan scope. Smart scanning can follow worktrees registered with Git outside the selected directory. For an independent clone elsewhere, add an extra scan directory.
3. Open **我的任务** (My Tasks). Double-click a task to expand it, select a worktree and press Enter to open its project. For repositories without labels, start in **工作树** (Worktrees).
4. Optionally add [local labels](docs/labels.md) to group branches across repositories. No hosted service is required for grouping.

## Data and safety

Grove keeps its index and preferences on your computer. The first view can use cached results while the scanner refreshes them. Session discovery uses local tool data. Check the enabled sources in Settings. Opening another app or requesting a remote Git check may contact services you have configured.

Removing a scan directory leaves its files on disk. Worktree cleanup is a separate operation that can remove files. Review the selected paths and Git status before confirming. See [Security](SECURITY.md) for reporting guidance.

## Development

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --features driver -- -D warnings
cargo test --locked --features driver
```

See [Contributing](CONTRIBUTING.md) for isolated fixtures, native packaging and test prerequisites. Read the [changelog](CHANGELOG.md) for the current scope.

## License

Grove’s source code is publicly visible. All rights reserved. This repository grants no open-source or commercial license. See [LICENSE](LICENSE).
