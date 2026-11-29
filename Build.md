# Build WinTheme Installers (`.msi` & `.exe`)

## Prerequisites
1. **Node.js 20+** (`npm install` inside `WinTheme/`)
2. **Rust Toolchain** & MSVC build tools
3. **WiX Toolset v3.14** & **NSIS** (auto-used by Tauri bundler from `%LOCALAPPDATA%\tauri`)

## Build Command
Run from `WinTheme/`:

```powershell
pwsh -NoProfile -File .\build.ps1
```

Outputs are generated in `Installer\bin\`:
- `Installer\bin\WinThemeSetup.msi` (and versioned `WinTheme_<version>_x64_en-US.msi`)
- `Installer\bin\WinThemeSetup.exe` (and versioned `WinTheme_<version>_x64-setup.exe`)

Upload the built `.msi` and `.exe` installers to [MinServices/WinTheme Releases](https://github.com/MinServices/WinTheme/releases) for automatic in-app updates.
