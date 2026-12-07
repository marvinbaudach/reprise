# Google Play Console answers for Reprise for Android

A fill-in sheet for the Play Console forms. Package `io.github.marvinbaudach.reprise`
(`android/app/build.gradle.kts`: minSdk 26, targetSdk 37). Every answer names the file that
backs it. Where the repository cannot decide, the line says "Owner decision" and gives the
recommended answer with its reason. Console wording changes between releases, so match each
question by meaning, not by exact label.

Evidence base: `android/app/src/main/AndroidManifest.xml`, `android/app/build.gradle.kts`,
`android/app/src/main/res/xml/`, `crates/reprise-android-ffi/`, `crates/reprise-core/`,
`showroom/public/privacy/index.html`, `fastlane/metadata/android/en-US/`.

## 1. App access

- Is any part of the app restricted behind login, a paywall or a special condition? **No.**
- Evidence: the manifest has one launcher activity and no sign-in component. The privacy page
  (Services section) states "no sign-in, no scrobbling". `strings.xml` has no sign-in or
  account string. The only precondition is that the user picks a music folder with Android's
  folder picker (`LibraryScreen.kt`, `ActivityResultContracts.OpenDocumentTree`). A reviewer with
  no music on the device sees an empty library, so give the reviewer instructions: "Copy a few
  audio files to the device, open the app, choose that folder." Play lets you add these
  instructions under "All or some functionality is restricted"; the recommended answer stays
  "all functionality available without special access", with the folder note in the free text.

## 2. Ads

- Does the app contain ads? **No.**
- Evidence: no ad SDK in `android/app/build.gradle.kts` (dependencies are Compose, media3,
  Glance, navigation, lifecycle). `fastlane/.../short_description.txt` and the privacy page say
  "no ads".
- Advertising ID declaration (asked for targetSdk 33+): **the app does not use an advertising
  ID.** The manifest declares no `com.google.android.gms.permission.AD_ID` and the app has no
  Play Services dependency. Verify against the merged manifest of the uploaded bundle (see
  section 6).

## 3. Content rating (IARC questionnaire)

- Email for the certificate: the contact address on the privacy page.
- Category: **"Utility, Productivity, Communication, or Other"** (the music-player case: the
  app ships no content of its own and is not a store or a streaming service). Owner decision on
  the exact label: IARC may list "Entertainment" or a music category; pick the one the
  console offers for a media player that plays the user's own files. The answers below stay the
  same either way.
