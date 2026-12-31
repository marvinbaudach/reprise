# Changelog

Reprise release notes are curated from the changes that reached the stable
branch. They describe user-visible changes rather than reproducing commit
messages.

## [0.1.438] - 2026-12-31

### Library Doctor

- Undoing a cleanup puts the fixes that were taken back on the list of open
  findings again at once, also after a restart. Until now they were gone
  until the next scan. Nothing writes them again unless you apply them in the
  review.
- A cancelled or partly failed Undo says so and keeps offering Undo for what
  is still changed in the files.
- Undoing a filled-in year leaves the year empty again.

### Track list and player bar

- After a tag edit, the title, cover and rating in the track list show the new
  values at once, and the player bar follows an edit of a restored track that
  has not been played yet.
- In a narrow window the track list keeps to cover, title and artist, and
  keeps its sort order. "Show columns" brings back every column you chose.
- Double-clicking the cover of a track without an album plays the track.
- A small library window offers Compact Mode again.

### Podcasts and YouTube

- A notice about a failed refresh stays until that failure is gone, and each
  page reports only failures of its own kind.
- The preview in Add Channel shows the name the new source will get instead of
  its address.

### Keyboard and screen readers

- Each sidebar list is one Tab stop, and the arrow keys move inside it and
  reach the add buttons.
- The ListenBrainz row keeps the keyboard focus while the account is checked.
- Buttons that show only a symbol are announced by what they do.

### Translations

- Much more of the app speaks French: the main window, the queue, smart
  playlists, the tag editor, the Rhythmbox import and the lyrics view.
- Counts such as "5 fields" follow the plural rules of each language, and
  several messages about device sync, missing files, concerts and scanning can
  now be translated.

### Android

- The playback library is updated to Media3 1.11.2.

### Security

- The D-Bus library is updated to close RUSTSEC-2026-0740.

## [0.1.428] - 2026-12-27

### Android

- Artwork downloads can be turned off under Settings, Library & scan folder,
  Download artwork. The switch is on by default.

### Desktop

- The D-Bus library is updated to close RUSTSEC-2026-0724: a message with an
  unknown header field could cut Reprise off from the desktop session, which
  media keys and desktop media controls rely on.

## [0.1.426] - 2026-12-25

### Playlists

- Smart playlists can be created, edited and deleted in the desktop app. The
  + button on the Smart header opens an editor with a name, rules that must
  all match, a sort order and an optional track limit; a smart playlist's
  context menu edits or deletes it. Deleting asks first and never removes a
  track.
- Going back to a playlist that has been deleted shows Music instead of an
  empty list.

### Playback

- A song that gets stuck while starting after its file was slow to open is
  now started again instead of staying silent.

### Library

- Editing tags keeps custom Vorbis comments and multiple ISRC entries that
  were previously dropped.
- Removing tracks in a Reprise window that kept running while a newer version
  updated the library now says "Reprise was updated. Restart it to remove
  tracks." instead of a generic error.
- Artwork downloads refuse further reserved address ranges, and a host that
  answers with both public and reserved addresses is reached through the
  public ones. On an IPv6-only network that relies on NAT64, artwork from
  IPv4-only hosts no longer loads.

### Android

- After a restart, swiping on Now Playing or tapping next moves to another
  song right away. Until now neither worked on the remembered song before
  playback had started.
- Tapping the cover to switch between the cover and the visualizer no longer
  flips back and forth. Early in a session the choice can take a moment to
  save, and a second tap in that time used to show both answers in turn. Now
  only the newest tap decides what is shown, so two quick taps simply cancel
  out.

### Translations and command line

- The tag editor is translated into Simplified Chinese.
- The MCP server has been removed. `reprise-cli` is the only headless
  interface; it does not yet cover everything the MCP server did, such as the
  Library Doctor, device sync and the play queue.

## [0.1.418] - 2026-12-08

### Podcasts and online sources

- An episode whose feed rotates its image URL keeps its cached image. The
  new URL is adopted only once its image is cached or has been fetched, so a
  feed that changes a thumbnail token with every refresh no longer sends the
  episode back to the placeholder. At most eight such images are fetched per
  refresh, and with online artwork switched off nothing is fetched.
- Loading more of a YouTube channel treats thumbnails the same way: an
  episode keeps its cached image when the listing rotates its thumbnail URL,
  and the next refresh adopts the new one.
- Podcast artwork follows up to three redirects. A show whose feed image
  answers with a redirect, such as Hardcore History, fell back to the
  placeholder once its cached image was evicted. Every hop is still limited
  to public addresses.

## [0.1.404] - 2026-12-07

### Playback

- ListenBrainz scrobbling survives a refused submission. A rejected token,
  a refusal or invalid metadata no longer stops the scrobbling worker: the
  status says what happened and the queued listens stay put. A network
  failure or a temporary server error shows "Offline" and retries with a
  growing delay.
- ListenBrainz shows its connection state in one place, a single status row
  whose text the expander subtitle repeats, and the row's button follows the
  state: Connect, Retry or Disconnect. A refused submission carries a short
  reason with the token removed. The token field is cleared once its entry is
  hidden. A track that is already playing when ListenBrainz becomes active is
  not scrobbled; scrobbling starts with the next track.
- Last.fm scrobbling is gone, together with its preferences page.
  Credentials it stored in the system keyring are deleted once. Last.fm is
  now contacted only for similar artists in Concerts, and only when that
  option is on.

### Android

- The Android release build is reproducible: the Rust toolchain is pinned
  and build paths are removed from the native library, so F-Droid can build
  the app itself and ship it under Reprise's signature. This changes no
  behaviour in the app.

### Tools, packaging, and reliability

- Each release that moves the Android version now also publishes it as its
  own `android-v<version>` release with the signed APK and its checksum,
  which F-Droid fetches to compare against its own build. The desktop
  release stays the latest one.

## [0.1.402] - 2026-12-07

### Device sync

- Before the first sync to a phone that already holds music outside the
  Reprise folder, the device page says how much music is there, that it stays
  untouched, and that the Reprise app on the phone will show only the
  desktop's music afterwards. The notice is information only: the sync starts
  as usual, and the page looks the same for every other device.

### Library

- With the global online-sources switch off, which is the default on a fresh
  install, the Library Doctor no longer asks MusicBrainz or AcoustID, even
  from the command line or the MCP server. The switch is checked again
  between album groups, and a stored scan records whether the remote pass
  really ran.

### Discovery

- With the global online-sources switch off, New Releases no longer reaches
  the network: not for the background refresh, not for a manual fetch, and a
  refresh that is already running stops at the next artist. The status page
  no longer offers "Fetch now" while the switch is off.
- Release covers in the Releases view and its popover, and in release
  notifications, are downloaded only while the switch is on. Covers that are
  already visible load as soon as it comes on.

### Browsing

- Naming a new playlist no longer pulls the view into it. Committing the
  name with Enter, Tab or by moving the focus away used to select the empty
  playlist, so a click on an artist link made while the name was still being
  edited landed in the new playlist instead of on the artist.

### Playback and presentation

- A podcast or channel group header answers the pointer with the same hover
  tint as the episode rows. A group that is syncing stays untinted.

### Accessibility

- Each rating star announces its track, such as "Rate Alpha: 3 stars", so the
  stars of two rows no longer sound alike. The tooltip stays "Rate 3 stars".
- The search button in the header is announced as "Show search", apart from
  the search field, which keeps "Search all fields".

### Tools, packaging, and reliability

- A list that becomes shorter than its viewport no longer makes GTK log a
  critical warning and drop the scroll range Reprise had prepared for it.
- The exploratory UX test runner now runs every suite, and fails when a suite
  is left out; two oversized suites are split into smaller files.

## [0.1.395] - 2026-12-07

### Android

- When the folder you granted contains the desktop's device-sync mirror
  (`Music/Reprise` with its metadata file), the phone follows the mirror: it
  scans only the mirror, so the phone and the desktop share one library.
  Tracks outside the mirror leave the phone's library together with their
  listens, ratings and playlist entries. Files on disk are never touched.
- The mirror's playlists appear on the phone as desktop-owned playlists. They
  are replaced on every scan and disappear when the phone no longer follows a
  mirror.
- Listens on the phone are reported back to the desktop through a file in the
  mirror, and the phone reads the desktop's acknowledgement there.
- When `Music/Reprise` exists outside the granted folder, the library shows a
  persistent hint that opens the folder picker there.

### Tools, packaging, and reliability

- The `serde_json` crate moves to 1.0.157, which closes RUSTSEC-2026-0649 and
  RUSTSEC-2026-0650.

## [0.1.392] - 2026-12-07

### Android

- The Now Playing visualizer draws each frame without allocating memory for
  every shape. This removes about a third of the app's Java allocation during
  playback, which eases the hitches when swiping between songs.

## [0.1.391] - 2026-12-07

### Android

- Every release now also carries a signed Android App Bundle, the format
  Google Play accepts, next to the APK.
- Reprise publishes a privacy policy that names every service the Android
  app contacts and what it sends there:
  https://marvinbaudach.github.io/reprise/privacy/

## [0.1.390] - 2026-12-06

### Android

- After a swipe to the next song, the visualizer keeps the previous song's
  shape until the new song is heard, instead of briefly collapsing when the
  player resumes after buffering. If the new song stays silent, the shape is
  let go after two seconds.

