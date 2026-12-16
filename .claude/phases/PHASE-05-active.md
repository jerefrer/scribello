# Phase 05 — macOS packaging
Status: ACTIVE

## Goal
Installable macOS app (.dmg), README for testers; CI skeleton for Windows and Linux.

## Tasks
- [x] App icon
- [x] Ad-hoc signed .app and .dmg build
- [x] README (develop, build, licences)
- [x] CI workflow skeleton for macOS / Windows / Linux (untested)
- [ ] Jérémy tests the macOS build on real recordings and reports adjustments
- [x] Developer ID signing + notarization (releases v0.2.0 to v0.2.4 are notarized)
- [ ] Call recording and live captions (branch feature/call-recording): code done; owner reviews it
- [x] Publish translation models (release tag models-translation-v1) — published as a pre-release so it never becomes Latest
- [ ] A tester runs docs/windows-call-test.md on a real Windows PC
- [ ] First Windows build (Vulkan) and SignPath application

## Acceptance Criteria
- `npm run tauri build` produces a working Scribello.app on Apple Silicon.

## Decisions Made This Phase
- Ad-hoc signing for local testing only; friends need a notarized build.
