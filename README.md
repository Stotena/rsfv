# RSFV

[![CI](https://github.com/stotena/rsfv/actions/workflows/ci.yml/badge.svg)](https://github.com/stotena/rsfv/actions/workflows/ci.yml)

![RSFV dark interface](assets/screenshot.png)

A fast, minimal, native checksum verifier for Windows. RSFV is a small
QuickSFV-style replacement: open a checksum list, verify the files, and read
the result.

## Features

- Verifies `.sfv` and `.crc` (CRC32) and `.md5` (MD5) files.
- Starts verifying immediately when a checksum file is opened.
- Reports Name, Expected, Actual, and Status for every file.
- Double-click a file row to open it in Explorer.
- Creates `.sfv` or `.md5` lists from **File > Create checksum file...**.
- Native Win32 UI with a dark theme: menu, counters, and a report list.
- No toolbars, no buttons, no installer.

## Download

Builds are produced from source. See the build steps below.

## Build

```powershell
cargo build --release
```

The stable build lands in `target\release\rsfv.exe` at roughly 297 KB.

For the smallest executable, use the nightly standard library with
immediate-abort panics:

```powershell
rustup toolchain install nightly
rustup component add rust-src --toolchain nightly
.\build-small.ps1
```

That produces `target\release\rsfv.exe` at roughly 157 KB. Both builds use
LTO, `opt-level = "z"`, abort-on-panic, stripped symbols, and a small custom
text formatter instead of Rust's formatting machinery. The hashing crates are
still compiled at `opt-level = 3`.

## Run

```powershell
.\target\release\rsfv.exe
.\target\release\rsfv.exe path\to\checksums.sfv
```

Passing a checksum file as an argument matches how QuickSFV is launched from
the included batch files found in many releases.

## CLI

`rsfv-cli.exe` is a small benchmark and creation tool:

```powershell
.\target\release\rsfv-cli.exe --bench path\to\checksums.sfv
.\target\release\rsfv-cli.exe --create out.sfv file1.bin file2.bin
.\target\release\rsfv-cli.exe --create out.md5 file1.bin file2.bin
```

## Performance

Verification is parallel across available cores. In local cold-cache testing,
ten 100 MB files verified in about 0.7 seconds with RSFV versus about 4.6
seconds with QuickSFV. CRC32 and MD5 use the `crc32fast` and `md5` crates.

## Project layout

- `src/main.rs` - GUI entry point.
- `src/ui.rs` - native Win32 window, menu, list, and dialogs.
- `src/theme.rs` - dark palette.
- `src/checksum.rs` - CRC32 and MD5 file hashing.
- `src/sfv.rs` - checksum parsing and creation.
- `src/verify.rs` - parallel verification engine.
- `src/bin/rsfv-cli.rs` - command-line helper.
- `assets/` - application icon and screenshot.
- `build-small.ps1` - nightly size build.

## License

MIT. See [LICENSE](LICENSE).

Source and issues: <https://github.com/stotena/rsfv>
