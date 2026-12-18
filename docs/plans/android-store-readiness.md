---
slug: android-store-readiness
worktree:
branch:
phase: planned
strands: a,b
merge_order: a,b
codex_session:
created: 2026-12-06
---
# Android store readiness

## Goal

Make the Android app listable on IzzyOnDroid now and on Google Play once an account exists,
without changing app behaviour. Official F-Droid (build from source) is a later, separate plan.

Decided before this plan:

- IzzyOnDroid first. It takes the signed APK from the GitHub release, so the release signature,
  the bundled API keys and the existing `release.yml` APK job stay as they are.
- Google Play is prepared, not submitted. There is no Play Console account yet; the user creates
  it, runs the closed test and fills in the console forms.
- The Android version is NOT derived from the workspace version. It is independent on purpose and
  `scripts/bump-version.sh` already raises `versionName`/`versionCode` monotonically. No change.

## Out of scope

- Submitting anything anywhere (IzzyOnDroid request, Play upload). Outward-facing, done by hand
  after landing.
- Official F-Droid: removing `gradle-wrapper.jar`, the API-key question, reproducible builds,
  `fdroiddata` metadata.
- Whether the Android `.so` should carry the Last.fm/AcoustID/Ticketmaster keys (the `apk` job
  does not set them today). Decided in the grill: unchanged; backlog, not touched. The privacy
  page and store text therefore describe the Android app as built today, without those keys.
- Store text in languages other than en-US (decided in the grill; `de-DE` can follow later).
- Per-version fastlane changelogs. IzzyOnDroid falls back to the GitHub release notes.

## Tasks

### 1. Fastlane metadata (strand A)

Create `fastlane/metadata/android/en-US/` at the repo root (where IzzyOnDroid and F-Droid look):

- `title.txt` — `Reprise` (max 50 chars).
- `short_description.txt` — one line, max 80 chars, plain, no marketing superlatives. Derive from
  the AppStream `<summary>` in `data/*.metainfo.xml*` and the README so the stores say the same
  thing the desktop listing says.
- `full_description.txt` — max 4000 chars, a few short paragraphs plus a plain feature list of
  what the **Android** app actually does (read `android/app/src/main/java/**` screens and the
  showroom Android copy, do not list desktop-only features). State that the app has no ads, no
  tracking, no account, and is GPL-3.0-or-later. A sentence naming the optional online sources
  (see task 4 for the list) so the NonFreeNet anti-feature is not a surprise.
- `images/icon.png` — 512×512 PNG rendered from the app's launcher icon source (find it under
  `android/app/src/main/res/` or the brand SVG; use `rsvg-convert` or the existing render tooling).
- `images/phoneScreenshots/1.png` … `5.png` — phone captures (Pixel 10 Pro XL, 2026-12-07) of the
  fictional demo library, taken with the reshoot kit in a separate `.reshoot` package and cropped
  from 1080x2404 to 1080x2160 (status and gesture bars removed). Order: titles, cover, visualizer,
  artists, queue.
- `images/featureGraphic.png` — 1024×500, optional for Izzy, required for Play. Compose it from
  the brand mark on the brand ground colour (`showroom/DESIGN.md` tokens). If that cannot be made
  to look intentional with available tooling, skip it and say so in the summary (decided in the
  grill: compose it, skip only if it does not look intentional).

Verification: a small `scripts/check-fastlane-metadata.sh` that checks presence and the length
limits (title ≤ 50, short ≤ 80, full ≤ 4000 chars), PNG dimensions of icon (512×512) and that
screenshots exist. Run it. Wire it into nothing else in this plan.

### 2. Pin the NDK (strand A)

The release `apk` job uses whatever `ANDROID_NDK_LATEST_HOME` the runner carries; a different
NDK means a different `.so` and no reproducible build later.

- Pin NDK **r30, `30.0.16248370`** — the version installed locally at `/opt/android-ndk`, so
  local and CI builds match.
- `release.yml` `apk` job (and any other workflow that builds the Android `.so`, check `ci.yml`
  and `cross-target.yml`): install `ndk;30.0.16248370` via `sdkmanager` (no-op when present) and
  set `ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"` instead of `ANDROID_NDK_LATEST_HOME`.