- Which content is reachable on Android? Verified:
  - Local files only. Playback sources are `content://` document URIs from the chosen folder
    (`Media3PlaybackPort.kt`, `AndroidSafSource.kt`). No `http` media item is built anywhere in
    `android/app/src/main/java`.
  - **Podcasts, internet radio and YouTube are not reachable on Android.** The Android sources
    contain no podcast, radio or YouTube code (the only matches are a comment and a Material
    `RadioButton`). `crates/reprise-android-ffi/` calls only `artist_portrait` and
    `cover_download` of `reprise-core`. The privacy page says the same ("no podcast, radio or
    YouTube features"). The streaming proxy and the radio module live in core but have no
    Android caller.
  - The only fetched content is artist photos and album covers from fixed hosts (section 5).
    There is no browser, no WebView and no user-supplied URL. The one outbound link opens a
    Wikimedia Commons credit page in the system browser, and only if the host is exactly
    `commons.wikimedia.org` over HTTPS (`ArtistCover.kt`, `isHttpsCreditUrl`).
- Answers:

| Question | Answer | Reason |
| --- | --- | --- |
| Violence | No | App has no content of its own; fetched images are artist photos and covers. |
| Sexuality / nudity | No | Same. |
| Profanity / crude humour | No | Same. |
| Controlled substances | No | Same. |
| Gambling / simulated gambling | No | No such feature. |
| User-generated content / users interact or exchange content | No | No accounts, no sharing, no chat, no uploads. |
| Shares user's current physical location | No | No location permission or API. |
| Digital purchases / real-money transactions | No | No billing library, no purchase UI. |
| Unrestricted internet access (browser-like) | No | Fixed HTTPS hosts only (section 5). |

- Caveat to state if asked: cover art and the user's own audio files are not controlled by the
  developer. The expected outcome is the lowest rating (Everyone / PEGI 3 / USK 0), but the
  rating is computed by IARC, not by this sheet.

## 4. Target audience and content

- Target age groups: **18 and over only.** Owner decision; the repository cannot decide it.
- Reason: a general-purpose player of the user's own files has no child-directed feature, and selecting any age group under 13 puts the app under the
  Families policy (extra SDK, ad and data requirements, teacher-approved review). Choosing 18+
  avoids that without false claims. Option: 13+ is also defensible, since the app collects
  nothing about the user, but 18+ is the smallest commitment.
- "Does the app appeal to children?" **No.** Nothing in the listing, icon or screenshots
  (abstract scene, nocturne theme) is cartoon or child-styled. Verify against
  `fastlane/metadata/android/en-US/images/`.
- Do not tick any age group below 13, and do not opt into the Designed for Families programme.

## 5. Data safety form

### 5.1 Basis

- The developer runs no server and receives no data (privacy page, intro).
- No account: no sign-in code. No analytics, crash reporting or ads: none of Firebase,
  Crashlytics, Sentry, ACRA or an ad SDK appears in `android/app/build.gradle.kts` or
  `android/build.gradle.kts`. Logs go to logcat only (`crates/reprise-android-ffi/Cargo.toml`,
  `tracing-android`).
- Network: HTTPS only. `usesCleartextTraffic="false"` in the manifest; the Rust client uses
  rustls with bundled webpki roots (manifest comment; `crates/reprise-core` `ureq`).
- The network gate is opened on every start with no switch
  (`crates/reprise-android-ffi/src/online_sources.rs`, `open_artwork_gate`). Therefore the
  transmission is **required, not optional**: the user cannot decline it inside the app. This
  corrects the "optional" that one might assume from the desktop app.

### 5.2 Hosts contacted by Android-reachable code

Verified against `artist_portrait/{deezer,wikimedia,release_cover}.rs`,
`cover_download.rs` and `musicbrainz.rs` in `crates/reprise-core/src`:

| Host | What it receives | Source |
| --- | --- | --- |
| `api.deezer.com`, `cdn-images.dzcdn.net` | Artist name (search); Deezer artist ID (album list); image download | `deezer.rs`, `release_cover.rs` |
| `musicbrainz.org` | Artist name or MusicBrainz artist ID from tags; album artist and album title | `wikimedia.rs`, `cover_download.rs` |
| `www.wikidata.org`, `commons.wikimedia.org`, `upload.wikimedia.org` | MusicBrainz ID derived Wikidata entity, image file name | `wikimedia.rs` |
| `coverartarchive.org` -> `archive.org` | MusicBrainz release or release-group ID | `cover_download.rs` |

Every one is on the privacy page. Each request also exposes the IP address and the user agent
`Reprise/<version> (https://github.com/marvinbaudach)` (`net/client.rs`).

### 5.3 Overall answers

- Does the app collect or share any of the required user data types? **Yes** (owner decided
  that artist and album names count as shared).
- Is all data encrypted in transit? **Yes.**
- Do you provide a way for users to request data deletion? **No.** The developer holds no
  data, so there is nothing to delete; the privacy page section "Your data and your rights"
  says so. Owner decision: if the console forces a choice for a data type that is "shared"
  with third parties, answer No and link the privacy page.
- Independent security review: No.

### 5.4 Per data type

| Play category | Collected | Shared | Notes |
| --- | --- | --- | --- |
| Personal info (name, email, address, IDs, etc.) | No | No | No account. |
| Financial info | No | No | No billing. |
| Health and fitness | No | No | |
| Messages | No | No | |
| Photos and videos | No | No | Artist photos are downloaded, none are uploaded or read from the device gallery. |
| Contacts, Calendar | No | No | |
| Location | No | No | No location API. The IP address reaches the services, but the app does not use it for location. |
| Web browsing | No | No | |
| Device or other IDs | No | No | No advertising ID, no install ID. |
| App info and performance (crash logs, diagnostics) | No | No | No crash reporter. |
| **Audio files > Music files** | **Yes** | **Yes** | See below. |
| App activity, Files and docs | No | No | Play counts, ratings and file paths never leave the device (privacy page: "never sends file names, file paths, your play history or your ratings"). |

The one "Yes" row: artist names, album artist and album titles (and MusicBrainz IDs read from
the user's tags) come from the user's music files and are sent to Deezer, MusicBrainz,
Wikidata, Wikimedia Commons, Cover Art Archive and the Internet Archive.

- Collected: Yes. Shared: Yes (third parties that are not service providers acting for the
  developer).
- Required or optional: **Required** (no switch on Android).
- Purposes: **App functionality** only. Not analytics, advertising, personalization or
  account management.
- Owner decision on the category: the Play list has no "track metadata" type. "Audio files >
  Music files" is the closest and the most conservative; "App activity > Other actions" is the
  alternative. Recommend the first, because the names come from the user's audio files.
  Consistency matters more than the label: the privacy page and this form must describe the
  same transfer.
- IP address: Play has no separate type for it. Recommended: do not declare it as location or
  device ID, but keep the privacy page sentence that every request reveals it. Owner decision.

### 5.5 Backup and on-device data

- `allowBackup="true"`, `fullBackupOnly="true"`, custom `RepriseBackupAgent`; include-only
  lists in `res/xml/data_extraction_rules.xml` and `backup_rules.xml`: the library database,
  play-count and listens-back journals, queue snapshot, resume position and the
  `reprise_android` preferences. No music files, no artwork cache, no widget state.
- The backup runs only when the user has device backup on (privacy page, "Android backup").
  The developer never receives it. My reading of Play's data safety guidance is that data
  stored on the device and backed up by the platform's own backup service need not be declared as
  collected by the app; this reading is not confirmed by the repository, so re-check the
  current Play help text before submitting.
- The app also writes `reprise-listens-back.rpl` into the user's chosen folder
  (`ListenReportWriter.kt`). It is local, never uploaded by the app, and is disclosed on the
  privacy page. It is not a collection.

## 6. Permissions and declarations

### 6.1 Declared in `android/app/src/main/AndroidManifest.xml`

| Entry | Type | Play requirement |
| --- | --- | --- |
| `FOREGROUND_SERVICE` | normal | None beyond the service declaration. |
| `FOREGROUND_SERVICE_MEDIA_PLAYBACK` | normal | **Foreground service permissions declaration** (6.2). |
| `INTERNET` | normal | None. |
| `ACCESS_NETWORK_STATE` | normal | None. Used to retry artwork after the network returns (`NetworkReturn.kt`). |
| `POST_NOTIFICATIONS` | runtime, API 33+ | No Console form. Requested at the first playback command (`MainActivity.kt`). The app still plays if refused. |
| `VIBRATE` | normal | None. |
| `RECEIVE_BOOT_COMPLETED` | removed with `tools:node="remove"` | Not present in the build. |
| `<service .ReprisePlaybackService foregroundServiceType="mediaPlayback">` | exported media session and browse service | Declaration form (6.2). |
| Two widget receivers, one `<queries>` block | not permissions | `<queries>` lists two packages and one notification-listener intent. It is not `QUERY_ALL_PACKAGES`, so it needs no all-packages justification. |

- Not declared, so no sensitive-permission form: `MANAGE_EXTERNAL_STORAGE`,
  `READ_MEDIA_AUDIO`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`,
  `QUERY_ALL_PACKAGES`, `SYSTEM_ALERT_WINDOW`, `SCHEDULE_EXACT_ALARM`, location, contacts, SMS,
  call log, camera, microphone. Storage access is the folder picker with a persisted tree grant
  (`AndroidLibrarySessionPort.kt`, `takePersistableUriPermission`), which needs no declaration.
- Merged manifest, checked 2026-12-07 with `aapt2 dump permissions` on the released
  `Reprise-Android-0.1.312.apk` (v0.1.391): the libraries add only `WAKE_LOCK` (normal, no
  declaration) and the signature permission `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`
  (androidx.core, internal). The only service with a `foregroundServiceType` is
  `ReprisePlaybackService` (mediaPlayback). Nothing sensitive.
- Android Auto: `automotive_app_desc.xml` and the `MediaBrowserService` action declare a media
  app. Play may ask for the "Android for Cars" form for the car surface. Owner decision at
  submission time; the repository does not decide it.

### 6.2 Foreground service declaration (`mediaPlayback`)

Play Console > App content > Foreground service permissions.

- Foreground service type: **Media playback**.
- Description of the user-facing feature (paste):

  > Reprise is a music player. When the user starts playback of a track from their own music
  > folder, the app runs a media playback foreground service that keeps the audio playing when
  > the app is in the background or the screen is off, and shows the standard media
  > notification with play, pause, previous and next controls on the notification shade and the
  > lock screen. The service is tied to the playback session the user started. Without the foreground
  > service the system would stop the audio as soon as the user leaves the app.

- Does the user know when the service runs? Yes: a persistent media notification
  (`ReprisePlaybackService.kt`, media3 `MediaSessionService`).
- Demo video: **required.** Link: `<DEMO_VIDEO_URL>` (placeholder). Content: start playback,
  press Home, show the notification, pause and resume from the shade and lock screen. Upload
  as an unlisted YouTube video or a public Drive link.

## 7. Store listing pointers

- Texts: `fastlane/metadata/android/en-US/title.txt` ("Reprise"), `short_description.txt`
  (80-character limit: "Play and browse your own music library. No ads, no tracking, no account." is
  within it), `full_description.txt`.
- Icon: `fastlane/metadata/android/en-US/images/icon.png`, 512x512 (Play requires 512x512).
- Feature graphic: `.../images/featureGraphic.png`, 1024x500 (Play requires 1024x500).
- Phone screenshots: `.../images/phoneScreenshots/1.png` to `5.png`, all 1080x2160 (aspect
  ratio 1:2, within Play's 2:1 limit; Play requires 2 to 8).
- Privacy policy URL: `https://marvinbaudach.github.io/reprise/privacy/`
  (`showroom/public/privacy/index.html`).
- Contact email for the store listing: the contact address on the privacy page.
- Category: Music and Audio. Price (the repo is GPL, no billing code): free. Owner decision: the
  optional website field.
- The full description says Android has no switch for artwork downloads and names all five
  hosts, which matches section 5.

## 8. Closed testing requirement

A personal developer account created after 13 November 2023 needs at least 12 testers opted
in to a closed test for 14 continuous days before it can apply for production access.

## Findings that contradict or extend the privacy page and handoff assumptions

- The privacy page covers every host the Android code contacts. No uncovered host found.
- Deezer also receives a Deezer artist ID for the album list (`release_cover.rs`). The page
  says only "artist name". The ID comes from Deezer's own answer, so no new user data leaves,
  but the page could say so.
- Transmission is required, not optional (no switch). Fill "required" in section 5.4.
- Podcasts, radio and YouTube are unreachable on Android, so the content rating needs no
  streaming-content answers. Handoff assumptions to the contrary are wrong for Android.
- `open_artwork_gate` writes `module.radio.enabled = true` into the Android database on first
  start (`online_sources.rs`, doc comment). No Android code reads it and no request follows,
  so it is harmless for the Play forms.
- Merged permissions were checked against the v0.1.391 APK (section 6.1): only `WAKE_LOCK` and an internal signature permission are added.