## [0.1.389] - 2026-12-06

### Android

- The visualizer records why a shape held over a song change ends, so the
  brief collapse after swiping to a song with a quiet opening can be traced.
  Nothing changes in what the visualizer shows.

## [0.1.388] - 2026-12-06

### Android

- Backup and device transfer carry the library, the settings, the queue and
  the resume position to a new device. State that belongs to one device stays
  behind. The database is held still while it is copied, so the copy is
  complete.
- Choosing the music folder again after a restore keeps ratings, play counts
  and playlists. Each file is matched to its earlier entry by its path inside
  the folder, its size and its length.
- Tracks of the old folder that no chosen file takes over are shown as
  missing instead of staying behind unreachable. They keep their ratings,
  play counts and playlist entries, and a later scan that finds the file
  brings the track back.
- The screen that asks for the music folder again no longer says access was
  revoked. A newly set-up device never had it; the text now says so.
- TalkBack announces an equalizer band's gain in dB instead of a percentage.
- The spoken play count reads correctly whatever language the device is set
  to.

### Device sync

- The date and time of the last sync follow the language's own wording and
  order, such as "um" in German, instead of the English "at".

## [0.1.380] - 2026-12-04

### Android

- Settings open on their menu straight away. The playback settings are read
  before they are needed, so the first open no longer shows a loading line.
- Changing a playback setting or dragging the equalizer no longer waits for a
  running scan to let go of the library.
- Tapping a settings row twice while its page slides in opens one page, not
  two, so back returns to the overview. A second back while a page slides out
  no longer closes the settings altogether.
- Settings that are opened again no longer start with the error of the last
  visit.
- Covers are remembered from the last session and shown at once, then checked
  in the background. Downloads of missing covers no longer hold up the covers
  that are already on the device.
- The seek slider in Now Playing announces position and length to TalkBack.

### Library

- Playlists and lyrics files that begin with a byte-order mark are read
  correctly. The mark used to swallow the first timed lyrics line and made
  the playlist header count as a track.
- A line break in a title can no longer split its entry in an exported
  playlist.

### Tools, packaging, and reliability

- The command line answers an empty concert list with "no upcoming
  concerts" instead of printing nothing.
- Dependencies are on their latest compatible releases.

## [0.1.377] - 2026-12-03

### Playback and presentation

- The cover in Now Playing casts a shadow in its own colours. A cover
  without colour, such as a greyscale or near-black one, keeps a neutral dark
  shadow.
- The cover has a fine one-pixel contour, so a dark cover stands off a dark
  panel and a light cover off a light one.
- The Now Playing panel takes a faint tint from the cover and keeps its
  brightness, so the text stays as readable as before.
- Skipping within an album no longer makes the shadow and the tint flicker.
  They hold until the next cover is there.

### Discovery

- The Flatpak build carries its own Ticketmaster key, as it already does for
  Last.fm and AcoustID, so Concerts works there without a key of your own.

## [0.1.376] - 2026-12-02

### Playback and presentation

- When the next title in the player bar is shorter, the top of the previous
  title no longer stays visible above it.
- The blurred cover behind Now Playing is now a real blur. It used to be a
  small image enlarged, which showed as facets and a block grid behind
  covers with hard edges or lettering.
- A radio station whose stream stalls before any sound arrives is started
  again instead of staying silent. After three attempts Reprise reports the
  failure, and radio mode answers it by reconnecting as before.
- Pausing or stopping a track from a CUE sheet right as it starts no longer
  leaves the player showing it as playing.
- After a restart, pressing Play on the restored track scrolls the list to
  it in the same way from the player bar and from media keys, also after
  the greeting has been dismissed with Previous or Next.

### Browsing

- The place pill returns to where you came from. After "Go to artist" from
  Releases or Concerts it used to open Music; it now does exactly what the
  header's Back does.

### Library

- The Rhythmbox import counts only radio stations and podcast entries as
  "Podcasts & radio streams". Rhythmbox's internal bookkeeping entries no
  longer appear there.

### Tools, packaging, and reliability

- The D-Bus code (media controls, Trash, location, and the command-line and
  MCP clients) moves to `zbus` 6, which retires three unmaintained-crate
  warnings.
- Building from source needs Rust 1.96, the version the dependencies already
  required.
- The Android app builds on Compose BOM 2026.11 and API level 37.1.

## [0.1.359] - 2026-11-27

### Library

- The Rhythmbox import no longer counts files that Rhythmbox itself ignores
  as skipped. Rhythmbox keeps a record of every file its own scanner passed
  over, and the import's warning and its result page counted those as
  "Podcasts & radio streams". In a large library that could add thousands to
  the skipped total. They now appear in no count, so the skipped entries are
  only songs the import could not match, podcast episodes and radio streams.

### Tools, packaging, and reliability

- The diagnostics report records whether the first-run Rhythmbox switch
  started on, instead of always saying it started off.

## [0.1.358] - 2026-11-27

### Library

- When first run finds a Rhythmbox library, the "Import from Rhythmbox" switch
  in the setup dialog now starts on. It still only opens the import dialog
  after the library scan, where the import waits for your confirmation, and
  "Skip for Now" imports nothing. The import never changes Rhythmbox's files
  or your audio files.

### Tools, packaging, and reliability

- Dependency updates: `rusqlite` 0.43 and `rmcp` 3.11.0 for the MCP server,
  and Gradle 9.9.2 for the Android build.

## [0.1.356] - 2026-11-24

### Library

- The Rhythmbox import can be started later from Preferences. Preferences →
  Library now has an "Import from Rhythmbox…" row right after Rescan Library,
  which opens the same import dialog as the first-run greeting, so skipping the
  import at first start is no longer final. The row waits while a library scan
  is running and says "Scanning", and when this computer has no Rhythmbox
  library it stays unavailable and says "No Rhythmbox library found on this
  computer". Searching Preferences for "rhythmbox" finds it.
- The Rhythmbox import warning sorts skipped entries more accurately. A folder
  whose name only begins like your library folder, such as `Music2` next to
  `Music`, is no longer counted as inside the library. A file that is inside
  the library folder but not yet in the library is no longer called "outside"
  it. It has its own count, "files not in your library yet", in the warning
  and as its own row on the result page.

### Tools, packaging, and reliability

- Rescan Library from Preferences no longer crashes when the scan finishes.
  The footer of the Preferences window rebuilt its rows whenever the scan
  indicator changed, including while that indicator was still fading out, and
  removing a widget in the middle of its own animation crashed GTK. The scan
  indicator now stays in place and is only shown or hidden, and a rebuild
  requested while another one is running waits for it. A small library made the
  crash certain, because its scan finishes before the fade settles.

## [0.1.353] - 2026-11-23

### Library

- A restored track selection survives the startup greeting. When Reprise
  starts, it loads a random track so the player is ready to play. That track's
  row used to replace the selection and scroll position saved at the last quit,
  so a restart without a single click saved a different row each time. If the
  restored list already has a selection of its own, the greeting now leaves it
  and the viewport where they were. The first Play then reveals the loaded row,
  because startup did not place it.
- The Rhythmbox import dialog counts correctly and says why entries are
  skipped. Counts agree with their nouns ("1 entry", "3 entries") instead of
  one English form for every number. The warning before the import names each
  reason that applies: files outside your library folder, files no longer on
  disk, and podcasts or radio streams. The result rows keep what they restored
  apart: play counts raised and last-played dates restored sit on the
  "Play counts & last played" row, and the "Date added" row counts dates only.
  Titles and subtitles with an ampersand are no longer parsed as markup first,
  which logged three "Failed to set text from markup" warnings each time the
  import dialog opened.

### Playback

- A CUE track whose start was restarted keeps its own start position. When a
  hung start is restarted, the abandoned pipeline can still report a refused
  seek a moment later. That late report could clear the new pipeline's pending
  seek to the start of the CUE track. A report from an earlier start is now
  recognised and ignored.

### Tools, packaging, and reliability

- The diagnostics report shows only static text and typed numbers. Copy
  Diagnostics, the run log and the crash report no longer try to find and
  black out private text in free-form log messages, which could miss a name or
  a path. Log lines are now written from fixed message templates with numbers
  and other typed values, and any message that does not match a template is
  shown as an ellipsis. A crash report keeps its source location and
  backtrace only in shapes that cannot hold a library path, and a panic
  message is reduced to its static text or a standard phrase. Library paths,
  titles, artists and device names cannot reach a report this way.
- The run log is now `run.log`, with the previous run in `run.log.1`. The first
  instance after the update deletes the `reprise.log` and `reprise.log.1` files
  an earlier version wrote, because their lines were written under the old
  redaction and a report must not read them.
- A Flatpak diagnostics report names the GNOME runtime version of the sandbox
  instead of `gnome unknown`, labelled as the Flatpak runtime.
- The `url` crate moves to 2.5.9, with `form_urlencoded` 1.2.3, which closes
  RUSTSEC-2026-0592.

## [0.1.347] - 2026-11-20

### Playback

- A dead network mount no longer stops Reprise from noticing missing files
  elsewhere. When a track fails to play, Reprise checks in the background
  whether its file still exists. At most two of these checks used to run at a
  time across the whole library, so two checks stuck on a dead NFS or SMB mount
  blocked all the others, and a file missing from a healthy local disk was
  never marked as missing. The limit now applies per mount: a dead mount holds
  at most two checks, and every other mount keeps being checked.

