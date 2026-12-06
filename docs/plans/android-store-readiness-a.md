---
slug: android-store-readiness-a
worktree: /home/marvin/Projects/reprise-android-store-readiness-a
branch: feature/android-store-readiness-a
phase: refactored
codex_session:
created: 2026-12-06
---

# Android store readiness — strand A

Implements Tasks 1, 2 and 3 (fastlane metadata, NDK pin, signed AAB) of the mother plan `docs/plans/android-store-readiness.md`. Read the mother
plan in full first; its Goal, Out of scope and task text are binding for this strand.

## File ownership

`fastlane/**`, `scripts/check-fastlane-metadata.sh`, `scripts/android-build.sh`, `android/ndk-version.txt`, `android/app/build.gradle.kts` (only the `ndkVersion` line), `.github/workflows/{release,ci,cross-target}.yml` (only Android NDK/AAB steps), and this strand file.

Everything else is read-only for this strand. The post-merge cross-checks in the mother plan are
NOT done here.
