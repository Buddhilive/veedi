# veedi

Lightweight Windows desktop file explorer built with Rust and [CPUI](https://cpui.io/guides/guide/) (CPU-rendered immediate-mode UI).

## Prerequisites

- **OS**: Windows 10 or Windows 11 (x64 or ARM64)
- **Rust**: `1.89+` (edition 2024, verified on `1.97.1`)
- **MSVC Linker & Windows SDK**: Visual Studio 2022 (or Build Tools) with the **Desktop development with C++** workload

## Local Setup

1. Clone the repository and fetch crate dependencies:

```powershell
cargo fetch
```

2. Open a **Developer PowerShell for VS 2022** (or **x64 Native Tools Command Prompt**), or load `vcvars64.bat` in your shell so `link.exe` and Windows SDK libraries are on `PATH`.

## Build & Run

```powershell
# Debug build
cargo build

# Run the desktop application
cargo run

# Release build
cargo build --release
```

## Test, Lint, and Format

```powershell
# Run unit and integration tests
cargo test

# Run Clippy with warnings treated as errors
cargo clippy --all-targets -- -D warnings

# Verify formatting
cargo fmt --check
```

## Architecture & Docs

- `src/state/`: Pure `AppState`, `Action` reducer, and Windows filename/path validation.
- `src/fs/` & `src/ops/`: Off-thread directory enumeration, cancellable recursive search, and async file operations.
- `src/shell/`: `ShellPort` trait boundary and Windows-native implementation (`ShellExecuteW`, Recycle Bin, drives, known folders).
- `src/ui/`: CPUI layout, theme tokens, sidebar tree, virtualized table, tabs, toolbar, and modals.
- `src/prefs/`: Local TOML preferences in `%APPDATA%\veedi\preferences.toml`.
- Project standards: [DESIGN.md](DESIGN.md), [A11Y-DECISIONS.md](A11Y-DECISIONS.md), [REPORT.md](REPORT.md), and [AGENTS.md](AGENTS.md).

## Distribution (Winget)

Release builds are automated by [.github/workflows/release.yml](.github/workflows/release.yml) when a `v*` tag is pushed on the `main` branch.

### One-Time Setup

1. Create a GitHub Personal Access Token with `public_repo` scope and add it as the repository secret `WINGET_GITHUB_TOKEN`.
2. For the first release, submit the initial manifests in [packaging/winget/](packaging/winget/) to `microsoft/winget-pkgs` (using `wingetcreate submit` or a manual PR after replacing `InstallerSha256` from `SHA256SUMS.txt`).

### Cutting a Release

```powershell
git checkout main
git pull origin main
git tag v0.1.0
git push origin v0.1.0
```

The workflow verifies the tag is on `main`, runs `cargo fmt --check`, `cargo clippy`, and `cargo test`, packages `veedi-v<version>-x86_64-pc-windows-msvc.zip` with `SHA256SUMS.txt`, creates the GitHub Release, and opens a `winget-pkgs` PR when `WINGET_GITHUB_TOKEN` is configured.

### Installing via Winget

Once published in `microsoft/winget-pkgs`:

```powershell
winget install Buddhilive.veedi
```

## License

Licensed under the [MIT License](LICENSE) — Copyright (c) 2026 Buddhi Kavindra Ranasinghe.
