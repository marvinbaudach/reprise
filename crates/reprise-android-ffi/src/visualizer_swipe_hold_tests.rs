use super::*;

const DEVICE_TICK_FRAMES: usize = 800;

/// A device-paced warm-up: one 60 fps tick of a 200 Hz tone per chunk.
fn play_live_tone(engine: &AndroidVisualEngine, clock: &FakeMonotonicClock) {
    engine.set_playback_intended(true);
    engine.set_playing(true);
    for chunk in 0..200 {
        let pcm = stereo_sine_pcm16(200.0, 48_000, chunk, DEVICE_TICK_FRAMES);
        ingest_one_live_block(engine, clock, &pcm, 48_000);
    }
}

fn run_display_ticks(engine: &AndroidVisualEngine, clock: &FakeMonotonicClock, count: usize) {
    for _ in 0..count {
        clock.advance(Duration::from_millis(16));
        engine.tick();
    }
}

fn largest_difference(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .zip(right)
        .map(|(left, right)| (left - right).abs())
        .fold(0.0, f32::max)
}

#[test]
fn ac_29_adoptable_bands_survive_a_stop_of_the_old_stream() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();
    assert!(
        live_shape.iter().any(|band| *band > 0.3),
        "the warm-up should put real energy on screen: {live_shape:?}"
    );

    // The old audio stops before the new panel composes (the `slow-next` case).
    engine.set_playing(false);
    run_display_ticks(&engine, &clock, 120);

    assert!(
        largest_difference(&engine.current_bands(), &live_shape) > 0.05,
        "the displayed bars should have decayed away from the live shape"
    );
    assert_eq!(
        engine.adoptable_bands(),
        live_shape,
        "the shape handed to the next song must be the last live one, not the decayed display"
    );
}

#[test]
fn ac_29_a_long_stopped_song_does_not_hand_its_old_shape_to_a_later_swipe() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);

    // The queue ended or the stream stalled with playback still intended, so
    // no pause cleared the shape; minutes later the user swipes.
    engine.set_playing(false);
    clock.advance(Duration::from_secs(120));
    engine.tick();

    assert_eq!(
        engine.adoptable_bands(),
        engine.current_bands(),
        "a shape the viewer saw fall away minutes ago must not pop back on screen"
    );
}

#[test]
fn ac_29_the_last_live_shape_stays_adoptable_until_the_staleness_and_answer_grace_pass() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();
    engine.set_playing(false);

    clock.advance(ADOPTABLE_SHAPE_MAX_AGE);
    assert_eq!(engine.adoptable_bands(), live_shape);
    assert!(engine.adoptable_bands_are_live());

    clock.advance(Duration::from_millis(1));
    engine.tick();
    assert_eq!(engine.adoptable_bands(), engine.current_bands());
    assert_ne!(engine.adoptable_bands(), live_shape);
    assert!(!engine.adoptable_bands_are_live());
}

#[test]
fn ac_29_the_adoption_source_flag_names_the_fallback_without_live_audio() {
    let engine = AndroidVisualEngine::new();
    engine.set_playing(true);
    engine.ingest_bands(vec![0.4; 24]);

    assert!(!engine.adoptable_bands_are_live());
}

#[test]
fn ac_29_a_track_change_keeps_the_last_live_shape_for_adoption() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();

    engine.note_track_changed();

    assert!(
        engine.current_bands().iter().all(|band| *band == 0.0),
        "the track change itself still clears the display"
    );
    assert_eq!(engine.adoptable_bands(), live_shape);

    engine.adopt_shape(engine.adoptable_bands());
    engine.set_playing(true);
    assert_eq!(
        engine.current_bands(),
        live_shape,
        "adopting the handed-over shape puts the old song's bars on screen"
    );
}

#[test]
fn ac_29_a_stream_reset_before_the_track_flip_holds_the_last_live_shape() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();

    engine.reset_audio_stream();

    // The transport answer has not arrived, so no `note_track_changed` has
    // happened and no new PCM is available. The visible card must keep the
    // shape it had at release instead of falling toward an empty card.
    run_display_ticks(&engine, &clock, 15);

    let held_shape = engine.current_bands();
    assert!(
        largest_difference(&held_shape, &live_shape) <= 0.028 + f32::EPSILON,
        "the reset gap decayed by more than one gravity step: live={live_shape:?}, held={held_shape:?}"
    );
}

#[test]
fn ac_29_adoptable_bands_fall_back_to_the_display_without_live_audio() {
    let engine = AndroidVisualEngine::new();
    engine.set_playing(true);
    engine.ingest_bands(vec![0.4; 24]);

    assert_eq!(engine.adoptable_bands(), engine.current_bands());
}

