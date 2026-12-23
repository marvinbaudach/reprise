//! Proves the watchdog's restart stands down when the start it looked at is no
//! longer the one it would replace.
//!
//! A look takes the playbin lock only to observe, so between the look and the
//! restart a `play`, a `stop` or a gapless step can land. The restart checks
//! again under the lock, and these tests put each of those in that gap by
//! wrapping the player's restart callback: the wrapper does what the other
//! thread would, then calls the real restart.
//!
//! Two guards stand behind each other for a superseded stream — the look's
//! `same_stream` and the restart's own check — so each has a test that only it
//! can satisfy: the look's by a counting wrapper that must never be called, the
//! restart's by a wrapper that supersedes the stream after the look.

use std::sync::atomic::{AtomicBool, AtomicUsize};

use super::segment_support::write_regions_wav;
use super::start_watchdog_tests::{
    current_playbin, errors, hang_starts, harness_with_deadline, local_track, state_of, PATIENCE,
    QUIET_FOR, ROOMY_DEADLINE, TEST_DEADLINE,
};
use super::*;
use crate::player::pipeline_swap::test_seam;

/// A deadline no start that merely runs slowly reaches, for a watch that is not
/// the one under test.
const UNHURRIED_DEADLINE: Duration = Duration::from_secs(8);
/// How often a scenario is made again when its start hung for real.
const REAL_HANG_RETRIES: usize = 5;

/// Runs `scenario` until it ran on the hang the test put in, not on a real one.
///
/// A start on a loaded machine really does hang in READY now and then, before
/// it ever reaches the probe that makes the injected hang. These tests stand
/// the watch down on purpose, so nothing begins such a start over, and they
/// would wait out their patience and fail on a hang they did not make. A
/// scenario returns `false`, before it acts on anything, when it has positive
/// evidence that this happened, and it is made again on a fresh player; every
/// other outcome is the scenario's own checks, which panic as usual. A guard
/// that is gone fails them on every attempt.
pub(super) fn on_the_injected_hang(scenario: impl Fn() -> bool) {
    for attempt in 1..=REAL_HANG_RETRIES {
        if scenario() {
            return;
        }
        eprintln!(
            "a start hung for real before the injected hang on attempt {attempt}; trying again"
        );
    }
    panic!("the scenario never ran on the injected hang in {REAL_HANG_RETRIES} attempts");
}

/// Replaces the player's restart with one that runs `before` first and then the
/// real one. Returns how many times it was called.
pub(super) fn restart_after(
    player: &mut Player,
    before: impl Fn() + Send + Sync + 'static,
) -> Arc<AtomicUsize> {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let real = player.start_watchdog.restart.clone();
    player.start_watchdog.restart = Arc::new(move |request| {
        counted.fetch_add(1, Ordering::SeqCst);
        before();
        real(request)
    });
    calls
}

/// What a gapless step or a crossfade promotion does to the stream: replaces it
/// without a `disarm` in its path, so only the generation tells the watch.
#[test]
fn a_hung_start_whose_stream_was_replaced_is_not_even_asked_to_restart() {
    on_the_injected_hang(|| {
        let mut harness = harness_with_deadline(ROOMY_DEADLINE);
        let dir = tempfile::tempdir().unwrap();
        let path = local_track(&dir);
        let reached = hang_starts(&harness.player, usize::MAX);
        let calls = restart_after(&mut harness.player, || {});
        harness.player.play(item(&path)).unwrap();
        // Replaced before the main context is pumped at all, so no look can
        // have run yet: a start slow to reach the probe on a loaded machine has
        // not been asked about before the stream is replaced. The look that
        // follows finds the start hung, and for as long as the deadline, and
        // must still not ask.
        harness
            .player
            .stream_generation
            .fetch_add(1, Ordering::SeqCst);
        // The control arm: the replaced start really is the hang the look would
        // have started over.
        harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
        if reached.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let events = harness.pump_for(QUIET_FOR);

        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "the look must stand down on a replaced stream"
        );
        assert_eq!(harness.player.start_watchdog.restarts(), 0);
        assert_eq!(reached.load(Ordering::SeqCst), 1);
        assert_eq!(errors(&events), 0, "events: {events:?}");
        true
    });
}

