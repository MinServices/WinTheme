<div align="center">

# WinTheme

</div>

<p align="center">
  <a href="https://github.com/MinServices/WinTheme/releases/latest"><img src="https://img.shields.io/github/v/release/MinServices/WinTheme?logo=github" alt="Version"></a>
  <a href="https://github.com/MinServices/WinTheme/releases/latest"><img src="https://img.shields.io/github/downloads/MinServices/WinTheme/total?color=blue&logo=github" alt="Downloads"></a>
  <a href="https://github.com/MinServices/WinTheme/issues"><img src="https://img.shields.io/github/issues/MinServices/WinTheme?logo=github" alt="Issues"></a>
  <a href="./LICENSE.txt"><img src="https://img.shields.io/badge/License-Open%20Source%20Non--Commercial-orange" alt="License"></a>
</p>

<p align="center">
  <i>Open-source Windows theme manager & automatic Light/Dark scheduler built with Tauri v2, Rust, and Next.js.</i>
</p>

## Features

- Manage built-in and installed Windows `.theme` packs
- Create custom Day/Night themes (accent colors, transparency, fit styles, wallpapers, animated media, and video)
- Export and import `.theme` packages
- Automatic Light/Dark switching based on Sunrise/Sunset (NOAA solar calculation) or custom schedule
- Smart context guards (pause during fullscreen/games, optional dark mode on battery)
- Instant appearance backup & restore snapshots
- System Tray control, Start with Windows (`--minimized`), and multi-language UI (English & Tiếng Việt)
- Built-in updater connected to [MinServices/WinTheme Releases](https://github.com/MinServices/WinTheme/releases) (supports `.msi` and `.exe` installers)

## Installation

1. Download the latest installer (`.msi` or `.exe`) from [Releases](https://github.com/MinServices/WinTheme/releases/latest).
2. Run `WinThemeSetup.msi` or `WinThemeSetup.exe`.

## Building from Source

```powershell
cd WinTheme
npm install
pwsh -NoProfile -File .\build.ps1
```

Generated installers are placed in `Installer\bin\WinThemeSetup.msi` and `Installer\bin\WinThemeSetup.exe`.

## Contributing

Issues and pull requests are welcome at [MinServices/WinTheme](https://github.com/MinServices/WinTheme).

## License

**WinTheme Non-Commercial Open Source License** — Open-source and free for personal, educational, and non-commercial use. **Commercial use, resale, or paid distribution is prohibited without prior written permission.** See [LICENSE.txt](./LICENSE.txt) for full terms.
