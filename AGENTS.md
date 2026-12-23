# WinTheme — Agent & Contributor Guidelines

## Project Layout

- `src/`: Next.js 15 + React 19 + TypeScript + Tailwind CSS v4 frontend (`@min98/ui`, Zustand, React Hook Form + Zod).
- `src-tauri/`: Tauri v2 Rust backend and Windows native workspace crates (`wintheme-ipc`, `wintheme-shell`, `wintheme-hook-payload`, `wintheme-hook-host32`).
- `Installer/`: Windows installer packaging scripts.

## Rust Rules (`src-tauri/`)

- Do not introduce `unwrap()` or `expect()` in production code (tests and poisoned lock handling are the only exceptions).
- Validate Win32 handles, registry operations, pointer/buffer bounds, and COM/DWM return codes cleanly.
- Preserve multi-monitor taskbar behavior, Acrylic/Mica sync, and startup/tray resilience.

## Frontend Rules (`src/`)

- Keep static export compatibility (`next build` outputs static assets for Tauri).
- Maintain strict TypeScript (`tsc --noEmit` must pass with 0 errors).
- Keep user-facing strings consistent across English and Vietnamese translations.

## Verification

- TypeScript check: `npm run lint` (`tsc --noEmit`)
- Rust check (on Windows): `cargo check --workspace` inside `src-tauri/`
- Keep diffs minimal and never commit personal paths, secrets, or build artifacts (`Installer/bin/`, `out/`, `.next/`, `target/`).
