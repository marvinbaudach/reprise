use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use super::*;

const CHANNEL_URL: &str = "https://www.youtube.com/@synthetic";

fn label_texts(widget: &gtk4::Widget, texts: &mut Vec<String>) {
    if let Some(label) = widget.downcast_ref::<gtk4::Label>() {
        texts.push(label.text().to_string());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        label_texts(&current, texts);
        child = current.next_sibling();
    }
}

/// Runs the URL preview against a fake yt-dlp that answers with `listing`,
/// and returns every label of the preview row.
fn preview_labels(listing: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("yt-dlp");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat <<'JSON'\n{listing}\nJSON\n"),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    reprise_core::library::settings::set_setting(
        &conn,
        podcasts::config::YTDLP_PATH_KEY,
        script.to_str().unwrap(),
    )
    .unwrap();
    let status = gtk4::Label::new(None);
    let results = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let generation = Rc::new(Cell::new(Generation::default()));
    let on_added: OnAdded = Rc::new(|_, _| {});

    preview(
        generation.get(),
        PodcastKind::Youtube,
        CHANNEL_URL,
        &generation,
        ResultSurface {
            status: &status,
            results: &results,
        },
        &conn,
        &on_added,
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while results.first_child().is_none() && status.text().is_empty() && Instant::now() < deadline {
        gtk4::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(5));
    }

    let mut texts = Vec::new();
    label_texts(results.upcast_ref(), &mut texts);
    assert!(!texts.is_empty(), "no preview; status: {}", status.text());
    texts
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn src_5_channel_preview_carries_the_name_the_added_source_will_get() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    libadwaita::init().unwrap();
    let entries = r#""entries":[{"id":"abc123","title":"First video"}]"#;

    // Without a channel name, yt-dlp's title is the channel's name.
    let title_only = preview_labels(&format!(r#"{{"title":"Title Channel",{entries}}}"#));
    assert!(
        title_only.iter().any(|text| text == "Title Channel"),
        "{title_only:?}"
    );
    assert!(!title_only.iter().any(|text| text == CHANNEL_URL));

    // The channel name wins over the title.
    let both = preview_labels(&format!(
        r#"{{"title":"Title Channel","channel":"Named Channel",{entries}}}"#
    ));
    assert!(both.iter().any(|text| text == "Named Channel"), "{both:?}");

    // With neither, or a blank title, the URL stays the last resort.
    for listing in [
        format!("{{{entries}}}"),
        format!(r#"{{"title":"   ",{entries}}}"#),
    ] {
        let unnamed = preview_labels(&listing);
        assert!(
            unnamed.iter().any(|text| text == CHANNEL_URL),
            "{unnamed:?}"
        );
    }
}
