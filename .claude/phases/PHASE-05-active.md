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
- [ ] Developer ID signing + notarization before giving the .dmg to friends
- [ ] First Windows build (Vulkan) and SignPath application

## Acceptance Criteria
- `npm run tauri build` produces a working Scribello.app on Apple Silicon.

## Decisions Made This Phase
- Ad-hoc signing for local testing only; friends need a notarized build.