#[test]
fn ac_29_a_stored_analysis_frame_replaces_the_last_live_shape_for_adoption() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    engine.note_track_changed();

    // The next song has no live audio, only its stored analysis; a later swipe
    // must hand on what that song showed, not the song before it.
    engine.ingest_bands(vec![0.3; 24]);

    let adoptable = engine.adoptable_bands();
    assert_eq!(adoptable, engine.current_bands());
    assert!(
        adoptable.iter().all(|band| (band - 0.3).abs() < 1e-4),
        "the stored-analysis display is what the viewer saw: {adoptable:?}"
    );
}

#[test]
fn ac_29_an_empty_analysis_frame_ends_the_stream_hold() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    engine.reset_audio_stream();

    // The new stream spoke, and what it said was "nothing to show".
    engine.ingest_bands(Vec::new());
    engine.set_playing(true);
    run_display_ticks(&engine, &clock, 60);

    assert!(
        engine.current_bands().iter().any(|band| *band > 0.01),
        "an empty frame left the post-reset hold set, so the engine kept \"playing\" a blank frame \
         instead of resting"
    );
}

#[test]
fn ac_29_a_reset_while_paused_arms_no_hold() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();
    engine.set_playing(false);
    run_display_ticks(&engine, &clock, 120);
    assert!(
        largest_difference(&engine.current_bands(), &live_shape) > 0.05,
        "setup: the paused display should differ from the live shape"
    );

    // A boundary while nothing is playing, then playback resumes before any PCM.
    engine.reset_audio_stream();
    engine.set_playing(true);
    run_display_ticks(&engine, &clock, 5);

    assert!(
        largest_difference(&engine.current_bands(), &live_shape) > 0.05,
        "a reset that arrived while paused snapped the old live shape back on screen"
    );
}

#[test]
fn ac_29_a_swipe_after_a_user_pause_adopts_the_paused_display() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let live_shape = engine.current_bands();

    // The user pauses: Media3's playWhenReady drops with the snapshot state.
    engine.set_playback_intended(false);
    engine.set_playing(false);
    run_display_ticks(&engine, &clock, 120);

    assert!(
        largest_difference(&engine.current_bands(), &live_shape) > 0.05,
        "setup: the paused display should differ from the live shape"
    );
    assert_eq!(
        engine.adoptable_bands(),
        engine.current_bands(),
        "a swipe from a paused song must not pop the minutes-old live shape back on screen"
    );
}

/// What the phone does for a swipe to the next song: the old stream's
/// boundary, the track change, the adopted shape, and then the resume after
/// the new stream's buffering, which drops the decoder history before any PCM
/// of the new song has been heard (#1091).
fn swipe_then_resume_after_buffering(engine: &AndroidVisualEngine) -> Vec<f32> {
    let shown = engine.adoptable_bands();
    engine.reset_audio_stream();
    engine.note_track_changed();
    engine.adopt_shape(shown.clone());
    engine.set_playing(true);
    engine.reset_audio_history();
    shown
}

/// Device ticks, of 800 frames at 48 kHz, that still lie inside the boundary
/// window the hold waits out.
const HELD_TICKS: usize = 8;
/// A held shape does not move; this allows for rounding only. Left to the
/// smoother's gravity instead, the tallest bar is below it after five ticks.
const HELD_SHAPE_FLOOR: f32 = 0.99;

fn silent_device_tick(engine: &AndroidVisualEngine, clock: &FakeMonotonicClock) {
    let pcm = vec![0; DEVICE_TICK_FRAMES * 2 * size_of::<i16>()];
    ingest_one_live_block(engine, clock, &pcm, 48_000);
}

/// The tallest bar: a single tone lights few bars, so a mean over all of them
/// hardly moves when that one bar collapses.
fn tallest(bands: &[f32]) -> f32 {
    bands.iter().copied().fold(0.0, f32::max)
}

#[test]
fn ac_29_a_swiped_in_shape_survives_the_resume_after_buffering_while_the_new_song_is_silent() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let shown = swipe_then_resume_after_buffering(&engine);
    let shown_tallest = tallest(&shown);
    assert!(
        shown_tallest > 0.5,
        "setup: a live shape was adopted: {shown:?}"
    );

    // The new song opens on a quiet lead-in: its first blocks are silent.
    let mut lowest_tallest = f32::MAX;
    for _ in 0..HELD_TICKS {
        silent_device_tick(&engine, &clock);
        lowest_tallest = lowest_tallest.min(tallest(&engine.current_bands()));
    }

    assert!(
        lowest_tallest >= shown_tallest * HELD_SHAPE_FLOOR,
        "the resume let go of the adopted shape: its tallest bar fell from {shown_tallest} to {lowest_tallest}"
    );
}

