# Reprise

Reprise is a GTK4/libadwaita music player written in Rust, for people who manage a real library. If you use
Rhythmbox, it imports your library with play counts, ratings and playlists.

<p align="center">
  <img src="showroom/public/media/showroom/gnome-visualizer.webp" width="77%" alt="Reprise on GNOME playing Copper Hours by Dahlia Reyes, with the full sidebar, the music library and a song visualization beside it." />
  <img src="showroom/public/media/showroom/android-visualizer.webp" width="20%" alt="Reprise on Android showing the audio-reactive Now Playing scene." />
</p>

**[Explore the interactive showcase](https://marvinbaudach.github.io/reprise/)**
— what the app does on GNOME and Android, how to install it, and how to help.

## Downloads

- [Install from the Reprise Flatpak repository](https://marvinbaudach.github.io/reprise-flatpak/reprise.flatpakref) — recommended; updates arrive through GNOME Software or `flatpak update`
- [GNOME desktop](https://github.com/marvinbaudach/reprise/releases/latest) — Flatpak bundle, without automatic updates
- [Android](https://github.com/marvinbaudach/reprise/releases/latest) — universal APK

```sh
flatpak install --user https://marvinbaudach.github.io/reprise-flatpak/reprise.flatpakref
flatpak install --user flathub org.gnome.Platform//50
flatpak install --user ./Reprise-<desktop-version>.flatpak
adb install -r ./Reprise-Android-<android-version>.apk
```

The desktop and Android version numbers are independent and are stated on the
release page.

## Coming from Rhythmbox?

Reprise can import your ratings, play counts and last played times, date added, and playlists from your Rhythmbox library; automatic playlists, podcasts and radio stations are skipped. The import is offered on first run and is available later in Preferences.
It leaves Rhythmbox and your audio files unchanged and can be undone right after it finishes. A [Rhythmbox import report](https://github.com/marvinbaudach/reprise/issues/new?template=rhythmbox_import.yml) tells us what came over and what did not.

The Flatpak can access your XDG music directory. If your music is stored
elsewhere, grant access to its directory before importing:

```sh
flatpak override --user --filesystem=<dir> io.github.marvinbaudach.Reprise
```

## Why Reprise

- **A library you can shape:** sortable columns, search, playlists, metadata
  editing, and listening history, backed by a local database.
- **One project across desktop and phone:** a native GTK4/libadwaita GNOME app,
  an Android app, and desktop-to-device synchronization.
- **Tools for a large collection:** Library Doctor reviews missing or incorrect
  tags, and the library has been measured with 100,000 tracks.

These describe Reprise's current features; they are not claims that Rhythmbox
lacks comparable functionality.

## Known limitations

- The Flatpak is available for x86_64 only.
- Stem separation is not available in the Flatpak.
- This is an early test release.

## Architecture

![Reprise architecture: GNOME, Android, and the CLI share a portable Rust core; Linux adapters implement its contracts and automated checks enforce the core boundary.](docs/assets/reprise-architecture.svg)

- `reprise-core` owns library rules, queries, scanning, playlists, settings, and
  platform contracts — never GTK, GStreamer, or D-Bus.
- `reprise-platform-linux` implements GStreamer, MPRIS, MTP, and Trash.
- `reprise-gnome` owns native GTK4/libadwaita presentation and interaction.

Android reaches the shared core through a narrow UniFFI boundary; `reprise-cli`
is the one headless interface, for scripts and AI agents alike. It replaces the
former MCP server ([ADR 004](docs/adr/004-cli-replaces-mcp.md)).
`scripts/check-architecture.sh` enforces the dependency boundaries.

## Engineering contracts

Every active [UX rule](docs/ux-rules.md) has a rule-named test. Async rows use
generation tokens; network features are opt-in; checks use isolated profiles.
Methods and evidence live in [TESTING.md](TESTING.md) and the
[engineering showcase](docs/showcase.md).

## Contributing

**Pick your entry point:** domain work in `reprise-core`; GTK interaction in
`reprise-gnome`; desktop and device adapters in `reprise-platform-linux`.
Read [CONTRIBUTING.md](CONTRIBUTING.md), then follow [AGENTS.md](AGENTS.md).
Changes start with a failing test and land through a squashed PR into `dev`.

## Build and run

Requires Rust 1.96+, Meson, Ninja, GTK 4.22+, libadwaita 1.9+, SQLite, gettext,
GStreamer Good Plug-ins, and GVfs MTP support.

```sh
cargo build --locked --workspace
cargo run --locked -p reprise-gnome
cargo test --locked --workspace

meson setup _build --prefix="$HOME/.local" -Dprofile=release
meson compile -C _build
meson install -C _build
```

See [flatpak/README.md](flatpak/README.md) for Flatpak packaging. Build the
command-line tool with `cargo build --locked -p reprise-cli`; add
`--features mpris` to include desktop playback controls.

## Verification

```sh
cargo fmt --check
cargo clippy --locked --all-targets --workspace -- -D warnings
cargo test --locked --workspace
scripts/check-architecture.sh
scripts/check-ux-traceability.sh
MERGE_READINESS_BASE_REF=origin/dev scripts/check-merge-readiness.sh --no-fetch
```

The merge gate also covers Rustdoc, audit, isolated GTK display, accessibility,
and input checks. Release candidates run `scripts/check-release.sh`.

## Documentation

- [CONTRIBUTING.md](CONTRIBUTING.md) — onboarding and pull requests
- [AGENTS.md](AGENTS.md) — workflow and safety boundaries
- [TESTING.md](TESTING.md) — test layers and evidence limits
- [docs/ux-rules.md](docs/ux-rules.md) — interaction contract
- [docs/showcase.md](docs/showcase.md) — deeper engineering evidence
- [RELEASING.md](RELEASING.md) — release checklist

## License

Reprise is **GPL-3.0-or-later**. See [LICENSE](LICENSE) and [LICENSING.md](LICENSING.md).

## How this project is built

Reprise is built with AI assistance, which helps with research, implementation
and drafting. I set the product direction, review every change and remain
responsible for the result. Public automated checks cover architecture, UX
contracts, accessibility, source quality and tests; [TESTING.md](TESTING.md)
explains what they can and cannot prove.
