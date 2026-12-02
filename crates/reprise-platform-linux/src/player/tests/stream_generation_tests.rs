//! Proves the `PlaybackBackend` "Stream generations" contract (see
//! `reprise_core::playback`) against the real GStreamer backend: the counter
//! strictly increases across every kind of "start something new", and a
//! tagged event carries the generation that was current when its stream
//! started — not whatever generation happens to be current by the time a
//! consumer gets around to reading it.
//!
//! What this file does NOT attempt: reproducing the literal cross-stream
//! race the feature exists to let a consumer defend against (a stale
//! `TrackFinished`/`Error`/`Position` for an abandoned track delivered to a
//! consumer *after* it has already started a new one). That race is a
//! function of exactly when GStreamer posts a bus message relative to
//! exactly when a test thread calls `play()` again — not something this
//! headless `fakesink` harness can force to happen on demand without either
//! reaching into GStreamer internals or accepting a flaky, timing-dependent
//! test. What IS deterministically provable, and what these tests prove
//! instead, is the mechanism a consumer would use to defend against it: that
//! generations strictly increase and that each event is stamped with the
//! generation live at its own production instant.

use super::crossfade_transition_tests::{
    engine_of, hung_in_ready, trouble_on_secondary, SecondaryTrouble, Trouble,
    CROSSFADE_START_ATTEMPTS, GAVE_WAY_SETTLE,
};
use super::segment_support::{leaving_hung_starts_to_the_test, start_over_when_hung_resetting};
use super::*;
use crate::player_pipeline::AUDIO_SINK_ENV_VAR;

/// How long the gapless hand-off test waits for an event it is *sure* will
/// come. The test waits for the event itself; this bound exists only so a
/// genuine hang ends the run, and it sits far above any plausible host load —
/// a stalled but healthy run is not a failure, a short budget would make it one.
const HANG_GUARD: Duration = Duration::from_secs(60);

/// Length of the first track of the gapless hand-off test; see the comment at
/// its use for why it is generated and this long.
const FIRST_TRACK_SECONDS: u32 = 6;

/// The fade of the crossfade generation test, and with it the window the fade
/// has for its incoming track: the engine is told the outgoing track ends this
/// long from now, and gives way when the incoming one has not prerolled by
/// then, less its end margin and minimum ramp. At 1 s that left ~550 ms, which
/// a loaded machine takes for a healthy start; at 5 s the engine's own
/// `PREROLL_BOUND` (4 s) is what decides, as it does in production.
const GENERATION_FADE_SECONDS: u8 = 5;

/// Longer than the fade plus its preroll wait, for both tracks: the outgoing
/// one must not end inside the fade, and the incoming one must not end inside
/// its ramp.
const GENERATION_TRACK_SECONDS: u32 = 10;

/// Starts the real crossfade engine at a deterministic in-window position.
///
/// The separate `play_20b_crossfade_promotion_carries_the_next_gain_from_the_first_sample` test
/// owns the 500 ms position-ticker integration. Generation tests must not
/// duplicate that scheduler dependency: under host load the ticker can miss
/// their fixed deadline even though promotion and event tagging are correct.
fn start_crossfade_for_generation_test(player: &Player) {
    engine_of(player).maybe_start(0, i64::from(GENERATION_FADE_SECONDS) * 1_000);
}

/// What one crossfade that was promoted showed the consumer.
struct Promotion {
    first_generation: StreamGeneration,
    promoted_generation: StreamGeneration,
    /// The generation of every `Position` tick seen before the promotion.
    position_generations: Vec<StreamGeneration>,
}