### Tools, packaging, and reliability

- Dependency updates: `rusqlite` 0.42 (the bundled SQLite library stays at
  3.54.1), `rmcp` 3.10.0 for the MCP server, `lofty` 0.25.5 and `ogg_pager`
  0.8.0 for reading and writing tags, and `ort` 2.0.0-rc.15 for the
  experimental stem separation.

## [0.1.346] - 2026-11-20

### Playback

- A CUE track whose start hangs is now started over like a whole-file start,
  and plays from its own start position afterwards.
- A crossfade waits for the incoming track to start. If the track has not
  started in time, the fade gives way to a plain track change: the outgoing
  track plays out and its end is still reported, so the queue moves on. A
  crossfade also fits its ramp into the time that is left instead of cutting
  the outgoing track short.
- A playable CUE track is no longer skipped. One seek used to reach the FLAC
  parser three times, and when a following seek raced the leftovers the parser
  failed the stream and the player skipped the track. In a soak of 3000 starts
  under heavy load this happened 4 to 5 times before the change and never
  after.
- A hung start is restarted without freezing the window. The stuck pipeline is
  now set aside and cleaned up on a background thread, so a dead network mount
  or a stalled pipe no longer holds the interface until the read returns. A
  restart that cannot be carried out reports the track once instead of leaving
  it silent.
- Play, skip, pause, seek and stop no longer wait on a source stuck in the
  kernel. Every pipeline runs its blocking state changes and seeks on its own
  thread, `play` waits at most a quarter of a second for the start to answer
  and hands a start that is still hanging to the start watchdog, and a track
  that was paused or stopped during a CUE start no longer reports that it is
  playing. A dead mount still costs about 24 seconds per track before the
  player gives up on it.
- A track that faults on a dead mount is skipped without waiting for the check
  of its file. The file is now probed in the background, at most two probes at
  a time, and the notice about the faulted track waits at most a second for the
  answer before it falls back to a neutral message. The "too many unplayable
  tracks" notice still comes last.

### Tools, packaging, and reliability

- Copy Diagnostics and the run log keep the harmless fields of a log line
  again. Almost every structured field used to be replaced by `$REDACTED`,
  which left the reports hard to read. Numbers, versions, durations and plain
  identifiers under a known field name are kept, and everything that can
  identify a library, a device or a person is still redacted, as is every
  field name the policy does not know. A timestamp at the start of a log line
  is no longer mistaken for a file name, and a path with spaces is redacted as
  one path.
- SQLite and the MCP server move past four security advisories: `rmcp` 3.9.0
  and `rusqlite` 0.41.1 with the SQLite library 0.39.1 it brings.
- The async executor moves off its yanked 1.14.0 release to 1.14.1.

## [0.1.331] - 2026-11-03

### Library

- The Rhythmbox import finds the library when Rhythmbox runs as a Flatpak,
  including the Flathub build, and the Reprise Flatpak may now read it.

### Tools, packaging, and reliability

- Reprise keeps a log of each run in its state directory, readable only by you,
  with the previous run's log beside it.
- After a run that did not end cleanly, the next start says so once.
- Copy Diagnostics in the main menu copies a report with the enabled modules and
  the logs of the current and the previous run, ready to attach to a bug report.
- RELEASING.md states the public compatibility and release contract.

## [0.1.328] - 2026-11-02

### Android

- The artwork progress bar no longer appears on nearly every start. A run with
  nothing to ask the network for stays hidden, a scan that found no new or
  changed tracks starts no artwork search, and artists and albums without
  artwork are not asked again on every start.

### Tools, packaging, and reliability

- The experimental stem separation backend moves to ONNX Runtime bindings
  2.0.0-rc.14.

## [0.1.326] - 2026-11-01

### Language

- Added an Italian translation, contributed by giallorosso84.

### Android

- Swiping back from a settings page slides the page away, as the back arrow
  does. The system back gesture used to fade and shrink it instead.

### Tools, packaging, and reliability

- Dependencies and build tools pick up their October patch releases, among
  them serde_json, Gradle 9.8.1 and the Kotlin Compose plugin.

## [0.1.324] - 2026-10-31

### Android

- Music on the phone plays as loud as other audio. The phone now normalises
  tracks to -14 LUFS, the level streaming services use, instead of the
  ReplayGain reference of -18 LUFS. That reference turned typical masters down
  by 8 to 10 dB, and in the car navigation prompts drowned the music out. A
  track with no known peak is never raised above its tagged gain, so it cannot
  clip. The desktop stays at -18 LUFS.

### Discovery

- An artist whose Deezer photo cannot be downloaded falls back to their
  Wikimedia Commons photo, with its photographer's credit. Deezer's image
  server refuses some networks, such as some VPN exits, and those artists used
  to stay without a portrait. A refused download is not recorded as "no photo",
  so the Deezer photo is tried again on the next fetch.

### Tools, packaging, and reliability

- The TLS and async runtime libraries are raised to releases that fix newly
  published security advisories (rustls, rustls-webpki, webpki-roots and
  tokio).

## [0.1.321] - 2026-10-13

### Discovery

- An artist's portrait is never one of their own release covers any more.
  Deezer sometimes offers an album cover as an artist's picture; Reprise now
  compares it with the artist's releases and drops it, including a copy it had
  already cached. Without a usable Deezer photo, the portrait comes from
  Wikimedia Commons, found through MusicBrainz and Wikidata, and is stored with
  its photographer's credit and licence. Artists without either keep their
  generated avatar.
- A Commons portrait credits its photographer. On the desktop, the portrait in
  the Releases column and on the Stats artist card shows the credit as its
  tooltip, and "Open image source" opens the photo's page on Wikimedia
  Commons. Deezer portraits carry no credit.

### Device sync

- "Sync automatically when this phone connects" can be switched while a sync is
  running. The switch used to snap back. "Remove from phone when removed from a
  playlist" shapes the running sync, so it is now locked until the sync ends
  and says why, instead of snapping back.
- Planning a sync no longer fills the system journal. Every update of the sync
  page logged one warning for each selected track that had not been analysed
  yet, thousands of lines on a large selection. Unanalysed tracks are expected
  and are no longer reported; real failures are summarised once per pass.

### Android

- The artist page's portrait and Play button scroll away together. The portrait
  used to be cut off at an invisible edge under the Play button. The title row
  stays pinned and takes the surface colour once content passes beneath it.
- A Commons portrait carries a credit line beneath it on the artist page,
  naming the photographer and licence. Tapping it opens the photo's page on
  Wikimedia Commons.

## [0.1.317] - 2026-10-12

### Android

- Bringing the app back from the background no longer crashes it. When the
  playback service was ended while the app sat in the background, the Now
  Playing visualizer kept a reference to the service's closed visualizer
  engine, and the first frame drawn on return tried to use it. The engine now
  stays harmless once closed, and the visualizer picks up a fresh one when the
  app reconnects.

## [0.1.316] - 2026-10-12

### Library

- A library scan or a schema migration no longer fails when Reprise writes
  something else at the same moment. While a scan ran, the window kept saving
  settings, ratings and the listen journal on its own connection, and a commit
  from there could make the scan's own write fail without a retry. Scans and
  migrations now take the database's write lock before they write. A scan of a
  folder emptied of its music no longer fails the same way when it marks the
  tracks as missing, and checking a slow share for vanished files no longer
  holds the lock while it waits.
- The last track of a CUE file lasts as long as its audio, not as long as the
  file's header claims. Where the analysis of that track ends becomes its
  duration, so a file whose header understates its length shows the real
  length of its last track, and the desktop plays it to that end. A sheet edit
  that renames a title keeps the length already learned. The first play, before
  the analysis has finished, still uses the header's length.

### Playback and presentation

- A track whose start hangs is started over instead of staying silent.
  GStreamer's playbin3 sometimes never leaves its ready state on a local file.
  Reprise now watches how long the file source stands still, restarts the
  start after 4 seconds, then 8, then 12, and only then gives up, so a slow disk
  or share that keeps reading is waited for. A start that never finishes is
  reported ("This audio did not start — play it again in a moment" for
  external audio) and skipped. A player that never manages to start a track
  also stops skipping: the skip count used to go back to zero after every
  skip, so a broken audio sink could skip through the whole queue for ever with
  Repeat All. Skipping now ends after at most one pass through the queue.
- Events from a stream already left no longer reach the next one. An error that
  arrived just before Next was pressed used to skip the new, healthy track (or
  mark it missing), and a late position tick of the old track was credited to
  the new one.
- A rebuilt player pipeline plays at your volume. When a start fails, Reprise
  rebuilds the pipeline and tries once more, and the fresh pipeline used to
  play at full volume: a listener at 30 % suddenly heard the retried track at
  100 %.
- A CUE track starts reliably instead of being skipped. A track at the start
  of its file got a redundant seek that sometimes made the FLAC parser fail
  under load, and Reprise took that for a broken file. A track that starts at
  zero now plays straight from its preroll, and any other start waits for its
  seek to land before it plays.
- A CUE track's gain steps at the exact sample of the boundary. The buffer
  that held the boundary used to play whole at the previous track's gain, up to
  tens of milliseconds of the next track at a gain that could be several dB
  off. That buffer is now cut in two at the boundary frame.
