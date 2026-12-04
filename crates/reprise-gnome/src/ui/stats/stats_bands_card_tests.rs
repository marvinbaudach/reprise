use super::*;

use std::time::Duration;

use reprise_core::library::stats_period::StatsPeriod;
use reprise_core::library::stats_snapshot::{self, StatsSnapshot};
use reprise_core::time::UTC as Utc;

use crate::ui::cover_loader::CoverLoader;
use crate::ui::stats::stats_artist_image::StatsArtistImage;

/// One 60 Hz frame. The frame's *own* work -- the CPU time GTK spends between
/// `before-paint` and `after-paint` for the click's frames -- has to fit in it.
/// The gap between two frame timestamps is deliberately not budgeted: it adds
/// the wait for the next tick, so one late tick on a loaded runner reads as
/// 33.334 ms with 0 ms of the card's work in it.
const MAX_CLICK_FRAME_WORK: Duration = Duration::from_micros(16_700);
const MAX_CLICK_TEARDOWN: Duration = Duration::from_millis(3);
const MAX_CLICK_REBUILD: Duration = Duration::from_millis(1);

#[derive(Clone, Copy, Debug)]
struct ClickMeasurement {
    /// Diagnostic only: see [`MAX_CLICK_FRAME_WORK`].
    longest_frame_gap: Duration,
    longest_frame_work: Duration,
    /// The click kept every continuation row it started with.
    rows_kept: bool,
    timing: ContinuationTiming,
}

#[derive(Clone, Copy)]
enum ClickControl {
    Reveal,
    SortWhileCollapsed,
}

/// The continuation continues the ranking: five surfaces on screen, fifteen
/// more behind the button, no rank shown twice.
#[test]
fn stats_23_the_continuation_starts_at_rank_six() {
    assert_eq!(RUNNER_UP_COUNT, 4);
    assert_eq!(ARTIST_ROW_EXTRA, 15);
    assert_eq!(first_continuation_rank(), 6);
}