/// A pause toggle after a `stop` resumes nothing: `stop` leaves an idle
/// pipeline, which `toggle_pause` leaves alone (the frontend starts again with
/// `play`, which is a start of its own). The idle pipeline is not a hung start
/// and its start record is gone, so the old watch finds nothing to act on, and
/// nothing arms a new one. This does not depend on the `disarm` in `stop`: the
/// one case that does is `start_watchdog_stop_tests`.
#[test]
fn a_pause_toggle_after_a_stop_resumes_nothing_and_the_old_watch_stays_quiet() {
    on_the_injected_hang(|| {
        // Twice the usual room: a start slow to reach the probe on a loaded
        // machine must not be started over before the `stop`, which would end
        // the test on a restart it did not set out to look at. The old watch,
        // if it survived the `stop`, still fires well inside the quiet period.
        let harness = harness_with_deadline(ROOMY_DEADLINE * 2);
        let dir = tempfile::tempdir().unwrap();
        let path = local_track(&dir);
        let reached = hang_starts(&harness.player, usize::MAX);
        harness.player.play(item(&path)).unwrap();
        harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
        if reached.load(Ordering::SeqCst) == 0 || harness.player.start_watchdog.restarts() > 0 {
            return false;
        }

        harness.player.stop().unwrap();
        let toggled = harness.player.toggle_pause().unwrap();
        let events = harness.pump_for(QUIET_FOR);

        assert_eq!(toggled, PlaybackState::Stopped);
        assert_eq!(harness.player.start_watchdog.restarts(), 0);
        assert_eq!(
            reached.load(Ordering::SeqCst),
            1,
            "a start was made after the stop"
        );
        assert_eq!(errors(&events), 0, "events: {events:?}");
        true
    });
}

/// The gap the unlocked look opens: the stream is replaced after the look
/// found the start hung, and before the restart takes the lock.
#[test]
fn a_restart_whose_stream_was_replaced_after_the_look_leaves_everything_alone() {
    on_the_injected_hang(|| {
        let mut harness = harness_with_deadline(ROOMY_DEADLINE);
        let dir = tempfile::tempdir().unwrap();
        let path = local_track(&dir);
        let reached = hang_starts(&harness.player, usize::MAX);
        let generation = harness.player.stream_generation.clone();
        let calls = restart_after(&mut harness.player, move || {
            generation.fetch_add(1, Ordering::SeqCst);
        });
        harness.player.play(item(&path)).unwrap();
        harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
        if reached.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let hung = current_playbin(&harness.player);

        let events = harness.pump_for(QUIET_FOR);

        assert_eq!(calls.load(Ordering::SeqCst), 1, "the look must have asked");
        assert_eq!(harness.player.start_watchdog.restarts(), 0);
        assert_eq!(
            current_playbin(&harness.player),
            hung,
            "a superseded start's restart replaced the pipeline"
        );
        assert_eq!(reached.load(Ordering::SeqCst), 1, "no start over was made");
        assert_eq!(errors(&events), 0, "events: {events:?}");
        true
    });
}

/// A `stop` lands after the look: it disarms the watch before it takes the lock
/// and does not move the generation. The bump of the epoch stands in for that
/// `disarm`, so this proves the armed check under the lock on its own. (A real
/// `stop` that built its idle pipeline would also be caught by the hung check
/// and by the start record it takes.)
#[test]
fn a_restart_after_a_stop_that_landed_after_the_look_leaves_the_pipeline_alone() {
    on_the_injected_hang(|| {
        let mut harness = harness_with_deadline(ROOMY_DEADLINE);
        let dir = tempfile::tempdir().unwrap();
        let path = local_track(&dir);
        let reached = hang_starts(&harness.player, usize::MAX);
        let epoch = harness.player.start_watchdog.epoch_handle();
        let calls = restart_after(&mut harness.player, move || {
            epoch.fetch_add(1, Ordering::SeqCst);
        });
        harness.player.play(item(&path)).unwrap();
        harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
        if reached.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let hung = current_playbin(&harness.player);

        harness.pump_for(QUIET_FOR);

        assert_eq!(calls.load(Ordering::SeqCst), 1, "the look must have asked");
        assert_eq!(harness.player.start_watchdog.restarts(), 0);
        assert_eq!(current_playbin(&harness.player), hung);
        assert_eq!(reached.load(Ordering::SeqCst), 1);
        true
    });
}

