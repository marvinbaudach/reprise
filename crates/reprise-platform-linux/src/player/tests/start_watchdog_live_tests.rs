//! Proves a live start that hangs in READY is started over, given up on when it
//! keeps hanging, and judged by its own deadline.
//!
//! The hang is made as in `start_watchdog_tests`: a blocking probe on the gain
//! element's sink pad. The stream is a `file://` URI started as live, so the
//! pipeline is the one a radio start builds (the live flag is what
//! `play_live_uri` carries) and nothing here needs a network.

use super::start_watchdog_tests::{
    assert_three_starts_then_quiet, errors, hang_starts, harness_with_deadline, local_track,
    slow_source, state_of, LIVE_START_BEYOND_THE_TEST, PATIENCE, QUIET_FOR, ROOMY_DEADLINE,
    TEST_DEADLINE,
};
use super::*;

fn file_uri(path: &str) -> String {
    format!("file://{path}")
}

/// The recovery of a hung local start, for a live one: begun over on a new
/// pipeline, reported as nothing. The local deadline is far too long to be what
/// ends it.
#[test]
fn play_26a_a_live_start_that_hangs_in_ready_is_started_over() {
    let mut harness = harness_with_deadline(LIVE_START_BEYOND_THE_TEST);
    // Roomy: the start over is counted exactly, so a second start that is only
    // slow under load must not be begun over again.
    harness.player.start_watchdog.live_deadline = ROOMY_DEADLINE;
    let dir = tempfile::tempdir().unwrap();
    let uri = file_uri(&local_track(&dir));
    let reached = hang_starts(&harness.player, 1);

    harness.player.play_live_uri(&uri).unwrap();
    // The control arm: the first start really is the hang the watchdog is for.
    let hung = harness.pump_until(PATIENCE, |_| reached.load(Ordering::SeqCst) >= 1);
    assert_eq!(errors(&hung), 0);

    // Nothing but the watchdog can end it: the pump just runs the main context.
    let events = harness.pump_until(PATIENCE, |_| {
        state_of(&harness.player).0 == gst::State::Playing
    });
    assert_eq!(
        state_of(&harness.player).0,
        gst::State::Playing,
        "the watchdog must start the hung live start over (events: {events:?})"
    );
    assert_eq!(reached.load(Ordering::SeqCst), 2, "one restart, no more");
    assert_eq!(errors(&events), 0, "a recovered start reports nothing");
}

/// Every attempt hangs: the third is given up on with one error of the kind the
/// frontend words, and nothing happens after it.
#[test]
fn play_26a_a_live_start_that_keeps_hanging_is_given_up_on_after_three_starts() {
    let mut harness = harness_with_deadline(LIVE_START_BEYOND_THE_TEST);
    harness.player.start_watchdog.live_deadline = TEST_DEADLINE;
    let dir = tempfile::tempdir().unwrap();
    let uri = file_uri(&local_track(&dir));
    let reached = hang_starts(&harness.player, usize::MAX);

    harness.player.play_live_uri(&uri).unwrap();
    let events = harness.pump_until(PATIENCE, |events| errors(events) > 0);
    assert_eq!(errors(&events), 1, "events: {events:?}");
    assert!(
        events.iter().any(|event| matches!(
            event,
            PlayerEvent::Error(failure)
                if failure.kind() == PlaybackFailureKind::StartNeverFinished
        )),
        "the frontend words the give-up from its kind: {events:?}"
    );
    assert_three_starts_then_quiet(&harness, &reached);
}

/// A live start is judged by the live deadline and not by the local one: with a
/// local deadline that would have given up long ago, a live start that has
/// hung for several of them is left waiting. This is what catches a watch that
/// reuses the local deadline for a stream.
#[test]
fn play_26a_a_live_start_is_judged_by_the_live_deadline_not_the_local_one() {
    let mut harness = harness_with_deadline(TEST_DEADLINE);
    harness.player.start_watchdog.live_deadline = LIVE_START_BEYOND_THE_TEST;
    let dir = tempfile::tempdir().unwrap();
    let uri = file_uri(&local_track(&dir));
    let reached = hang_starts(&harness.player, usize::MAX);

    harness.player.play_live_uri(&uri).unwrap();
    harness.pump_until(PATIENCE, |_| {
        state_of(&harness.player) == (gst::State::Ready, gst::State::Playing)
    });
    assert_eq!(
        state_of(&harness.player),
        (gst::State::Ready, gst::State::Playing),
        "the live start never hung in READY"
    );
    // Three local deadlines are 6 x TEST_DEADLINE in all; this is far past that.
    let events = harness.pump_for(QUIET_FOR);

    assert_eq!(errors(&events), 0, "events: {events:?}");
    assert_eq!(harness.player.start_watchdog.restarts(), 0);
    assert!(
        reached.load(Ordering::SeqCst) <= 1,
        "a start over reached the probe: the live start was judged by the local deadline"
    );
}

/// A slow stream is not a stuck one: as long as the source delivers, the start
/// is in progress, however long it stays in READY.
#[test]
fn play_26a_a_slow_live_start_that_keeps_reading_is_left_alone() {
    const SLOW_READS: usize = 12;
    const READ_TIME: Duration = Duration::from_millis(100);
    let mut harness = harness_with_deadline(LIVE_START_BEYOND_THE_TEST);
    // Each read is well inside the deadline; all of them together are far past it.
    harness.player.start_watchdog.live_deadline = Duration::from_millis(400);
    let dir = tempfile::tempdir().unwrap();
    let uri = file_uri(&local_track(&dir));
    let sources = slow_source(&harness.player, SLOW_READS, READ_TIME);

    harness.player.play_live_uri(&uri).unwrap();
    let events = harness.pump_until(PATIENCE, |_| {
        state_of(&harness.player).0 == gst::State::Playing
    });

    assert_eq!(state_of(&harness.player).0, gst::State::Playing);
    assert_eq!(errors(&events), 0, "events: {events:?}");
    assert_eq!(
        sources.load(Ordering::SeqCst),
        1,
        "the slow live start was begun over although its source kept reading"
    );
}

/// A stream that fails on its own (a refused connection) leaves the pipeline in
/// READY with PLAYING still pending, which looks like a hang. The failure has
/// been reported, and the radio mode answers it itself: with its reconnect, or
/// by showing the failure and staying where it is. The watch must not start the
/// failed stream over a deadline later, behind that answer.
#[test]
fn play_26a_a_live_start_that_failed_on_its_own_is_not_started_over_afterwards() {
    let mut harness = harness_with_deadline(LIVE_START_BEYOND_THE_TEST);
    harness.player.start_watchdog.live_deadline = ROOMY_DEADLINE;

    // Nothing listens on port 1: the connection is refused at once.
    harness
        .player
        .play_live_uri("http://127.0.0.1:1/stream.mp3")
        .unwrap();
    let failed = harness.pump_until(PATIENCE, |events| errors(events) > 0);
    assert!(errors(&failed) > 0, "the stream never failed: {failed:?}");
    // The control arm: the failed start is exactly what the watch would take
    // for a hang, which is why it has to be told.
    assert_eq!(
        state_of(&harness.player),
        (gst::State::Ready, gst::State::Playing)
    );

    // Two live deadlines and more.
    harness.pump_for(QUIET_FOR);

    assert_eq!(
        harness.player.start_watchdog.restarts(),
        0,
        "a start that had reported its own failure was started over"
    );
}