/// The button is offered only when it would open onto something.
#[test]
fn stats_23_the_expander_is_offered_only_past_the_five_on_screen() {
    assert!(!has_continuation(5));
    assert!(has_continuation(6));
    assert!(has_continuation(150));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_the_toggle_reorders_the_whole_row() {
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_full_ranking_snapshot();

    card.set_data(&snapshot);
    card.reveal_button.emit_clicked();
    let by_time = (
        card.leader_label(),
        card.runner_up_labels()[0].clone(),
        card.continuation_labels()[0].clone(),
        card.leader_summary(),
    );
    card.sort_toggle.set_active_name(Some("plays"));
    let by_plays = (
        card.leader_label(),
        card.runner_up_labels()[0].clone(),
        card.continuation_labels()[0].clone(),
        card.leader_summary(),
    );

    assert_eq!(
        by_time,
        (
            "Marathon".to_string(),
            "Mid".to_string(),
            "Other Six".to_string(),
            "2 plays · 20 min · 30% of your artist listening".to_string(),
        )
    );
    assert_eq!(
        by_plays,
        (
            "Sprinter".to_string(),
            "Play Runner".to_string(),
            "Other Five".to_string(),
            "10 plays · 10 min · 15% of your artist listening".to_string(),
        )
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_show_more_reveals_the_continuation_rows() {
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_snapshot_with(9);

    card.set_data(&snapshot);
    assert!(!card.revealer.reveals_child());
    assert_eq!(card.reveal_button.label().unwrap(), "Show more top artists");

    card.reveal_button.emit_clicked();

    assert!(card.revealer.reveals_child());
    assert_eq!(card.reveal_button.label().unwrap(), "Hide more top artists");
    assert_eq!(card.continuation_rows(), 4, "ranks 6 to 9");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_collapsing_hides_the_continuation_after_the_transition() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_snapshot_with(20);
    // A token, not a literal: check-motion-tokens.sh reads this file as
    // production source, because it is pulled in by `#[path]` rather than
    // wrapped in an inline `#[cfg(test)] mod`. MICRO_MS is the shortest one the
    // motion module offers, and the test waits on `child-revealed` anyway.
    card.revealer
        .set_transition_duration(crate::ui::motion::MICRO_MS);
    card.set_data(&snapshot);

    let window = gtk4::Window::builder()
        .default_width(900)
        .default_height(900)
        .child(card.widget())
        .build();
    window.present();

    card.reveal_button.emit_clicked();
    wait_for_child_revealed(&card.revealer, true);
    assert!(card.revealer.is_visible());

    card.reveal_button.emit_clicked();
    wait_for_child_revealed(&card.revealer, false);
    assert!(
        !card.revealer.is_visible(),
        "collapsed continuation remained in the widget and accessibility trees"
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_a_sorted_continuation_row_opens_its_displayed_artist() {
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_full_ranking_snapshot();
    let opened = Rc::new(RefCell::new(Vec::new()));
    card.set_on_open_artist({
        let opened = opened.clone();
        move |artist| opened.borrow_mut().push(artist)
    });

    card.set_data(&snapshot);
    card.sort_toggle.set_active_name(Some("plays"));
    card.reveal_button.emit_clicked();
    assert_eq!(card.state.rows.borrow()[0].artist_label(), "Other Five");
    card.state.rows.borrow()[0].open_button.emit_clicked();

    assert_eq!(&*opened.borrow(), &["Other Five"]);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_a_continuation_row_retains_the_unification_hint() {
    gtk4::init().unwrap();
    let (card, mut snapshot) = card_and_snapshot_with(6);
    let artist = snapshot
        .top_artists
        .iter_mut()
        .find(|artist| artist.group.label == "Artist 06")
        .unwrap();
    artist.group.variant_count = 2;
    let unified = Rc::new(RefCell::new(Vec::new()));
    card.set_on_unify({
        let unified = unified.clone();
        move |key| unified.borrow_mut().push(key)
    });

    card.set_data(&snapshot);
    card.reveal_button.emit_clicked();
    let rows = card.state.rows.borrow();
    assert!(rows[0].unify_button.is_visible());
    assert_eq!(
        rows[0].unify_button.tooltip_text().as_deref(),
        Some("2 spellings merged — unify them in the tag editor?")
    );
    assert!(gtk4::test_accessible_has_property(
        &rows[0].unify_button,
        gtk4::AccessibleProperty::Label
    ));
    rows[0].unify_button.emit_clicked();

    assert_eq!(&*unified.borrow(), &["name:artist 06"]);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_continuation_controls_use_shared_states_and_accessibility() {
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_snapshot_with(6);

    card.set_data(&snapshot);
    card.reveal_button.emit_clicked();

    assert!(card.state.rows.borrow()[0]
        .open_button
        .has_css_class(crate::ui::style::buttons::TERTIARY_CLASS));
    assert!(gtk4::test_accessible_has_state(
        &card.reveal_button,
        gtk4::AccessibleState::Expanded
    ));
    assert!(gtk4::test_accessible_has_relation(
        &card.reveal_button,
        gtk4::AccessibleRelation::Controls
    ));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_continuation_bar_matches_the_song_ranking_geometry() {
    gtk4::init().unwrap();
    let (card, snapshot) = card_and_snapshot_with(6);

    card.set_data(&snapshot);
    card.reveal_button.emit_clicked();
    let rows = card.state.rows.borrow();

    assert_eq!(rows[0].bar.height_request(), 8);
    assert_eq!(rows[0].bar.valign(), gtk4::Align::Center);
}

/// STATS-23: expanding and collapsing the artist continuation must leave the
/// frame clock enough room to paint at 60 Hz, even for a 151-artist snapshot.
/// The oracle is the card's own work -- the rows survive the click and the
/// click's frames fit in one 60 Hz interval -- not the gap between frame
/// timestamps, which a starved runner stretches without any work of ours.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_hiding_more_top_artists_does_not_stall_the_frame_clock() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();

    let expand = measure_click(false, ClickControl::Reveal);
    let collapse = measure_click(true, ClickControl::Reveal);
    println!(
        "STATS-23 control: expand work={:.3} ms (gap {:.3} ms), teardown={:.3} ms, rebuild={:.3} ms, rows={}; collapse work={:.3} ms (gap {:.3} ms), teardown={:.3} ms, rebuild={:.3} ms, rows={}",
        millis(expand.longest_frame_work),
        millis(expand.longest_frame_gap),
        millis(expand.timing.teardown),
        millis(expand.timing.rebuild),
        expand.timing.row_count,
        millis(collapse.longest_frame_work),
        millis(collapse.longest_frame_gap),
        millis(collapse.timing.teardown),
        millis(collapse.timing.rebuild),
        collapse.timing.row_count,
    );

    assert_eq!(expand.timing.row_count, ARTIST_ROW_EXTRA);
    assert!(expand.rows_kept, "expanding rebuilt the continuation rows");
    assert!(
        collapse.rows_kept,
        "collapsing rebuilt the continuation rows"
    );
    assert!(
        expand.longest_frame_work <= MAX_CLICK_FRAME_WORK,
        "expanding spent {:.3} ms in one frame (teardown {:.3} ms, rebuild {:.3} ms, {} rows)",
        millis(expand.longest_frame_work),
        millis(expand.timing.teardown),
        millis(expand.timing.rebuild),
        expand.timing.row_count,
    );
    assert!(
        collapse.longest_frame_work <= MAX_CLICK_FRAME_WORK,
        "collapsing spent {:.3} ms in one frame (teardown {:.3} ms, rebuild {:.3} ms)",
        millis(collapse.longest_frame_work),
        millis(collapse.timing.teardown),
        millis(collapse.timing.rebuild),
    );
    for (direction, measurement) in [("expanding", expand), ("collapsing", collapse)] {
        assert!(
            measurement.timing.teardown <= MAX_CLICK_TEARDOWN,
            "{direction} spent {:.3} ms tearing down continuation rows",
            millis(measurement.timing.teardown),
        );
        assert!(
            measurement.timing.rebuild <= MAX_CLICK_REBUILD,
            "{direction} spent {:.3} ms rebuilding continuation rows",
            millis(measurement.timing.rebuild),
        );
    }
}

/// STATS-23: changing the artist sort while the continuation is collapsed must
/// not rebuild the hidden continuation in the sort-toggle click.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_23_sorting_collapsed_top_artists_does_not_stall_the_frame_clock() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();

    let sort = measure_click(false, ClickControl::SortWhileCollapsed);
    println!(
        "STATS-23 collapsed-sort control: work={:.3} ms (gap {:.3} ms), teardown={:.3} ms, rebuild={:.3} ms, rows={}",
        millis(sort.longest_frame_work),
        millis(sort.longest_frame_gap),
        millis(sort.timing.teardown),
        millis(sort.timing.rebuild),
        sort.timing.row_count,
    );

    assert_eq!(sort.timing.row_count, ARTIST_ROW_EXTRA);
    assert!(
        sort.rows_kept,
        "sorting while collapsed rebuilt the hidden rows"
    );
    assert!(
        sort.longest_frame_work <= MAX_CLICK_FRAME_WORK,
        "sorting while collapsed spent {:.3} ms in one frame (teardown {:.3} ms, rebuild {:.3} ms, {} rows)",
        millis(sort.longest_frame_work),
        millis(sort.timing.teardown),
        millis(sort.timing.rebuild),
        sort.timing.row_count,
    );
    assert!(
        sort.timing.teardown <= MAX_CLICK_TEARDOWN,
        "sorting while collapsed spent {:.3} ms tearing down continuation rows",
        millis(sort.timing.teardown),
    );
    assert!(
        sort.timing.rebuild <= MAX_CLICK_REBUILD,
        "sorting while collapsed spent {:.3} ms rebuilding continuation rows",
        millis(sort.timing.rebuild),
    );
}

fn measure_click(start_expanded: bool, control: ClickControl) -> ClickMeasurement {
    let (card, snapshot) = card_and_snapshot_with(151);
    assert_eq!(snapshot.top_artists.len(), 151);
    card.set_data(&snapshot);
    if start_expanded {
        card.reveal_button.emit_clicked();
        assert_eq!(card.continuation_rows(), ARTIST_ROW_EXTRA);
    }
    let rows_before = card.state.rows.borrow().clone();

    let window = gtk4::Window::builder()
        .default_width(900)
        .default_height(900)
        .child(card.widget())
        .build();
    window.present();

    let longest_frame_gap = Rc::new(Cell::new(Duration::ZERO));
    let longest_frame_work = Rc::new(Cell::new(Duration::ZERO));
    let last_frame = Rc::new(Cell::new(None::<i64>));
    let frames = Rc::new(Cell::new(0_u8));
    let clicked = Rc::new(Cell::new(false));
    let post_click_frames = Rc::new(Cell::new(0_u8));
    let main_loop = gtk4::glib::MainLoop::new(None, false);
    let tick_loop = main_loop.clone();
    let click: Rc<dyn Fn()> = match control {
        ClickControl::Reveal => {
            let button = card.reveal_button.clone();
            Rc::new(move || button.emit_clicked())
        }
        ClickControl::SortWhileCollapsed => {
            assert!(!card.revealer.reveals_child());
            let toggle = card.sort_toggle.clone();
            Rc::new(move || toggle.set_active_name(Some("plays")))
        }
    };
    let tick_longest = longest_frame_gap.clone();
    let tick_frame_work = longest_frame_work.clone();
    let tick_last = last_frame.clone();
    let tick_frames = frames.clone();
    let tick_clicked = clicked.clone();
    let tick_watching_work = Rc::new(Cell::new(false));
    let tick_post_click_frames = post_click_frames.clone();
    window.add_tick_callback(move |_, frame_clock| {
        if !tick_watching_work.replace(true) {
            watch_frame_work(frame_clock, &tick_clicked, &tick_frame_work);
        }
        // GTK's presentation-frame timestamp records whether a frame was
        // missed, but a missed frame on a starved runner looks the same as one
        // the card caused. The gap is printed for the control line and never
        // asserted; the card's own work is timed by `watch_frame_work`.
        let now = frame_clock.frame_time();
        if tick_clicked.get() {
            if let Some(last) = tick_last.get() {
                let gap = Duration::from_micros(u64::try_from(now - last).unwrap_or(u64::MAX));
                tick_longest.set(tick_longest.get().max(gap));
            }
            tick_post_click_frames.set(tick_post_click_frames.get() + 1);
            if tick_post_click_frames.get() == 4 {
                tick_loop.quit();
                return gtk4::glib::ControlFlow::Break;
            }
        } else if tick_frames.get() == 4 {
            tick_clicked.set(true);
            click();
        } else {
            tick_frames.set(tick_frames.get() + 1);
        }
        tick_last.set(Some(now));
        gtk4::glib::ControlFlow::Continue
    });

    let timed_out = Rc::new(Cell::new(false));
    let timeout_loop = main_loop.clone();
    let timeout_flag = timed_out.clone();
    let timeout = gtk4::glib::timeout_add_local_once(Duration::from_secs(3), move || {
        timeout_flag.set(true);
        timeout_loop.quit();
    });
    main_loop.run();
    if !timed_out.get() {
        timeout.remove();
    }
    assert!(
        !timed_out.get(),
        "timed out waiting for click-adjacent frames"
    );

    let timing = card.continuation_timing();
    window.close();
    let rows_after = card.state.rows.borrow();
    let rows_kept = rows_before.len() == rows_after.len()
        && rows_before
            .iter()
            .zip(rows_after.iter())
            .all(|(before, after)| Rc::ptr_eq(before, after));
    drop(rows_after);
    ClickMeasurement {
        longest_frame_gap: longest_frame_gap.get(),
        longest_frame_work: longest_frame_work.get(),
        rows_kept,
        timing,
    }
}

/// Times each frame's own processing, from `before-paint` to `after-paint`, and
/// keeps the longest one produced after the click. The click runs inside a tick
/// callback, so its handler and the layout and paint it causes all land here.
///
/// The span is measured in main-thread CPU time, so a runner that preempts the
/// thread mid-frame does not charge the card for the wait. That is also the
/// limit of the oracle: it counts computation (rows, layout, paint), not a
/// blocking call.
fn watch_frame_work(
    frame_clock: &gtk4::gdk::FrameClock,
    clicked: &Rc<Cell<bool>>,
    longest: &Rc<Cell<Duration>>,
) {
    let started = Rc::new(Cell::new(None::<Duration>));
    frame_clock.connect_before_paint({
        let started = started.clone();
        move |_| started.set(Some(thread_cpu_time()))
    });
    frame_clock.connect_after_paint({
        let clicked = clicked.clone();
        let longest = longest.clone();
        move |_| {
            let (true, Some(start)) = (clicked.get(), started.take()) else {
                return;
            };
            longest.set(longest.get().max(thread_cpu_time().saturating_sub(start)));
        }
    });
}

/// CPU time the calling thread has spent on a core.
fn thread_cpu_time() -> Duration {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    Duration::new(
        u64::try_from(time.tv_sec).unwrap_or_default(),
        u32::try_from(time.tv_nsec).unwrap_or_default(),
    )
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn wait_for_child_revealed(revealer: &gtk4::Revealer, expected: bool) {
    if revealer.is_child_revealed() == expected {
        return;
    }

    let main_loop = gtk4::glib::MainLoop::new(None, false);
    let notify_loop = main_loop.clone();
    let handler = revealer.connect_child_revealed_notify(move |revealer| {
        if revealer.is_child_revealed() == expected {
            notify_loop.quit();
        }
    });
    let timed_out = Rc::new(Cell::new(false));
    let timeout_loop = main_loop.clone();
    let timeout_flag = timed_out.clone();
    let timeout = gtk4::glib::timeout_add_local_once(Duration::from_secs(3), move || {
        timeout_flag.set(true);
        timeout_loop.quit();
    });

    main_loop.run();
    revealer.disconnect(handler);
    if !timed_out.get() {
        timeout.remove();
    }
    assert!(
        !timed_out.get(),
        "timed out waiting for child-revealed={expected}"
    );
}

fn card_and_full_ranking_snapshot() -> (StatsBandsCard, StatsSnapshot) {
    let conn = crate::test_db::open().unwrap();
    insert_artists(
        &conn,
        &[
            (1, "Sprinter".to_string(), 60_000, 10),
            (2, "Play Runner".to_string(), 50_000, 9),
            (3, "Mid".to_string(), 80_000, 8),
            (4, "Other Seven".to_string(), 70_000, 7),
            (5, "Other Six".to_string(), 60_000, 6),
            (6, "Other Five".to_string(), 60_000, 5),
            (7, "Marathon".to_string(), 600_000, 2),
        ],
    );
    snapshot_card(&conn)
}

fn card_and_snapshot_with(artists: i64) -> (StatsBandsCard, StatsSnapshot) {
    let conn = crate::test_db::open().unwrap();
    let ranking = (1..=artists)
        .map(|id| {
            (
                id,
                format!("Artist {id:02}"),
                60_000,
                usize::try_from(artists - id + 1).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    insert_artists(&conn, &ranking);
    snapshot_card(&conn)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn stats_24_card_titles_wrap_before_they_cut() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let conn = crate::test_db::open().unwrap();
    let artists = [
        (
            1,
            "The Exceptionally Long Symphonic Collective From Northern Skies And Distant Shores",
        ),
        (
            2,
            "An Impossibly Elaborate Ensemble Name That Must Use Its Second Line Before Cutting",
        ),
        (
            3,
            "The Orchestra With A Deliberately Long Name For Narrow Statistics Cards",
        ),
        (
            4,
            "Another Very Long Artist Name That Cannot Fit On One Short Tile Line",
        ),
        (
            5,
            "The Fifth Expansive Artist Name Used To Exercise Real Pango Layout",
        ),
    ]
    .map(|(id, artist)| {
        (
            id,
            artist.to_string(),
            60_000,
            usize::try_from(6 - id).unwrap(),
        )
    });
    insert_artists(&conn, &artists);
    let (card, snapshot) = snapshot_card(&conn);
    card.set_data(&snapshot);
    let window = gtk4::Window::builder()
        .default_width(820)
        .default_height(500)
        .child(card.widget())
        .build();
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}

    let scroller = descendants(card.widget().upcast_ref())
        .into_iter()
        .find_map(|widget| widget.downcast::<gtk4::ScrolledWindow>().ok())
        .expect("the top-artist card row scrolls below 900 px");
    let row = descendants(scroller.upcast_ref())
        .into_iter()
        .find(|widget| widget.has_css_class("stats-bands-row"))
        .expect("the scroller owns the card row");
    assert!(
        row.width() > scroller.width(),
        "the allocated card row must keep its 900 px width inside the narrow viewport"
    );
    assert!(scroller.hadjustment().upper() > scroller.hadjustment().page_size());
    let titles = descendants(card.widget().upcast_ref())
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk4::Label>().ok())
        .filter(|label| {
            label.has_css_class("stats-band-name") || label.has_css_class("stats-band-tile-name")
        })
        .collect::<Vec<_>>();
    assert_eq!(titles.len(), 5);
    for title in titles {
        assert_eq!(title.layout().line_count(), 2);
        assert!(title.layout().is_ellipsized());
        assert!(title.wraps());
        assert_eq!(title.lines(), 2);
        assert_eq!(title.ellipsize(), gtk4::pango::EllipsizeMode::End);
    }
    window.close();
}

fn descendants(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.push(widget.clone());
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

/// The whole fixture goes through one connection and one transaction: opening a
/// fresh connection per `listen_events` row made the 151-artist ranking cost
/// ~85 s of the test's run time.
fn insert_artists(conn: &reprise_core::db::Db, artists: &[(i64, String, i64, usize)]) {
    let fixture_conn = crate::test_db::connection(conn);
    let tx = fixture_conn.unchecked_transaction().unwrap();
    {
        let mut insert_track = tx
            .prepare(
                "INSERT INTO tracks \
                 (id, path, title, artist, album, album_artist, genre, duration_ms, added_at) \
                 VALUES (?1, ?2, 'Track', ?3, ?4, '', 'Rock', ?5, 0)",
            )
            .unwrap();
        let mut insert_play = tx
            .prepare(
                "INSERT INTO listen_events (track_id, played_at, ms_played) \
                 VALUES (?1, ?2, ?3)",
            )
            .unwrap();
        for (id, artist, duration_ms, plays) in artists {
            insert_track
                .execute(rusqlite::params![
                    id,
                    format!("/music/{id}.flac"),
                    artist,
                    format!("Album {id}"),
                    duration_ms,
                ])
                .unwrap();
            for play in 0..*plays {
                insert_play
                    .execute(rusqlite::params![
                        id,
                        1_000 + i64::try_from(play).unwrap(),
                        duration_ms
                    ])
                    .unwrap();
            }
        }
    }
    tx.commit().unwrap();
}

fn snapshot_card(conn: &reprise_core::db::Db) -> (StatsBandsCard, StatsSnapshot) {
    let snapshot = stats_snapshot::compute(conn, StatsPeriod::AllTime, 10_000, &Utc).unwrap();
    let loader = CoverLoader::new(crate::ui::cover_download_worker::setup_for_test());
    let image = StatsArtistImage::for_test(loader, |_| None);
    (StatsBandsCard::new(image), snapshot)
}