- The next CUE track is shown when it is heard, not about a second before. The
  hand-over was announced when the track passed the pipeline's gain stage,
  ahead of the audio still buffered behind it; it now waits until the audio
  reaches the output.
- A track promoted by a crossfade ends and hands on to the next one. The
  crossfade's second pipeline had no consumer on its spectrum output during the
  fade, the queue behind it filled, and the promoted track never reported its
  end, so the queue never moved on from it.

### Browsing

- Ctrl+F closes the open search popover while its entry has the focus. The
  shortcut did nothing there; it closed the popover only when the focus was
  elsewhere. Closing keeps the query and returns the focus to the list.

### Podcasts and online sources

- Downloads from an automatic fill-up no longer stay "Downloading". Episode
  rows showed "Downloading" with a full progress bar for ever although the files
  were on disk, because the worker's answers shared one slot and a finished
  episode's answer could be overwritten by the next episode's. Every
  episode's final state is now delivered, and a refresh lets a file on disk win
  over an in-flight state that was held.
- The cached and offline banners of the Podcasts and YouTube views read as
  sentences. They used to embed the footer's label as if it were a bare time
  ("Last checked Updated 2 min ago"), and the Podcasts banner said "channel".
  The banners now say how old the cache is ("just now", "3 hours ago"), count
  episodes or videos in singular and plural, and drop the age clause when it is
  not known. The age is the last successful check of that view's own kind, so a
  failed "Try again" no longer makes a three-day-old cache read "from just
  now", and a YouTube fetch no longer dates the podcasts. German and Spanish
  are translated.

### Android

- A fresh start no longer flashes every bar of the visualizer before the live
  audio speaks. With no live audio yet, the engine drew the stored
  spectrogram's frame, which sits at about twice the live level, and the peak
  caps it raised outlived the flash. The bars now wait for the first live audio
  for up to half a second, showing the resting wave meanwhile.
- A swipe hands the visualizer over without empty cards or jumps. The
  neighbour card mirrors the live spectrum for the whole drag and settle
  instead of drawing the incoming song's stored frame at the outgoing song's
  playhead. A stream reset keeps the last live shape, the adopted shape is
  held until the new stream has decided its level, and a swiped-in panel keeps
  that shape until its own audio arrives, instead of showing an empty card or a
  stored-frame hill while it waits for it. A rise in gain brakes before it
  can draw one over-tall frame.
- A seek measures the visualizer's gain again. A seek into a much quieter or
  louder passage kept the gain of the passage that was left; the stream is now
  measured again when playback resumes after a seek.
- The song swipe settles faster and drops fewer frames. The home-screen widget
  used to redraw several times on a track change, right inside the settle
  animation. It now redraws once, about a second later, and buffering counts as
  playing. The panel blur is off during the swipe, the settle takes 300 ms
  instead of 480 and the fog crossfade 500 ms instead of 1000. On a Pixel 10
  Pro XL release build, late frames in the first 300 ms of a swipe fell from
  8.1 % to 2.4 %.
- The song swipe and Now Playing do less main-thread work per frame. The
  home-screen widget copies its cover once per redraw instead of once per
  layout, the visualizer glow builds its gradient once instead of every frame,
  and the visualizer crosses into the core twice per frame instead of six
  times. This reduces load; no gain in smoothness has been measured.
- A song restored after a cold start keeps its paused position and answers a
  seek before the first play. The playhead was never stored, a restored song
  had no duration until the player loaded it so the waveform did nothing when
  tapped, and a seek before the first play was dropped. The position is now
  remembered when a song starts, pauses or is seeked while paused, and the
  first play starts at it. A force-stop while a song plays resumes from the
  last of those, not from the live playhead.
- The Now Playing seek labels, artist line and transport row keep apart on a
  small phone at a large font. The cover, title and seek bar used to sit at
  fixed fractions of the screen height, so on a 360 x 640 dp phone at font
  scale 2.0 the time labels ran into the shuffle and repeat buttons and the
  title into the seek bar. The layout is now computed from measured heights:
  the transport row stays where the navigation bar puts it, and the seek bar,
  the title and the cover give way in that order only when there is no room.
  Text and touch targets never shrink.
- The mini player centres the playing title and its artist in the text column
  beside the cover.
- A CUE album lists, plays and analyses correctly on the phone. Listing one no
  longer crashes the library tab: the lists keyed their rows by the file's uri,
  which every track of the file shares. Consecutive Opus tracks of one file
  play on without the renderer restarting. Each gapless track gets its own gain
  from its first sample, where it used to get the previous track's until the
  hand-over, and the gain steps at the exact sample of the cut. The last track
  of a file plays to the end of the audio even when the FLAC header
  understates its length, however well the file compresses.
- The track-analysis backfill finishes on a library analysed before loudness
  was measured. It listed a track without a current loudness as pending, then
  counted it done without decoding it, and listed it again, so done and total
  grew together for ever. Such a track is now decoded and stored like any other.

### Tools, packaging, and reliability

- The GTK frontend's production code can no longer panic. A panic in a signal
  handler aborts the whole application, so a broken internal assumption is now
  logged, asserts in debug builds, and takes a neutral path in release builds.

## [0.1.293] - 2026-10-08

### Library

- An album ripped as one audio file plus a CUE sheet is listed as its tracks. A
  `.cue` sheet beside the audio file, or a sheet embedded in a FLAC's
  `CUESHEET` comment, splits the file into the tracks the sheet names, in sheet
  order, each with the sheet's title and artist and its own start, end and
  duration; what the sheet leaves out comes from the file's own tags. A rescan
  follows the sheet: a track it still has keeps its rating and play count, and
  removing the sheet makes the file one track again. A sheet that cannot be
  applied, because it does not parse, names a missing file, or is larger than
  1 MiB or 999 tracks, leaves the audio as one ordinary track and raises an
  issue that names the sheet. Moving or relinking the file keeps all of its
  tracks, removing one track from the library keeps its siblings, opening the
  file or an M3U line that names it adds all of its tracks in play order, and
  each track gets its own waveform, spectrogram and loudness measured from its
  own stretch of the file. A track cut from a sheet has no tags of its own, so
  the tag editor leaves it out and says how many tracks it left out, and its
  lyrics come from the online sources and the cache, never from a file beside
  the album. Library Doctor does not check such a track. Move to Trash sends a
  CUE file to the Trash only when every one of its tracks still in the library
  is selected, and the sheet beside it goes along unless another file still
  needs it; the selected tracks of a file whose other tracks stay are hidden
  from the library instead, the confirmation counts both, and a hidden track
  stays hidden across an edit of its sheet. A sheet that cannot be applied is
  listed under Issues → Import errors. Device sync copies a CUE file once,
  converted per the device profile like any file, with a sheet derived for the
  device beside it; each selected track keeps its own entry, and the file and
  its sheet leave the device with the last track that needs them. A phone's
  listens and ratings count for the right track of the file.
- Statistics and Library Doctor treat titles that differ only in the style of
  a dash, apostrophe or quotation mark as one. "Guns N' Roses" and "Guns N’
  Roses", or "Jay-Z" with a typographic hyphen, are no longer counted as two
  artists, and Library Doctor no longer sets them in separate groups.

### Playback and presentation

- Tracks play at an even loudness, with or without ReplayGain tags. Reprise
  measures each track's integrated loudness (EBU R128) while it analyses the
  library and aims at the ReplayGain 2.0 reference of -18 LUFS. A track that
  carries ReplayGain tags is still normalised from them, and the tags win over
  a measurement of the same track; Off disables both, and a boost never lets
  the track's peak clip. The next track's own gain is applied at its first
  sample, in a gapless hand-over and in a crossfade, and changing the mode
  reaches the playing track at once. ReplayGain tags are now read from every
  tag format, and the measurement travels with the analysis files to a phone.
- The Song Visuals bars no longer pump when a new song starts. At a track change
  or a fresh start the spectrum carried the previous song's sensitivity: a
  louder song drew a wall of pinned bars, a quieter one stayed dim for seconds,
  and a cold start swelled the whole frame and then dropped. The visualizer now
  measures the new song's level instead of carrying the old one. On the desktop,
  a track change or a seek lets the bars fall from their old heights instead of
  collapsing. A song that opens with a long quiet intro or a fade-in no longer
  pins the bars when its body arrives, and music that drops to digital silence
  every fraction of a second, such as hard-gated electronic music, no longer
  keeps the measurement running. A song that gets louder within its first
  fourteen seconds is drawn a little dimmer for a few seconds instead.
- A CUE track plays only its own stretch of the audio file. Its elapsed time
  counts from zero, its duration is its own length, and a seek stays inside it,
  so the seek bar, the scrobble length, Previous, the sleep timer and the lyrics
  lookup all measure the track rather than its file. The last track of a file
  plays to the end of the audio. With the transition set to Gapless or
  Crossfade, consecutive tracks of one file play on without a gap or a reload,
  each at its own loudness; any other change into or out of a CUE track is a
  hard change with no crossfade, and may have a short gap. Starting a CUE track
  no longer blocks the window while its file loads.

### Browsing

- A click on a column header sorts the music table. The header's click handling
  was lost when the table was built, so a press did nothing: no sort, no arrow.
- Back after a Quick Open jump from the Library Doctor returns to the Doctor,
  where it used to land on the library.