#[test]
fn ac_29_a_swiped_in_shape_kept_through_the_resume_is_still_let_go_when_the_new_song_stays_silent()
{
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let shown = swipe_then_resume_after_buffering(&engine);

    // Far beyond the boundary window: a hold that survived the resume must
    // still end, or a silent song would freeze the previous song's bars.
    for _ in 0..200 {
        silent_device_tick(&engine, &clock);
    }

    assert!(
        tallest(&engine.current_bands()) < tallest(&shown) * 0.1,
        "the kept hold never ended: {:?}",
        engine.current_bands()
    );
}

/// Float noise the resting projection may leave just below zero.
const SCENE_NOISE: f32 = 1e-6;

fn bare_display_tick(engine: &AndroidVisualEngine, clock: &FakeMonotonicClock) {
    clock.advance(Duration::from_millis(16));
    engine.tick();
}

#[test]
fn ac_29_a_swiped_in_shape_is_held_until_the_adoption_bound_when_no_pcm_comes() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let shown = swipe_then_resume_after_buffering(&engine);

    // The resume came and went, and the new stream has said nothing at all.
    let held_ticks = ADOPTABLE_SHAPE_MAX_AGE.as_millis() as usize / 16 - 1;
    for _ in 0..held_ticks {
        bare_display_tick(&engine, &clock);
    }

    assert!(
        tallest(&engine.current_bands()) >= tallest(&shown) * HELD_SHAPE_FLOOR,
        "the shape was let go before the bound: {:?}",
        engine.current_bands()
    );
}

#[test]
fn ac_29_a_swiped_in_shape_is_let_go_after_the_adoption_bound_when_no_pcm_ever_comes() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let shown = swipe_then_resume_after_buffering(&engine);

    clock.advance(ADOPTABLE_SHAPE_MAX_AGE + Duration::from_millis(1));
    engine.tick();
    for _ in 0..120 {
        bare_display_tick(&engine, &clock);
    }

    assert!(
        tallest(&engine.current_bands()) < tallest(&shown) * 0.5,
        "a stream that never speaks pinned the adopted shape: {:?}",
        engine.current_bands()
    );
}

#[test]
fn ac_29_a_shape_adopted_by_a_fresh_engine_survives_the_resume_before_the_first_pcm() {
    // Each Now Playing panel has a fresh engine: no live processor exists when
    // the shape is adopted, so it is parked for the first PCM block to seed.
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    engine.set_playback_intended(true);
    engine.adopt_shape(vec![0.9; SPECTRUM_BAND_COUNT]);
    engine.set_playing(true);
    let adopted = tallest(&engine.current_bands());
    assert!(adopted > 0.5, "setup: a shape is on screen: {adopted}");

    // The resume after the new stream's buffering comes before any PCM.
    engine.reset_audio_history();

    let mut lowest = f32::MAX;
    for chunk in 0..HELD_TICKS {
        let pcm = stereo_sine_pcm16(200.0, 48_000, chunk, DEVICE_TICK_FRAMES);
        ingest_one_live_block(&engine, &clock, &pcm, 48_000);
        lowest = lowest.min(tallest(&engine.current_bands()));
    }

    assert!(
        lowest >= adopted * 0.9,
        "the resume dropped the parked seed, so the first PCM drew an unseeded ramp: \
         the tallest bar fell from {adopted} to {lowest}"
    );
}

#[test]
fn a_paused_swiped_in_hold_ends_by_the_clock_and_a_later_resume_draws_a_sane_scene() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    play_live_tone(&engine, &clock);
    let shown = engine.adoptable_bands();
    engine.reset_audio_stream();
    engine.note_track_changed();
    engine.adopt_shape(shown.clone());

    // The user pauses on the swiped-in song and leaves it past the bound.
    engine.set_playback_intended(false);
    engine.set_playing(false);
    for _ in 0..(ADOPTABLE_SHAPE_MAX_AGE.as_millis() as usize / 16 + 10) {
        bare_display_tick(&engine, &clock);
    }
    engine.set_playback_intended(true);
    engine.set_playing(true);
    for _ in 0..30 {
        bare_display_tick(&engine, &clock);
    }

    let texts: Vec<String> = engine.frame().events.into_iter().map(|e| e.text).collect();
    let released: Vec<&String> = texts
        .iter()
        .filter(|text| text.starts_with("holdReleased"))
        .collect();
    assert_eq!(released.len(), 1, "got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=no_signal_timeout "),
        "got: {released:?}"
    );
    let bands = engine.current_bands();
    assert!(
        bands
            .iter()
            .all(|band| band.is_finite() && (-SCENE_NOISE..=1.0).contains(band)),
        "a resumed scene must stay drawable: {bands:?}"
    );
    assert!(
        tallest(&bands) < tallest(&shown),
        "the resumed scene must not pin the long-gone adopted shape: {bands:?}"
    );
}