/// A real newer `play` lands in the gap: its start is left running, and the
/// watchdog neither restarts it nor reports anything. The `play` is made by
/// another thread while the restart waits on it, which is what a `play` from
/// the frontend's other threads does between a look and a restart.
#[test]
fn a_play_that_lands_between_the_look_and_the_restart_is_left_to_play() {
    on_the_injected_hang(|| {
        let mut harness = harness_with_deadline(ROOMY_DEADLINE);
        let dir = tempfile::tempdir().unwrap();
        let hung_path = local_track(&dir);
        let newer_path = dir.path().join("newer.wav");
        write_regions_wav(&newer_path, &[(2_000, true)]);
        // Only the first start hangs; the newer one passes the probe.
        let reached = hang_starts(&harness.player, 1);
        let reached_at_the_ask = Arc::new(AtomicUsize::new(0));
        let (in_the_gap, play_now) = std::sync::mpsc::channel::<()>();
        // The pipeline the newer `play` put in the slot, as it returned.
        let newer_pipeline_slot = Mutex::new(None::<gst::Element>);
        let (played, newer_played) = std::sync::mpsc::channel::<()>();
        let newer_played = Mutex::new(newer_played);
        let (seen_at_the_ask, reached_now) = (reached_at_the_ask.clone(), reached.clone());
        let calls = restart_after(&mut harness.player, move || {
            seen_at_the_ask.store(reached_now.load(Ordering::SeqCst), Ordering::SeqCst);
            let _ = in_the_gap.send(());
            let _ = newer_played
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(PATIENCE);
        });
        harness.player.play(item(&hung_path)).unwrap();
        let hung = current_playbin(&harness.player);
        // The hung start's watch has taken its deadline already. The newer
        // start is watched too, and a healthy start that is merely slow on a
        // loaded machine must not be asked about: that look would be a second
        // one, and this test is about the first.
        harness.player.start_watchdog.deadline = UNHURRIED_DEADLINE;

        let player = &harness.player;
        let newer_path = newer_path.to_str().unwrap();
        let newer_pipeline = &newer_pipeline_slot;
        let events = std::thread::scope(|scope| {
            scope.spawn(move || {
                if play_now.recv_timeout(PATIENCE).is_ok() {
                    player.play(item(newer_path)).unwrap();
                    *newer_pipeline
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = Some(current_playbin(player));
                }
                let _ = played.send(());
            });
            harness.pump_until(PATIENCE, |_| {
                state_of(&harness.player).0 == gst::State::Playing
            });
            harness.pump_for(QUIET_FOR)
        });

        // The hung start had not reached the probe when it was asked about, so
        // what the look found was not the hang this test put in; or the newer
        // start stood still for its whole deadline and was asked about too.
        if reached_at_the_ask.load(Ordering::SeqCst) == 0 || calls.load(Ordering::SeqCst) > 1 {
            return false;
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the look must have asked");
        assert_eq!(harness.player.start_watchdog.restarts(), 0);
        // Every `play` builds a pipeline of its own; the restart must not have
        // moved the newer start off the one it was put on.
        let newer = newer_pipeline_slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_ne!(newer, None, "the newer play did not run");
        assert_ne!(
            newer,
            Some(hung.clone()),
            "the newer start reused the hung pipeline"
        );
        assert_eq!(
            Some(current_playbin(&harness.player)),
            newer,
            "the newer start was moved to another pipeline"
        );
        assert_eq!(state_of(&harness.player).0, gst::State::Playing);
        assert_eq!(reached.load(Ordering::SeqCst), 2, "hung start, newer start");
        assert_eq!(errors(&events), 0, "events: {events:?}");
        true
    });
}

/// How long the test lets the stopped pipeline settle before it looks.
const SETTLE: Duration = Duration::from_millis(1_000);

/// What the second pipeline a swap builds, which is the restart's, is made to
/// do in the test below.
pub(super) struct HeldRestart {
    /// Told when the restarted pipeline's start is held before it begins.
    pub(super) held: std::sync::mpsc::Receiver<()>,
    /// Lets the start go.
    pub(super) release: std::sync::mpsc::Sender<()>,
    /// Whether the restarted pipeline ever left `Null`.
    left_null: Arc<AtomicBool>,
}

/// Holds the restarted pipeline's start on its queue before it begins, and
/// watches the pipeline's state changes.
pub(super) fn hold_the_restarted_start() -> HeldRestart {
    let (entered, held) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let left_null = Arc::new(AtomicBool::new(false));
    let builds = Arc::new(AtomicUsize::new(0));
    let hook = Mutex::new(Some((entered, released)));
    let watched = left_null.clone();
    test_seam::on_pipeline_built(Arc::new(move |pipeline| {
        if builds.fetch_add(1, Ordering::SeqCst) + 1 != 2 {
            return;
        }
        let Some((entered, released)) = hook.lock().unwrap().take() else {
            return;
        };
        test_seam::hold_first_job_of(pipeline, entered, released);
        let (watched, element) = (watched.clone(), pipeline.clone());
        if let Some(bus) = pipeline.bus() {
            bus.set_sync_handler(move |_, message| {
                if let gst::MessageView::StateChanged(change) = message.view() {
                    if message.src() == Some(element.upcast_ref())
                        && change.current() != gst::State::Null
                    {
                        watched.store(true, Ordering::SeqCst);
                    }
                }
                gst::BusSyncReply::Pass
            });
        }
    }));
    HeldRestart {
        held,
        release,
        left_null,
    }
}

/// The restart's start is a job on the new pipeline's queue, so a `stop` right
/// after it is ordered behind that start: the stopped pipeline ends in `Null`,
/// never in a start that landed after the `Null` (`call_async`, which began a
/// restart before, orders nothing).
///
/// The ordering is forced, not hoped for: the restarted pipeline's own start
/// is held on its queue before it begins, so it is still queued when the stop
/// lands. The retirement the stop issues drops it, and the pipeline never
/// leaves `Null`; a queue that ran it anyway would take the pipeline out of
/// `Null` after the stop. What the test pins is that a start still queued at
/// the stop is not run. (A `Null` made on another thread would pass it: that
/// one stands behind the start's state lock, and ends last as well.)
#[test]
fn a_stop_right_after_a_restarts_queued_start_leaves_the_stopped_pipeline_in_null() {
    on_the_injected_hang(|| {
        let harness = harness_with_deadline(Duration::from_millis(150));
        let dir = tempfile::tempdir().unwrap();
        let path = local_track(&dir);
        let reached = hang_starts(&harness.player, 1);
        let restart = hold_the_restarted_start();
        harness.player.play(item(&path)).unwrap();
        harness.pump_until(PATIENCE, |_| harness.player.start_watchdog.restarts() >= 1);
        if reached.load(Ordering::SeqCst) == 0 || harness.player.start_watchdog.restarts() == 0 {
            let _ = restart.release.send(());
            return false;
        }
        let restarted = current_playbin(&harness.player);
        assert!(
            restart.held.recv_timeout(PATIENCE).is_ok(),
            "the restarted pipeline's start never reached its queue, so the test measured nothing"
        );
        // A slow machine can let the watch begin the start over once more
        // before the stop: that retires the pipeline held here by itself.
        if harness.player.start_watchdog.restarts() != 1 {
            let _ = restart.release.send(());
            return false;
        }

        harness.player.stop().unwrap();
        let _ = restart.release.send(());
        harness.pump_for(SETTLE);
        super::stuck_source_support::assert_every_retired_pipeline_went_down();

        assert!(
            !restart.left_null.load(Ordering::SeqCst),
            "the start that was queued when the stop came ran after it"
        );
        assert_eq!(restarted.current_state(), gst::State::Null);
        assert_ne!(current_playbin(&harness.player), restarted);
        true
    });
}

/// The start over replaces the pipeline under the same cut, so the gate's epoch
/// has to move for the jobs of the pipeline it replaces to become stale: a late
/// refusal of the hung one would otherwise clear the replacement's pending
/// start-seek.
#[test]
fn a_start_over_hands_the_gate_to_the_new_pipeline_without_wiping_the_cut() {
    on_the_injected_hang(|| {
        let harness = harness_with_deadline(ROOMY_DEADLINE);
        let dir = tempfile::tempdir().unwrap();
        let flac = dir.path().join("album.flac");
        let wav = dir.path().join("album.wav");
        write_regions_wav(&wav, &[(30_000, true)]);
        super::segment_support::encode_flac(&wav, &flac);
        let reached = hang_starts(&harness.player, 1);
        harness
            .player
            .play(super::segment_support::cue_item(&flac, (5_000, 9_000), 0.0))
            .unwrap();
        let hung = current_playbin(&harness.player);
        let epoch_of_hung = harness.player.segments.epoch();
        harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
        if reached.load(Ordering::SeqCst) == 0 {
            return false;
        }
        harness.pump_until(PATIENCE, |_| harness.player.start_watchdog.restarts() >= 1);

        assert_ne!(current_playbin(&harness.player), hung, "no start over");
        assert_ne!(
            harness.player.segments.epoch(),
            epoch_of_hung,
            "the hung pipeline's jobs are not stale after the start over"
        );
        assert!(
            harness.player.segments.cue_active(),
            "the start over must keep the cut"
        );
        true
    });
}

#[test]
fn a_start_seen_on_its_way_out_of_null_is_still_watched_when_it_hangs() {
    let harness = harness_with_deadline(TEST_DEADLINE);
    let dir = tempfile::tempdir().unwrap();
    let path = local_track(&dir);
    hang_starts(&harness.player, usize::MAX);
    // Every start takes several looks to get from `Null` to READY, then hangs.
    super::segment_support::on_every_pipeline(&harness.player, |playbin| {
        let top = playbin.clone();
        let bus = playbin.bus().unwrap();
        bus.enable_sync_message_emission();
        let slept = std::sync::atomic::AtomicBool::new(false);
        bus.connect_sync_message(Some("state-changed"), move |_, message| {
            let gst::MessageView::StateChanged(change) = message.view() else {
                return;
            };
            if change.old() == gst::State::Null
                && top.state(gst::ClockTime::ZERO).1 == gst::State::Null
                && !slept.swap(true, Ordering::SeqCst)
            {
                std::thread::sleep(TEST_DEADLINE * 2);
            }
        });
    });

    harness.player.play(item(&path)).unwrap();
    let events = harness.pump_until(PATIENCE, |events| errors(events) > 0);

    assert_eq!(errors(&events), 1, "the hang after READY must be reported");
}