### Accessibility

- Screen readers read the sidebar's section headings and its new-playlist
  button, the rows of the Add filter and browse choosers, and the items of
  every popover menu by name. Since GTK 4.18 popover menu items reached screen
  readers without a name.

### Session

- Reprise keeps its session when it is ended by a signal. A logout,
  `systemctl --user stop`, `kill` or Ctrl+C used to lose everything since the
  last save. Reprise now saves the window geometry, the place you were
  browsing, the queue and Up Next, closes its window like a normal close, and
  quits, even when a dialog such as the first-run wizard is open. A repeated
  signal within three seconds does not cut the save short, and an application
  that never answers is ended after ten seconds.

### Android

- Volume normalisation is offered in the playback settings. A "Volume
  Normalization" row offers Off, Per Track and Per Album, as on the desktop,
  and a choice applies at once to the playing track and the one queued after
  it, without restarting either.
- A swiped track change no longer makes the visualizer pump. The bars handed
  to the next track were seeded far too high, so the whole spectrum jumped,
  sagged and crept back over several seconds. The seed now continues the shape
  on screen.
- A CUE album plays on the phone track by track. Each track of a synced CUE
  file is listed, played and analysed as its own stretch of the file: it starts
  at its own start and ends at its own end, the last one at the end of the
  audio, and the notification, the lock screen, Android Auto and the widget
  show that track's own title and artist with the file's cover. One decode of
  the file measures the seek-bar shape, spectrum and loudness of every track
  in it, and a file that cannot be measured is remembered and not decoded
  again until it changes.
- A track the phone decodes itself fills its seek bar from the left while the
  decode runs, instead of staying empty until the whole file is done, and a
  track change stops the outgoing track's decode. Background analysis keeps
  its running decode through a buffering blip or a pause of up to ten seconds.
- Next on the last track, with Repeat off or Repeat one, does nothing and the
  song keeps playing, as Previous does on the first track; the end of the last
  track still ends playback.
- In landscape the mini-player and the Now Playing transport clear the
  navigation bar, so the gesture handle or a three-button bar at the side no
  longer sits over the controls.
- The phone's home-screen widgets load in the release build. The code shrinker
  also stripped the constructor WorkManager uses for every job, so both
  widgets stayed on their loading layout. One more keep rule restores it.
- The phone's release build starts again. Since the home-screen widget landed,
  every release build crashed at start, because the code shrinker stripped the
  constructor of WorkManager's database. One keep rule restores it. Debug
  builds were never affected.

## [0.1.248] - 2026-10-05

### Playback and presentation

- The player bar has a sleep timer. A moon button left of the volume control
  stops playback after 15, 30, 45 or 60 minutes, or at the end of the current
  track, and the same menu cancels it. When the time runs out, the volume fades
  over four seconds, playback pauses, and the volume returns to where it was.
- Ctrl+K opens Quick Open. It jumps to a track, album, artist, playlist,
  podcast show or radio station by name, and radio stations appear only when
  the Radio module is allowed online.
- The Song Visuals bars move like CAVA's again. A kick drum pulled the whole
  spectrum down for a moment, and quiet bands snapped to zero instead of
  falling. The port now matches CAVA's own core: the frame-wide duck applies
  only while the bars calibrate at the start, and quiet bands fall smoothly.
  This holds on the desktop and on Android. A louder track that follows a quiet
  one may touch the top for a moment, as it does in CAVA.

### Android

- Deleting tracks can be undone. Instead of a confirmation dialog, the deleted
  tracks leave the list and the queue at once, and a snackbar offers Undo for
  six seconds, or longer when accessibility settings ask for it. Only then are
  the files moved to the trash. If the app is closed or killed in that window,
  nothing is deleted, and Undo puts the rows and their queue positions back.
  Tracks waiting to be deleted cannot be played from album or artist pages.
- Removing a track from the queue can be undone. The row returns to its old
  place.
- Android Auto can browse the library. It offers Recently played, Playlists,
  Albums, and Artists with their albums and songs, and a tapped song plays with
  its list as the queue. Only Android Auto, Wear and the app itself may browse
  or control playback this way.
- A home-screen widget controls playback, in a 4×1 and a 2×2 size. Tapping the
  cover opens the app, and with nothing to resume the buttons open the app as
  well. The notification, the lock screen, Android Auto and the widget all show
  the title, artist, album, duration and cover.
- After an app update the phone shows the visualizer and fetches covers by
  itself. Until the library folder was picked again or a scan ran, the track
  restored after the update never got its waveform and spectrogram, so the
  visualizer stayed blank, and album covers were not downloaded. The phone now
  computes the analysis even before the folder is registered, retries one that
  was cancelled or failed up to three times, and starts the cover pass as soon
  as the restored folder is registered. A real network return also restarts
  the background cover pass once, unless the artwork download was stopped by
  hand.

## [0.1.235] - 2026-10-05

### Library

- A cover is found when the title differs only by typographic punctuation. An
  album tagged "Selected Ambient Works 85-92" never got a cover, because
  MusicBrainz titles it with an en dash and the lookup compared titles and
  artists strictly; the miss then wrote a not-found marker that blocked every
  retry for seven days. Dashes, apostrophes, quotes and the ellipsis now match
  their plain forms for album and artist alike, accents still count, and the
  markers the old matching wrote stop blocking at once.
- Stopping the artwork run no longer swallows the next cover pass. An idle stop
  was remembered and cancelled the next, unrelated cover pass; a stop that came
  between the artist portraits finishing and the cover pass starting was lost,
  so the cover pass started anyway. A stop now cancels exactly the pass it was
  meant for, and a failure in between no longer leaves the hand-over stuck.
- Covers retry when the desktop comes back online. Artwork now starts at most
  one cover pass when the network returns, if switching it on was waiting for a
  connection or the previous pass left a temporary failure behind. A return
  during a running pass is retried once that pass ends, and a drop back offline
  cancels the pending retry.

### Podcasts and online sources

- The "Popular in <country>" chip in Add Podcast survives one flaky answer. It
  failed on the first timeout or server error from Apple's chart service, which
  answered badly in three of eight probes, and left nothing in the journal. Each
  of its two requests, the chart and the lookup behind it, is now asked once
  more after a timeout or a 5xx; rate limits, client errors and unreadable
  answers still end it at once. Every failed attempt leaves one warning line in
  the journal with the step, storefront, attempt and reason, and never the URL
  or the provider's text. In the worst case the chip shows "Searching…" for
  about 40 seconds instead of 20.
- Radio says when it is turned off. With the Radio module off, the page showed
  an empty list. It now shows a note with a button that opens Preferences, and
  a Radio page that is already open recovers in place once Radio is switched
  on. Other source pages refresh only when their own online state changes, so
  an unrelated module toggle leaves them alone.

### Android

- A cover that failed offline arrives once the network is back. A cover that
  could not be fetched while the phone was offline never appeared later; only a
  relaunch brought it. The app now notices a validated network returning and
  retries at once, then again after 3, 10 and 30 seconds for VPN tunnels that
  come up late. Retries survive a rotation, a return that happens while the app
  is stopped is delivered once on restart, and the now-playing cover, the
  mini-player and the list row repaint when the cover lands.
- Track rows grow with the font scale. At a font scale of 2.0 the Titles list
  and the queue clipped the duration and the subtitle. Rows now take the height
  of their content and stay at 72 and 64 dp at scale 1.0 and below. Dragging in
  the queue follows the measured height, so a drag of one or two rows moves the
  track by exactly one or two places.
- The mini-player and the tab bar grow with the font scale. The mini-player cut
  through the subtitle's descenders at a font scale of 2.0 because its height
  was fixed, and the navigation bar had the same fixed height. Both keep their
  usual height at scale 1.0 and grow with their content above it.

## [0.1.225] - 2026-10-03

### Device sync

- A phone no longer syncs by itself unless asked to. The switch "Sync
  automatically when this phone connects" defaulted to on, and a phone with any
  selected playlist always counted as having work, so launching the desktop with
  the phone attached started a sync nobody asked for, and its mirror pass
  removed files from the phone's Reprise folder. A newly remembered phone now
  starts with the switch off, and every phone already remembered is switched off
  once; turning the switch on for a device works as before.

### Podcasts and online sources

- A podcast refresh no longer waits behind a download. Refreshing and
  downloading shared one worker, so a refresh queued behind a long download
  fill-up could take close to a minute instead of several seconds. Downloads now
  run in their own lane and a refresh never queues behind one, and each finished
  download job is logged with its duration and episode count.

### Android