- `scripts/android-build.sh`: read `Pkg.Revision` from `$ANDROID_NDK_HOME/source.properties`
  and fail with a clear message when it differs from the pinned value. Put the pinned value in
  one place the workflows can read too (e.g. `android/ndk-version.txt`), not three literals.
- `android/app/build.gradle.kts`: set `ndkVersion` to the same value read from that file, so
  F-Droid's tooling later sees it.

### 3. Signed AAB in the release (strand A)

Play takes only AABs. In the `apk` job of `.github/workflows/release.yml`, after the APK build:

- Run `:app:bundleRelease` with the same signing env (the upload key). Same Gradle invocation
  style as `assembleRelease`, with `REPRISE_REQUIRE_RELEASE_SIGNING=1` semantics preserved.
- Verify the AAB's signing certificate against `android/signing/upload-key-sha256.txt` the same
  way the APK is verified (`jarsigner -verify -verbose -certs` or `keytool -printcert -jarfile`;
  compare SHA-256). Fail on mismatch.
- Name it `Reprise-Android-<versionName>.aab`, write `.aab.sha256`, upload it with the APK
  artifact, attach both to the draft release in `publish`, and add both names to the
  "Verify every draft asset is present and non-empty" loop.
- On pull requests the job may build the AAB too (it already builds the APK there); keep
  whatever signing fallback the APK uses on PRs.

Verification: `actionlint` on the changed workflows if available; locally
`android/gradlew -p android :app:bundleRelease` with the debug fallback produces an `.aab`
(needs the `.so` built by `scripts/android-build.sh` first — if the toolchain is not available
in the sandbox, record that and do not fake it).

### 4. Privacy policy page (strand B)

Play requires a public privacy policy URL. Serve it from the showroom (GitHub Pages) at
`<pages base>/privacy/`.

- Simplest form that matches the showroom design: a static page `showroom/public/privacy/index.html`
  using the brand fonts under `public/brand/fonts/` and the colour/type tokens from
  `showroom/DESIGN.md`, readable without JavaScript. No new React route unless the static file
  cannot meet the design. Link it from `SiteFooter.tsx` ("Privacy").
- Content, derived from code, not assumed — read `crates/reprise-core` network modules and what
  `crates/reprise-android-ffi` exposes, plus the Android manifest and backup rules:
  - No account, no analytics, no ads, no crash reporting; the library, ratings, play counts and
    settings stay on the device.
  - Which third-party services the app contacts, only when the user uses the feature that needs
    them (e.g. MusicBrainz, Wikimedia, Deezer image CDN, podcast/radio feed hosts, YouTube,
    Last.fm, Ticketmaster — keep exactly the ones the Android app can reach) and what is sent
    (search terms / artist names / feed URLs; never the library file paths).
  - Android Auto Backup: what `backup_rules.xml`/`data_extraction_rules.xml` include, and that it
    goes to the user's own Google backup only if they enabled device backup.
  - Desktop app: one paragraph, same principles.
  - Contact: the GitHub issue tracker. No e-mail address.
- Check `showroom/tests/permalinks-resolve.test.mjs` and the pages build so `/privacy/` resolves;
  add the path there if the test enumerates paths.

Verification: `npm run lint`, `npm run typecheck`, `npm test` in `showroom/`.

## Parallelität

The work cuts cleanly into two strands with disjoint files.

**Strand A — android-store** (`android-store-readiness-a`)
- Owns: `fastlane/**`, `scripts/check-fastlane-metadata.sh`, `scripts/android-build.sh`,
  `android/ndk-version.txt`, `android/app/build.gradle.kts` (only the `ndkVersion` line),
  `.github/workflows/{release,ci,cross-target}.yml` (only Android NDK/AAB steps).
- Tasks 1, 2, 3. Reads `showroom/public/media/**` and `showroom/DESIGN.md` read-only.

**Strand B — privacy page** (`android-store-readiness-b`)
- Owns: `showroom/public/privacy/**`, `showroom/src/components/chapters/SiteFooter.{tsx,css}`,
  `showroom/tests/**`.
- Task 4.

Merge order: independent; land A then B (either works).

Each strand's branch also carries this mother plan unchanged plus its own strand file; both
branches add the mother identically, so the add/add merges cleanly.

Post-merge cross-checks:
- The online services named in `full_description.txt` (A) and on the privacy page (B) are the
  same set.
- After Pages deploys, `<pages base>/privacy/` returns 200; note the final URL for the Play
  Console listing.
