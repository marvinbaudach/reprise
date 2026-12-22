//! Die toolkit-freie Präsentationsschicht von Reprise.
//!
//! Diese Crate hält alles, was zwischen Kern und Oberfläche steht und kein
//! Toolkit braucht: ViewModels, Formatierung, Filterung, Sortierung,
//! Zustandsmaschinen, Navigationshistorie und übersetzbare Texte. Die
//! GTK-, Compose- und Web-Oberflächen konsumieren dieselben Werte, damit
//! diese Logik genau einmal existiert.
//!
//! Verbindliche Grenze: hier darf niemals `gtk4`, `libadwaita`, `glib`,
//! `gstreamer` oder `zbus` hineinlinken. `scripts/check-architecture.sh`
//! erzwingt das mechanisch.
//!
//! Die Crate ist nicht mehr leer: Spaltenmodell, Queue-Komposition,
//! Browse-Zustand, Playlists, Lyrics, Suchchips und die spektrale Färbung
//! wohnen bereits hier. Was hier fehlt, steht meist noch in
//! `crates/reprise-gnome/src/ui` und ist damit für Android unerreichbar —
//! toolkitfreie Präsentationslogik gehört hierher, bevor ein zweites Frontend
//! sie von Hand nachbaut.

// Production code must not panic on bad input or broken invariants: every
// fallible step returns an error instead. A genuine, documented invariant is
// suppressed at its site with `#[expect(clippy::<lint>, reason = "…")]`, and
// scripts/check-crate-layers.sh counts those suppressions against a budget.
// Test builds are exempt; test doubles legitimately use unreachable!/expect.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

pub mod analysis_progress;
pub mod browse;
pub mod colour;
pub mod column_widths;
pub mod columns;
pub mod device_sync;
pub mod filter_chip;
pub mod ground_tint;
pub mod lyrics;
pub mod playlists;
pub mod queue;
pub mod quick_open;
pub mod search_chip;
pub mod search_scope;
pub mod shadow_tone;
pub mod sleep_timer;
pub mod smart_playlist;
pub mod spectral_colour;
pub mod strings;
pub mod waveform;

// The template table of `reprise-core` is keyed by `file!()` as written from
// the workspace root. A build that changes the form would turn every message of
// this crate into `…` in the report, so the form is pinned.
#[cfg(test)]
mod log_path_canary {
    #[test]
    fn a_call_sites_file_has_the_template_tables_path_form() {
        assert_eq!(file!(), "crates/reprise-view/src/lib.rs");
    }
}