- The library's status no longer pushes the list around. Errors and the
  deletion status share one pill over the top edge of the list, one at a time;
  an error carries a close button, and everything else lets taps through. On an
  artist or album page the pill sits below the title and the Play button
  instead of covering it. Artwork download progress is a thin bar on the top
  edge of the list, with its phase and count in the summary line ("68 artists
  · Artwork 0/2"), and the overflow menu offers to cancel the run.
- A track that was never played shows no play-count badge. The row keeps the
  badge's space, so durations stay on one line across played and unplayed rows,
  and TalkBack no longer announces "0 plays".
- Play counts fit their badge at every font scale. A count that did not fit
  wrapped onto two lines and pushed the duration down; counts from 1,000 up are
  shortened ("1.2k", "3M"), the column widens with the font scale, and TalkBack
  announces the exact count once instead of reading it twice.

## [0.1.222] - 2026-10-02

### Library

- A field that something other than the Library Doctor changed no longer stays
  frozen behind a Doctor write. A write refreshed its stored scan reading even
  when the library had already registered a newer change to that file, so the
  next scan skipped a file it should have re-read. The reading is refreshed now
  only while the library's own record of the file still matches it.
- An artist or album whose tag ends in a no-break space opens its own tracks.
  The desktop trimmed that character from the name before any query ran, while
  the database keeps it, so such a row opened the content of the plainly spelled
  artist or album instead.

### Android

- An artist can be deleted from the device together with all of its albums. A
  long press in the artist list, or the new overflow menu on the artist page,
  offers Play, Play next, Add to queue and Delete from device for the whole
  artist, not only the rows the page has loaded. An artist whose tag ended in a
  no-break space used to resolve to the plainly spelled artist's tracks, so
  deleting it would have removed the other artist's files; the lookup now keeps
  the spelling the row was listed with.
- Deleting no longer freezes the screen while the tracks are counted, and the
  library re-reads itself afterwards: an open artist or album page refreshes and
  stays open while anything is left, an emptied page closes, and tab, search
  and scroll position survive. The deletion status floats over the top of the
  list as a small pill instead of pushing every row down while it runs.
- The artist page's Play button plays the whole artist, not just the albums
  loaded so far, and a play still resolving when the page switches to another
  artist is dropped.
- The now-playing background crossfades over one second on a track change
  instead of cutting in a single frame.
- Rocking the volume keys skips the track: up then down for the next one, down
  then up for the previous one, while the screen is off or another app is in
  front and Reprise is playing. A single press stays a volume step, a haptic
  tick confirms the skip, and the gesture has its own setting.
- Count lines name the real total ("727 titles") instead of the rows loaded so
  far ("200 of 727"), and use the singular for one ("1 album • 1 track"). The
  mini player centres its content on the card, and Now Playing shows the
  remaining time before the player is ready instead of `--:--`.

## [0.1.217] - 2026-09-23

### Library

- A tag the Library Doctor writes stays written. After a successful apply the
  Doctor refreshed only the file identity of its own scan snapshot, so the next
  scan compared an identity it had just refreshed, found the file unchanged,
  and reused the reading taken before the write — scan after scan. On the real
  library that had frozen 300 rows, among them an album where the Doctor itself
  had renamed five of seven tracks and was then unable to see the two-spelling
  split it had created. The fields a write applied are now refreshed alongside
  the identity, and a schema migration repairs the rows that were already
  frozen.
- The track list stops snapping back after a fast search. A top-of-list restore
  that a later reveal had already superseded used to run anyway and stomp it,
  which read as an occasional jump right after a filter change.

### Podcasts and online sources

- The podcast list keeps its rows while it refreshes, and the updates popover
  keeps its content while a new fetch is in flight, instead of both blanking
  and filling again.
- Durations arrive for a YouTube channel that has more than one tab. Asking a
  channel root for a flat listing returns the tab list — Videos, Shorts, Live —
  and no videos at all, so the duration fill silently closed no gap on any
  refresh. It asks for the channel's videos tab now.

### Android

- Settings loses its "Online sources" page. Once artwork downloads became
  permanently on, nothing was left on it to decide, and it had been reduced to
  prose describing a switch that no longer exists.
- The settings overlay slides in and out the way its own pages already do,
  rather than crossfading into place.

## [0.1.216] - 2026-09-20

### Library

- Reloading the track list stops fetching every row again. On a library of
  100,000 tracks, clearing a search or changing the sort order took 271 ms, and
  258.8 ms of that sat in a single `items_changed` emission during which GTK
  asked for all 100,205 items and 201 synchronous window queries went to the
  database. Switching into the same rows from a different source had always
  cost 46 ms; a reload now takes that path too.
- A turned-off place leaves no trace in the sidebar. A dimmed "{n} turned off"
  row used to sit at the end of Library whenever an optional place — an online
  source, say — was switched off, and opening it jumped to Plugins with the
  disabled modules highlighted. That row is gone. A place that is off comes
  back through Plugins in Preferences, and a stored session that pointed at one
  opens Music instead.
- Titles that contain `&`, `<` or `>` are visible again. libadwaita reads row
  and banner titles and subtitles as Pango markup, so one bare ampersand in a
  track, album, artist, episode, channel, station, file or error text rendered
  the whole label empty — three strings in the German catalogue were affected
  as well. It is fixed where rows and banners are built, the same place toasts
  were fixed before, and the idiom checker now holds it there.
- The sidebar no longer keeps an empty band under a dismissed notice. Once the
  issues card was dismissed, the space it had occupied stayed blank: 162 px at
  1280x720, 42 px at 1024x600. The defect lived in the production window
  assembly, so the mock the layout tests use could never show it.

### Appearance

- Every view has been through a UX audit, and the corrections land together.
  The Devices section scrolls with the rest of the navigation list now instead
  of standing still while everything above it moved; only Issues and running
  activity stay pinned. The separate 284-line status bar is removed outright —
  it repeated counting the filter row already carried. Wording and
  capitalisation were normalised against the rulebook across every view and
  every shipped translation.
- The window keeps its player bar at small sizes. A tour of the real window
  measured its true minimum usable height at 635 px while the enforced minimum
  still said 400, so at 1024x600 the player bar could be squeezed toward the
  edge of the window and out of reach. The sidebar's library block now claims a
  realistic minimum and the player bar no longer shrinks below a usable size.

### Playback and presentation

- The glow behind the Now Playing cover follows a podcast episode's own
  artwork. Its cache was keyed on the cover's render generation alone, and one
  generation may legitimately publish the show's fallback image first and the
  episode's real artwork afterwards — so the second publish looked like a
  repeat of the first and the glow stayed on the fallback's colours. The key
  now carries the artwork stage as well.

### Podcasts and online sources

- Song Visuals reach a YouTube episode that was downloaded before Reprise
  recorded categories. Such an episode kept an empty category forever, because
  an already-downloaded episode is never fetched a second time. Playing one now
  spends a single yt-dlp call to learn its category — only for a YouTube
  episode whose stored category is empty, and only from the playback path,
  never as a sweep across the library.

### Discovery

- New Releases stops after three artists in a row that a source could not
  answer. A refresh used to keep asking for every remaining candidate even once
  a source was plainly down or rate-limiting, spending the run's whole request
  budget on answers it was not going to get. The untried candidates stay due
  for the next run rather than being marked as checked.

### Android

- The phone downloads album covers by itself. Album art was fetched by the
  desktop only, so a phone that never synced with one showed none at all.
  Artwork downloads on Android — album covers and artist photos alike — are now
  simply on: there is no question to answer and no switch to find, and the
  progress the desktop already showed for artist photos now names artwork in
  general. The desktop keeps its own consent flow unchanged.
- The phone computes its own waveform and spectrogram. Both used to arrive only
  through the `.reprise-analysis` sidecar the desktop writes, so without a sync
  the seek-bar spectrum was a flat line and the visualizer fell back to plain
  cover art after every automatic track change until its live engine produced a
  first frame. Reprise now decodes the audio on the device and runs the same
  accumulators the desktop uses.
- A library scan no longer freezes the app. Two recorded input-dispatch
  timeouts came from the same cause: the scan held the database writer for the
  entire folder walk inside one transaction, so tapping a track, skipping,
  shuffling, enqueuing or closing the app while the play journal flushed could
  block on that writer for minutes. The scan leases the writer per batch now,
  and queue persistence and the play journal try for it with a bounded backoff
  instead of waiting without end.
- The seek bar follows the finger. On the device it ignored nearly every drag
  and most taps — a tap only registered if the finger held perfectly still, and
  dragging the head moved nothing at all.
- Media controls outside Reprise work again. A third-party launcher's media
  widget showed the right track but its buttons did nothing: the session
  advertised the actions and the tap arrived, and Reprise then dropped the
  command as coming from a package that does not exist. media3 1.11.1 checks
  controller visibility, and the controllers it trusts are now declared in the
  manifest.
- The song swipe keeps its panels and settles on the right track. Swiping to a
  neighbouring song while the visualizer was showing could flash plain cover
  art over a panel that has no spectrogram of its own; such a panel now mirrors
  the live scene in its own accent. A swipe that had just changed track could
  also fail to settle, because in a narrow window its own trailing drag flag
  was read as a new swipe starting.
- A settings page slides instead of fading through the overview. No settings
  page paints its own background, so the navigation graph's default crossfade
  let the incoming and outgoing pages show through each other for most of a
  second. Pages now slide over 300 ms with the page behind moving a quarter as
  far, which reads as one stack rather than two overlapping ones.
- Long titles stay on the screen: a long track title in Now Playing is measured
  against the real display width.
- Opening an artist or album shows that it is loading, and a slow open that a
  new navigation overtakes can no longer land on stale content.

## [0.1.191] - 2026-09-12

### Appearance

- The sidebar toggle is always in the header now. It used to be missing after
  a normal start and only appear once the Layout preference was touched: the
  one startup sync read `gtk_widget_is_visible`, which requires every ancestor
  to be visible, before the window was presented, so it always read hidden and
  hid the button, and nothing resynced it afterwards. The same wrong read
  guarded the restore of a manually collapsed sidebar, so a collapse never
  survived a restart. Only the toggle's pressed state now mirrors whether the
  sidebar is shown, a collapsed sidebar comes back collapsed, and clicking the
  toggle while the Layout option has the sidebar switched off turns it back on
  by writing that setting first, leaving the button untouched if the write
  fails.

## [0.1.190] - 2026-09-12

### Playback and presentation

- Closing the window saves the session again. Every exit under Wayland crashed
  within about 4 ms, and the slow close that followed was `systemd-coredump`
  writing a dump of tens to hundreds of megabytes; because the crash hit the
  very first close handler, the handler that saves geometry, queue, scroll
  anchor and the clean-exit marker never ran, so every exit looked like a crash
  and the next launch rescanned the whole library. The cause was the
  mini-player window, which is built ahead of time but never shown until
  compact mode is entered: GTK reads that window's surface while tearing it
  down, and a window that was never shown has none. The window being destroyed
  is now realised first, in both directions, and Ctrl+Q closes the window
  through that same chain instead of quitting around it.

- Six soft drops of the blurred artwork drift behind the cover, where two rigid
  clouds used to move. Each layer baked its shapes into a single picture before,
  so nothing inside a layer could move against anything else; whatever drove
  them, they travelled as one form. Each drop now carries its own picture and
  its own long, slow waves for position and size, and because no two of those
  waves share a period they meet, merge and part without ever repeating. In
  light appearance a layer is composited in one pass instead of one pass per
  drop, so overlapping drops no longer multiply each other down into a dark
  blotch.

### Appearance

- The Now Playing panel settles into its final proportions. The cover grows to
  184 px, the head band follows one specification from the cover's top edge down
  to the footer, and the segment control is rebuilt against libadwaita's own
  nodes instead of selectors it never had. The list rule fades out at both ends.
  The panel cover keeps one static shadow, and the reactive lift that follows
  the music stays where it belongs, on the player bar.
- The album name in the head band gets a tone of its own, and title, artist and
  album are each held to a 4.5:1 contrast floor across all three themes and both
  appearances, including the extreme where the accent colour composites onto the
  sidebar behind them.

### Podcasts and online sources

- Online sources are asked about in one place now: the first-run wizard. A
  discovery banner used to ask the same question a second time on every fresh
  install, tucked behind the welcome dialog even though the wizard had just
  asked it; it also stayed on screen after being answered and drew as two
  overlapping surfaces with its `Not now` button clipped against the window
  edge. The banner is gone outright, so the wizard's answer is the only one
  asked, and Preferences / Plugins remains the one lasting place to change
  sources afterwards.

## [0.1.185] - 2026-09-11

### Playback and presentation

- Two soft clouds of light drift behind the cover. They replace the turning
  shimmer disc, and their colour comes from the blurred artwork itself rather
  than from an extracted palette, so a cover that is mostly one hue lights the
  panel in that hue and a grey cover stays quiet instead of guessing. Dark
  themes add the light to the band, light themes lay it over the band as a
  veil. Both layers share one clock half a period apart, a track change
  crossfades the old cover's light into the new one's, and GNOME's
  reduce-animation setting holds the clouds still without snapping them to a
  rest pose. The path they walk is wide enough to be seen: twice the travel of
  the first cut, a ten-degree turn, and stronger light in both layers.
- Lyrics that already sit on disk appear at once. Measured against a real
  library, a third of all tracks went to the network on every play, and more
  than half of those had a plain-text sidecar the app had already read — the
  spinner covered lyrics that were sitting right there. The upgrade to synced
  lyrics no longer wipes the plain text while it waits, a network round that
  timed out is remembered so the next play does not ask again, and the batch
  scan now upgrades the plain sidecars it used to skip. Lyrics that live only
  in a tag are left alone by the automatic upgrade, because a downloaded `.lrc`
  would shadow them for good.

### Appearance

- The Devices section rests on the sidebar floor. It floated about 95px above
  the bottom edge because a collapsed job card kept reserving its full height
  while it revealed nothing; the card's child now follows its revealed state,
  so an idle dock measures zero.

## [0.1.179] - 2026-09-10

### Playback and presentation

- Leaving the compact player no longer flashes the library at the wrong size.
  The switch back used to resize the one window from the mini card's dimensions
  to the library's, with the library content already mounted in it, and held
  that visibly wrong frame for about a sixth of a second. The compact player is
  now a window of its own: switching modes presents one window and hides the
  other, so no frame is ever shown at a size it should not have. The library
  window keeps its geometry across a round trip through compact mode and across
  quitting from it, the maximized state survives the switch, and the mini player
  keeps its window shortcuts.

### Appearance

- The filter row is as tall as the pills in it. `+ Add filter` and the search
  chip are both authored at 36px, but only the chip rendered there: Adwaita's
  own button padding stacked on top of the authored height, the `pill` class
  added ten more pixels per side, and because the bar stretches its children the
  38px chip was pulled up to the button's 58px. The two looked aligned while the
  row simply took its height from the button. Zeroing the vertical padding makes
  the authored height the one that renders, so **the filter row is 20px
  shorter**.
- The magnifier in the search chip sits on its centre line. At 13px it was
  scaled off the 16px grid symbolic icons are drawn on, and the image was
  centred inside the chip's full height — half a pixel high. It is 16px now, and
  the centring is left to the box, the way the `x` beside it already did it.

## [0.1.175] - 2026-09-10

### Library

- A cover that is only being throttled is no longer remembered as missing. The
  Cover Art Archive sits behind CDNs that answer a rate-limited request with
  `401` or `403`, and both were read as a definitive "this release has no art".
  One such answer was enough to note the album as coverless for a week, so the
  cover stayed away long after the throttling had passed. Those two answers are
  now retried like any other temporary failure, and nothing is written down.

## [0.1.174] - 2026-09-10

### Library

- The cover search finds what is there. An album whose tag carries a store
  decoration — `Evolve [Explicit]`, `Self Inflicted (Deluxe Edition)`,
  anything ending in `- Single` — returned no search results at all, because
  the decoration went into the query verbatim and MusicBrainz matched nothing.
  The search now retries once with the decoration stripped, and only when the
  strict attempt found nothing, so an album that already worked cannot change.
  A second defect sat behind it: only the first matching release was ever asked
  for art, and when that one had none the album was given up on even though a
  later release carried the cover. The search now walks the candidates.
- The background-activity panel in Preferences stays hidden while nothing is
  running. It used to show its heading on every page, leaving an empty band
  under it.
- The filter pill shows only the term. It used to spell out every field it
  searches inside the chip itself, which made it long and repeated the same
  list in every view; where the search looks is still explained by the scope
  caption.

### Appearance

- The mini player follows the appearance. Its card, edges and text had never
  been re-themed for light mode — the title and artist were near-black on a
  near-black tint, which is a contrast ratio of about 1.05 and effectively
  invisible. The play button's teal glow was hardcoded in the same way and read
  as glare once the card around it turned light.
- The turning disc becomes visible again. The blurred cover behind the album
  art in Now Playing had faded below the threshold of perception. Dark mode
  keeps exactly the feel it had; light mode turns slower and stays dimmer,
  because the same motion reads as distracting on the paler card.
- The folded panel lights its button. The sidebar and Now Playing toggles now
  both carry the accent while their panel is folded away and stay neutral while
  it is open. The Now Playing toggle used to be lit the wrong way round and the
  sidebar toggle was never lit at all.

### Podcasts

- Episodes show their runtime before the download. The length only appeared
  once the file had been fetched, which is the wrong way round for deciding
  whether to fetch it.

### Android

- The visualizer keeps every sample it is handed. A clamp meant for the desktop
  decoder also capped the phone's visualizer input and discarded fresh
  low-frequency audio whenever the UI thread stalled. The desktop visualizer was
  never affected by this.

### Upgrading

- The first launch after this update runs the album-cover pass over the whole
  library once. This is deliberate: the fixes above cannot reach albums that
  were already recorded as having no cover, so that record is cleared. How long
  it takes scales with the size of your library and with the pacing the
  MusicBrainz and Cover Art Archive requests are held to.
- This update raises the library database format. An older Reprise build will
  refuse to open the library afterwards, so going back to a previous version is
  not possible without restoring a copy of the database made beforehand.

## [0.1.162] - 2026-09-09

### Appearance

- The light appearance gets its own edges. Every hairline, tint and elevation
  rung was authored as a literal white: right on the dark palettes, invisible on
  the light ones, which is why light read flat and left the accent to carry all
  the structure. Surfaces are separated by visible edges again, the cover bloom
  is no longer washed out, a search match stays readable on its own tinted
  background, and the seek waveform keeps its unplayed bars legible. The dark
  appearance is unchanged.

### Playback

- The visualizer sees every beat. Its bars were driven at the decoder's block
  rate — under ten updates a second on a typical FLAC, a fraction of the rate
  the engine is tuned for, with most of the audio never reaching the analysis at
  all. It read as fluid but late, and soft where the beat should land. The audio
  is now split into buffers of the size the visualizer was designed for.

### Packaging

- Source and AUR installs need `gst-plugins-bad`. The visualizer's new audio
  splitting comes from that plugin set, which moves from an optional to a
  required dependency. The Flatpak already carries it, so nothing changes there.

### Android

- The Now Playing swipe animates again. Titles sat left of centre at rest with
  their first letters clipped off the screen, and the settle after a swipe never
  rendered. The card now follows the gesture and eases into place.
- A cover no longer falls back to the generated note. When the full-size read
  came back empty, the panel replaced the real artwork it was already showing
  with a generated one; it now keeps the cover it already has.

## [0.1.157] - 2026-09-08

### Library

- Every album gets its own cover again. One embedded picture reused across many
  album tags made a band's whole discography show the same artwork; Reprise now
  notices a picture already seen under a different album and lets the automatic
  download step in instead of trusting the wrong one.

### Browsing

- Releases, Radio, Podcasts and Concerts share one filter grammar. The same
  chips, the same "+ Add filter" popover and the same sorting behave alike in
  every source list, and "+ Add filter" turns insensitive once no facet is left
  to add.

### Editing and deleting

- The window stays responsive while you edit or delete. The tag editor opens
  before its cover art has arrived, a delete batch uses one trash session
  instead of one connection per file, and the deleted rows leave the list before
  the sidebar and browse bar catch up.
- A tag save only touches what it changed. A metadata-only save re-renders the
  edited cells instead of rebuilding the list, and a save that patches the sort
  field moves the edited block and keeps it selected in the viewport instead of
  reloading every row.
- Up Next pays for the change only. Deleting a track updates the rows around it
  rather than the whole queue projection.

### Discovery

- The Updates popover no longer stops updating for good. A failed artist fetch
  is due again at the next check instead of counting as fresh, a check in which
  at least one artist succeeded counts as completed, failures reach the log, and
  the footer keeps pulsing while a check runs.

### Android

- Library reads leave the main thread, and the results keep up with you. The
  newest search answer wins instead of being overwritten by a slower earlier
  one, an artist you abandoned can no longer reopen itself over what you are
  doing now, and an error stays with the surface that produced it.

## [0.1.139] - 2026-09-04

### Playback

- Starting Reprise greets you with a random track from the library in the player
  bar, stopped — instead of the position you left behind. Nothing autoplays, and
  the restored queue stays exactly as it was until you press Play.

### Discovery

- Concerts refreshes again. A provider that fails no longer aborts the artists a
  working provider could have resolved, and the list is checked hourly rather
  than once a day.
- Bandsintown now needs an app id of your own. The identifier the app used to
  ship is rejected by the service, so an unconfigured Bandsintown is simply
  absent instead of failing every request.

### Device sync

- The copy uses the folder the phone already has. A folder that differs only in
  capitalisation is no longer created beside the resident one, the path the copy
  actually used comes back from the device, and stale entries heal once the
  phone has been scanned.
- A short device walk is no longer read as proof that a file is gone, so tracks
  already on the phone are not copied a second time.
- Sync stops paying a fixed cost three to four times per file and drops a second
  full walk of the device nobody needed.
- A sync that removes files from the phone says so, instead of showing a bare
  device path under a heading reading "Syncing".

### Android

- The Now Playing card keeps its own picture through a track change, instead of
  briefly wearing its neighbour's.
- A faulty track that is skipped says so on Android too — the notice used to be
  wiped by the replacement track milliseconds later.
- The artist-photo card leaves when photos are simply missing, instead of
  standing at "64 / 66" for the rest of the session.
- Every album and every artist page keeps its own scroll position. They used to
  share one saved place per kind of list.
- Searching the Artists tab answers with artists; an open album page no longer
  answers in their place.
- The queue keeps its filter to itself: search is no longer offered there.

## [0.1.126] - 2026-09-02

### Playback

- A queued track whose file has gone missing is skipped instead of stopping the
  queue, on every surface that plays.
- Clicking the stopped waveform sets where the next playback starts.
- The waveform keeps the frame it settles on after a seek, instead of briefly
  falling back to the one before it.
- Under Repeat One, restarting the same track begins at the beginning again
  rather than re-applying the mark the previous pass left.

### Library

- The Doctor scans the whole library again, not a partial scope.
- Moving tracks to the trash no longer holds the library's write lock while the
  files move, so the rest of the library keeps working during a trash run.

### Device sync

- Sync no longer deletes a file on the phone that it is about to copy straight
  back.
- A track added to a sync playlist while the sync runs keeps the copy already on
  the device.
- Sync keeps the file name the phone already uses instead of renaming the track
  on every run.
- A cleanup pass that meets one unreadable file finishes its walk instead of
  giving up on the rest.

### Android

- Now Playing's swipe carries the whole screen with it, and the play button and
  the top edge answer the gesture while it happens.
- Up Next reaches the tracks just before the current one, not only the ones
  ahead of it.
- A playback error names what actually failed instead of reporting a generic
  fault.
- The app asks before it fetches artist photos.
- Play counts are retried when the library database is busy instead of being
  dropped, and the library no longer blocks the first screen while it loads.

### Language

- Added a Spanish translation.

## [0.1.84] - 2026-08-27

### Android

- The navigation mark and the header count follow the swipe while it happens,
  instead of waiting for the gesture to come to rest.
- Swiping to the tab next door no longer lands on an empty list: it is filled
  while the screen is still, before anyone reaches it.
- Browse queries run off the main thread, and a load that was cancelled by
  navigating away no longer raises an error banner.

## [0.1.83] - 2026-08-27

### Playback and presentation

- Replaced the equalizer's ten sliders with ten named profiles.
- Made track sorting reachable from the keyboard, without a pointer.
- Steadied the library while it scrolls: the columns no longer shift as rows
  change, and the player bar centres the playing track in a single landing.
- Clearing the filter hands a running queue the whole library again, instead of
  waiting for the queue to run dry.
- The track table follows the music again, and source lists stay where you
  scrolled them.
- A library that stored a wrong row height clears it on the next launch.

### Discovery

- Added multi-selection, a row menu, and reversible hiding to new releases.
- Concert discovery no longer asks for a Bandsintown application id; builds
  carry their own.

### Podcasts and online sources

- The Podcasts and YouTube badges count the shows you follow rather than their
  unplayed episodes.
- Source artwork loads from a cached thumbnail instead of decoding the original
  every time it comes into view.

### Preferences

- The plugins page now reads as one master switch over the content beneath it,
  and every background job it starts is named.
- Each build offers one primary Last.fm setup path rather than several, and
  Flatpak builds carry their own Last.fm credentials.

### Android

- A queue row moves under the thumb instead of one tap per slot, and TalkBack
  gets the same move.
- The visualizer's bars follow playback time instead of updating four times a
  second.
- Reloading artist photos shows its progress.
- The Now Playing haze became a slower, theme-matched oil film that no longer
  flashes on every beat.

### Fixes

- Deleting a playlist clears it from the device page immediately, instead of
  leaving a stale row behind while the remaining playlists pile up under it.
  The playlist summary names its track count again.
- Filled buttons, the checked shuffle toggle, and disabled actions carry
  readable labels again.
- A toast always carries its message.
- The showroom lightbox fits and zooms on a phone.
- Refreshed the translation catalogues for the sort menu's new strings.

## [0.1.45] - 2026-08-21

### Desktop library and navigation

- Added editable track metadata, multi-selection actions, configurable columns,
  richer filtering and search, keyboard navigation, persistent places, and
  session restoration.
- Added album and artist artwork throughout the library, Now Playing, source
  views, concert listings, release discovery, and listening statistics.
- Added Library Doctor review and repair flows, missing-file recovery, import
  diagnostics, Rhythmbox import, device synchronization, and safer file
  writeback boundaries.

### Playback and presentation

- Reworked Now Playing, the typed mixed-item queue, playback history, gapless
  handoff, repeat and shuffle behavior, and failure reporting.
- Added synchronized lyrics, replay-gain and equalizer controls, waveform and
  spectral seeking, an audio-reactive visualizer, and experimental instrumental
  generation for supported native builds.
- Improved accessibility, responsive layouts, focus and selection restoration,
  reduced-motion behavior, and GNOME platform integration.

### Podcasts and online sources

- Added podcast subscriptions, downloads, playback progress, and queue support;
  YouTube channels and audio playback; and internet-radio discovery and
  favorites.
- Added concert discovery with ticket status and artist imagery, new-release
  discovery, artwork downloads, online lyrics, and explicit controls for every
  network-backed feature.

### Android

- Added the native Android library, search and artist surfaces, Media3 playback,
  queue and history, equalizer controls, artwork and artist portraits, and
  mobile library synchronization.
- Added a cover-driven, audio-reactive Now Playing scene with waveform and
  spectral seeking, visualizer choices, appearance settings, and Android 8.0+
  support.

### Tools, packaging, and reliability

- Added a headless CLI and capability-gated MCP server, plus a toolkit-neutral
  runtime and versioned client protocol for future frontend consolidation.
- Added the offline Flatpak manifest, AUR packaging, AppStream screenshots,
  stricter architecture and UX contracts, path-aware CI, and independent
  desktop and Android versioning.
- Hardened private-data handling, provider error redaction, network consent,
  database migrations, background job cancellation, and isolated automated
  verification.

## [0.1.1] - 2026-07-25

- Improved Now Playing panel sizing and playback-marker stability while
  sorting the library.

## [0.1.0] - 2026-07-12

- Initial release with local-library scanning, playback, queueing, playlists,
  search, sorting, ratings, and organization.