/// Plays `first`, fades into `second` and waits for the fade's outcome:
/// `Some` once it is promoted, `None` once it has given way to a plain track
/// change instead (the incoming track did not preroll in its window).
fn crossfade_once(
    player: &Player,
    rx: &std::sync::mpsc::Receiver<StreamEvent>,
    first: &str,
    second: &str,
) -> Option<Promotion> {
    let before_first = start_over_when_hung_resetting(
        player,
        || while rx.try_recv().is_ok() {},
        || player.play(item(first)).unwrap(),
    );
    let first_generation = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("expected a tagged StateChanged(Playing) for the first stream")
        .generation;
    assert!(
        first_generation > before_first,
        "the first start must carry a generation newer than the one it started from"
    );
    player.set_next(Some(item(second)));
    start_crossfade_for_generation_test(player);

    let main_context = gst::glib::MainContext::default();
    let deadline = std::time::Instant::now() + HANG_GUARD;
    let mut saw_crossfading = false;
    let mut gave_way_at = None;
    let mut position_generations = Vec::new();
    loop {
        main_context.iteration(false);
        while let Ok(tagged) = rx.try_recv() {
            match tagged.event {
                PlayerEvent::AdvancedToNext => {
                    return Some(Promotion {
                        first_generation,
                        promoted_generation: tagged.generation,
                        position_generations,
                    });
                }
                PlayerEvent::Position { .. } => position_generations.push(tagged.generation),
                _ => {}
            }
        }
        saw_crossfading |= player.crossfading.load(Ordering::SeqCst);
        let gave_way = saw_crossfading
            && !player.crossfading.load(Ordering::SeqCst)
            && player
                .incoming
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none();
        // The promotion clears the guard a moment before it reports
        // `AdvancedToNext`, so a fade is given way only once that moment is
        // over.
        if gave_way
            && gave_way_at
                .get_or_insert_with(std::time::Instant::now)
                .elapsed()
                > GAVE_WAY_SETTLE
        {
            return None;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "expected a tagged AdvancedToNext from the crossfade promotion within timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// [`crossfade_once`] again for as long as the fade gave way because its
/// incoming track hung in READY on its own, as `playbin3` sometimes does on a
/// start (the same recovery as `crossfade_over_when_hung`). A fade that gave
/// way although its secondary was moving is the fade's failure, not
/// `playbin3`'s, and fails the test.
fn crossfade_over_when_hung(
    player: &Player,
    rx: &std::sync::mpsc::Receiver<StreamEvent>,
    secondary: &SecondaryTrouble,
    first: &str,
    second: &str,
) -> Promotion {
    for attempt in 1..=CROSSFADE_START_ATTEMPTS {
        secondary.reset();
        if let Some(promotion) = crossfade_once(player, rx, first, second) {
            return promotion;
        }
        assert!(
            hung_in_ready(
                secondary.reached(),
                crate::crossfade::test_seam::gave_up_in()
            ),
            "the crossfade gave way although its incoming track was not hung in READY"
        );
        eprintln!("crossfade: the secondary hung in READY on start {attempt}; starting over");
    }
    panic!("the crossfade secondary hung in READY on all {CROSSFADE_START_ATTEMPTS} starts");
}

/// Direct proof of the first required property: calling `play`/`play_uri`
/// again always produces a strictly greater generation than the call before
/// it, whether or not anything about the pipeline itself changed.
#[test]
fn consecutive_starts_produce_strictly_increasing_generations() {
    let _guard = AUDIO_SINK_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::env::set_var(AUDIO_SINK_ENV_VAR, "fakesink");

    let player = leaving_hung_starts_to_the_test(Player::new(Box::new(|_| {})).unwrap());
    assert_eq!(
        player.current_generation(),
        StreamGeneration::INITIAL,
        "before any stream has started, the generation must be the documented INITIAL"
    );

    let first = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sine.flac");
    // A start that hangs in READY is begun again, which bumps the generation
    // once more: each assertion compares with the value read just before the
    // attempt that succeeded, not with an earlier start.
    let before_first = start_over_when_hung_resetting(
        &player,
        || {},
        || {
            player.play(item(first)).unwrap();
        },
    );
    let after_first = player.current_generation();
    assert!(
        after_first > StreamGeneration::INITIAL,
        "play() must bump past INITIAL"
    );
    assert!(
        after_first > before_first,
        "play() must bump past the generation it started from"
    );

    let second = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/blip.flac");
    let before_second = start_over_when_hung_resetting(
        &player,
        || {},
        || {
            player.play(item(second)).unwrap();
        },
    );
    assert!(
        before_second >= after_first,
        "the baseline of the second start cannot lie before the first start"
    );
    let after_second = player.current_generation();
    assert!(
        after_second > before_second,
        "a second play() must strictly increase the generation again"
    );

    // play_uri is the same "start something new" contract as play — a
    // file:// URI onto the same fixture exercises it without a real network.
    let third_uri = path_to_uri(first).unwrap();
    let before_third = start_over_when_hung_resetting(
        &player,
        || {},
        || {
            player.play_uri(&third_uri).unwrap();
        },
    );
    assert!(
        before_third >= after_second,
        "the baseline of the third start cannot lie before the second start"
    );
    let after_third = player.current_generation();
    assert!(
        after_third > before_third,
        "play_uri() must strictly increase the generation too"
    );

    player.stop().unwrap();
    std::env::remove_var(AUDIO_SINK_ENV_VAR);
}

/// Direct proof of the second required property: an event emitted for a
/// stream carries the generation that was current when *that* stream
/// started — not, say, whatever generation is current by the time the test
/// gets around to draining the channel.
#[test]
fn tagged_event_carries_the_generation_current_when_its_stream_started() {
    let _guard = AUDIO_SINK_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::env::set_var(AUDIO_SINK_ENV_VAR, "fakesink");

    let (tx, rx) = std::sync::mpsc::channel::<StreamEvent>();
    let player = leaving_hung_starts_to_the_test(
        Player::new_with_generation(Box::new(move |tagged| {
            let _ = tx.send(tagged);
        }))
        .unwrap(),
    );

    let first = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sine.flac");
    // Every attempt starts with an empty channel: what a hung attempt sent is
    // not what the start that succeeded produced.
    let drain = || while rx.try_recv().is_ok() {};
    let before_first = start_over_when_hung_resetting(&player, drain, || {
        player.play(item(first)).unwrap();
    });
    let playing_timeout = Duration::from_secs(5);
    let first_tagged = rx
        .recv_timeout(playing_timeout)
        .expect("expected a tagged StateChanged(Playing) within timeout");
    assert!(matches!(
        first_tagged.event,
        PlayerEvent::StateChanged(PlaybackState::Playing)
    ));
    let first_generation = first_tagged.generation;
    assert!(
        first_generation > before_first,
        "the first start must carry a generation newer than the one it started from"
    );
    assert_eq!(
        first_generation,
        player.current_generation(),
        "the event produced by the first play() must carry exactly the \
         generation that play() just became current"
    );

    let second = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/blip.flac");
    let before_second = start_over_when_hung_resetting(&player, drain, || {
        player.play(item(second)).unwrap();
    });
    assert!(
        before_second >= first_generation,
        "the baseline of the second start cannot lie before the first stream"
    );
    let second_tagged = loop {
        let tagged = rx
            .recv_timeout(playing_timeout)
            .expect("expected a tagged StateChanged(Playing) for the second stream");
        if matches!(
            tagged.event,
            PlayerEvent::StateChanged(PlaybackState::Playing)
        ) {
            break tagged;
        }
    };
    assert!(
        second_tagged.generation > before_second,
        "the second stream's event must carry a strictly newer generation \
         than the first stream's, so a consumer that remembers {first_generation:?} \
         can tell the two apart"
    );
    assert_eq!(second_tagged.generation, player.current_generation());

    player.stop().unwrap();
    std::env::remove_var(AUDIO_SINK_ENV_VAR);
}

/// The gapless hand-off (`about-to-finish` swapping in a pre-fed URI without
/// a pipeline restart) is a new stream even though no `play`/`play_uri` call
/// drove it — see `gapless.rs::connect_about_to_finish`'s doc comment for why
/// the bump sits at the URI swap. Mirrors the deterministic, bus-driven
/// `play_20a_gapless_handoff_applies_the_next_gain_at_the_second_stream_start` test above, tagged.
#[test]
fn gapless_handoff_carries_a_newer_generation_than_the_track_it_replaced() {
    let _guard = AUDIO_SINK_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::env::set_var(AUDIO_SINK_ENV_VAR, "fakesink");

    let (tx, rx) = std::sync::mpsc::channel::<StreamEvent>();
    let player = leaving_hung_starts_to_the_test(
        Player::new_with_generation(Box::new(move |tagged| {
            let _ = tx.send(tagged);
        }))
        .unwrap(),
    );

    // A generated first track, as `handoff_duration_tests` uses: `play()` emits
    // Playing synchronously, so nothing but the length of this track bounds how
    // long `set_next` may take to arrive. `playbin3` asks for the successor
    // about 1.7 s before the end, which leaves several seconds of slack here;
    // the ~1 s `sine.flac` fixture would leave almost none under load.
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.wav");
    handoff_duration_tests::write_sine_wav(&first, FIRST_TRACK_SECONDS);
    let second = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/blip.flac");
    let before_first = start_over_when_hung_resetting(
        &player,
        || while rx.try_recv().is_ok() {},
        || player.play(item(first.to_str().unwrap())).unwrap(),
    );
    let first_generation = rx
        .recv_timeout(HANG_GUARD)
        .expect("expected a tagged StateChanged(Playing) for the first stream")
        .generation;
    assert!(
        first_generation > before_first,
        "the first start must carry a generation newer than the one it started from"
    );
    player.set_next(Some(item(second)));

    // Same pump-until-resolved pattern as `gapless_handoff_advances_without_
    // pipeline_restart`: the bus watch driving `AdvancedToNext` is dispatched
    // by the GLib main context, which nothing iterates in a headless test.
    // The hand-off is awaited as a condition. A first track that finishes
    // without it means the successor was queued too late, which fails at once;
    // `HANG_GUARD` only ends a run in which nothing happens at all.
    let main_context = gst::glib::MainContext::default();
    let deadline = std::time::Instant::now() + HANG_GUARD;
    let advanced_generation = 'wait: loop {
        main_context.iteration(false);
        while let Ok(tagged) = rx.try_recv() {
            match tagged.event {
                PlayerEvent::AdvancedToNext => break 'wait tagged.generation,
                PlayerEvent::TrackFinished => {
                    panic!("the first track finished without a gapless AdvancedToNext")
                }
                _ => {}
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "expected a tagged AdvancedToNext within timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    };

    assert!(
        advanced_generation > first_generation,
        "the gapless hand-off must carry a strictly newer generation than \
         the track it replaced, even though no play()/play_uri() call drove it"
    );

    player.stop().unwrap();
    std::env::remove_var(AUDIO_SINK_ENV_VAR);
}

/// The crossfade promotion is likewise a new stream — see
/// `crossfade.rs::CrossfadeEngine::promote`'s doc comment for why the bump
/// sits at promotion rather than when the silent secondary pipeline first
/// starts (position ticks read through `self.playbin` still describe the
/// *outgoing* track for the whole ramp; bumping earlier would mislabel
/// them). Mirrors `play_20b_crossfade_promotion_carries_the_next_gain_from_the_first_sample`.
#[test]
fn crossfade_promotion_carries_a_newer_generation_than_the_track_it_replaced() {
    let _guard = AUDIO_SINK_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    std::env::set_var(AUDIO_SINK_ENV_VAR, "fakesink");

    let (tx, rx) = std::sync::mpsc::channel::<StreamEvent>();
    let player = leaving_hung_starts_to_the_test(
        Player::new_with_generation(Box::new(move |tagged| {
            let _ = tx.send(tagged);
        }))
        .unwrap(),
    );
    player.set_transition(TrackTransition::Crossfade, GENERATION_FADE_SECONDS);

    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.wav");
    let second = directory.path().join("second.wav");
    handoff_duration_tests::write_sine_wav(&first, GENERATION_TRACK_SECONDS);
    handoff_duration_tests::write_sine_wav(&second, GENERATION_TRACK_SECONDS);
    // Watches the buffers reaching the secondary: it tells a secondary that
    // hung in READY on its own (none ever does) from one that was merely slow.
    let secondary = trouble_on_secondary(Trouble::Watch);
    let Promotion {
        first_generation,
        promoted_generation,
        position_generations: observed_position_generations,
    } = crossfade_over_when_hung(
        &player,
        &rx,
        &secondary,
        first.to_str().unwrap(),
        second.to_str().unwrap(),
    );

    assert!(
        promoted_generation > first_generation,
        "the crossfade promotion must carry a strictly newer generation \
         than the track it replaced"
    );
    // Every Position tick observed before promotion is read through
    // `self.playbin`, which still points at the outgoing pipeline for the
    // whole ramp — none of them may have been mislabelled with the new
    // (post-promotion) generation.
    assert!(
        observed_position_generations
            .iter()
            .all(|generation| *generation == first_generation),
        "a Position tick observed before AdvancedToNext must still carry \
         the outgoing track's generation, got {observed_position_generations:?} \
         against first_generation={first_generation:?}"
    );

    player.stop().unwrap();
    std::env::remove_var(AUDIO_SINK_ENV_VAR);
}
