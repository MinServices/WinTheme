## Type

- [ ] Bug fix
- [ ] Feature / enhancement
- [ ] Documentation / build / CI

## Linked issue

Closes #

## What and why

<!-- Briefly describe the problem, root cause, and how this change addresses it. -->

## Verification (Windows / Frontend)

- **Environment** (e.g., Windows 11 24H2, multi-monitor / single-monitor):
- **Checks run**:
  - [ ] `npm run lint` (`tsc --noEmit`)
  - [ ] `cargo check` / `cargo test` in `src-tauri/`
  - [ ] Manual test on Windows app (describe steps and actual result):

## Screenshots / video

<!-- Required if UI behavior changed; otherwise write "No UI impact". -->

## Checklist

- [ ] No `unwrap()` / `expect()` added in production Rust code.
- [ ] No secrets, personal paths, or generated installer binaries staged.
- [ ] Diff is minimal and focused on the requested change.
