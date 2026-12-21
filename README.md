# OpenKP Launcher

Cross-platform Rust (`eframe`/`egui`) launcher and auto-updater for [OpenKP](https://github.com/OpenKingpin/openkp).

## Features

- **Auto-Updater:** Checks `version.json` on GitHub Releases (`nightly` and `latest` channels), verifies SHA-256 checksums, and atomically swaps binaries before launch.
- **Renderer Selection:** Toggle between Vulkan (`+set r_backend vulkan`) and OpenGL (`+set r_backend gl`).
- **Game Data Detection:** Auto-detects Steam/GOG *Kingpin: Life of Crime* installs or lets you pick your `main/` folder (`+set sys_basedir <path>`).

## Building

```bash
cargo build --release
```

On Linux, `rfd` and `eframe` require GTK3/XKB/Wayland dev headers (`libgtk-3-dev libxkbcommon-dev libwayland-dev pkg-config` on Debian/Ubuntu).
