//! The edge-triggered diagnostics behind #1091: each event the phone's
//! `RepriseVisualizer` log needs reaches the frame's event list exactly once.

use super::*;

const DEVICE_TICK_FRAMES: usize = 800;
const SAMPLE_RATE_HZ: u32 = 48_000;
// A hold that never hears a signal gives up after its boundary window; this
// many device ticks is comfortably beyond it.
const SILENT_TICKS: usize = 200;
const TONE_TICKS: usize = 200;

fn engine_with_clock() -> (AndroidVisualEngine, Arc<FakeMonotonicClock>) {
    let clock = Arc::new(FakeMonotonicClock::default());
    (AndroidVisualEngine::with_clock(clock.clone()), clock)
}

/// What a swiped-in panel does: the old stream's boundary, the track change,
/// then the adopted shape, with playback running.
fn swiped_in_panel_holding(engine: &AndroidVisualEngine) {
    engine.set_playback_intended(true);
    engine.reset_audio_stream();
    engine.note_track_changed();
    engine.adopt_shape(vec![0.8; SPECTRUM_BAND_COUNT]);
    engine.set_playing(true);
}

/// A song that has been playing for a while, so the engine has the live
/// processor the swiped-in shape is seeded into.
fn warmed_engine() -> (AndroidVisualEngine, Arc<FakeMonotonicClock>) {
    let (engine, clock) = engine_with_clock();
    engine.set_playing(true);
    run_ticks(&engine, &clock, TONE_TICKS, false);
    (engine, clock)
}

fn event_texts(engine: &AndroidVisualEngine) -> Vec<String> {
    engine
        .frame()
        .events
        .into_iter()
        .map(|event| event.text)
        .collect()
}

/// Feeds one device tick of audio per iteration and collects every event the
/// frames report along the way.
fn run_ticks(
    engine: &AndroidVisualEngine,
    clock: &FakeMonotonicClock,
    ticks: usize,
    silent: bool,
) -> Vec<String> {
    let mut texts = Vec::new();
    for chunk in 0..ticks {
        let pcm = if silent {
            vec![0; DEVICE_TICK_FRAMES * 2 * size_of::<i16>()]
        } else {
            stereo_sine_pcm16(200.0, SAMPLE_RATE_HZ, chunk, DEVICE_TICK_FRAMES)
        };
        assert!(engine.ingest_pcm_i16(pcm.clone(), pcm.len() as u32, SAMPLE_RATE_HZ, 2));
        clock.advance(Duration::from_millis(16));
        texts.extend(engine.frame().events.into_iter().map(|event| event.text));
    }
    texts
}

fn releases(texts: &[String]) -> Vec<&String> {
    texts
        .iter()
        .filter(|text| text.starts_with("holdReleased"))
        .collect()
}

#[test]
fn a_quiet_engine_reports_no_events() {
    let (engine, _clock) = engine_with_clock();

    assert!(event_texts(&engine).is_empty());
}

#[test]
fn resetting_history_while_the_hold_awaits_a_signal_names_the_hold_and_keeps_it() {
    let (engine, _clock) = engine_with_clock();
    swiped_in_panel_holding(&engine);
    event_texts(&engine);

    engine.reset_audio_history();
    let texts = event_texts(&engine);

    assert_eq!(
        texts,
        vec!["resetAudioHistory hold=awaiting_signal hasLiveAudio=false".to_owned()],
        "the resume after buffering is the new stream starting, not the end of the hold"
    );
}

#[test]
fn a_hold_kept_through_a_history_reset_still_ends_when_the_new_stream_stays_silent() {
    let (engine, clock) = warmed_engine();
    swiped_in_panel_holding(&engine);
    engine.reset_audio_history();
    event_texts(&engine);

    let texts = run_ticks(&engine, &clock, SILENT_TICKS, true);

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "once per release, got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=silence_exceeded "),
        "got: {released:?}"
    );
}

#[test]
fn a_hold_kept_through_a_history_reset_still_ends_when_the_boundary_window_completes() {
    let (engine, clock) = warmed_engine();
    swiped_in_panel_holding(&engine);
    engine.reset_audio_history();
    event_texts(&engine);

    let texts = run_ticks(&engine, &clock, TONE_TICKS, false);

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "once per release, got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=boundary_complete "),
        "got: {released:?}"
    );
}

#[test]
fn a_hold_that_never_hears_any_pcm_reports_its_timeout_once() {
    let (engine, clock) = warmed_engine();
    swiped_in_panel_holding(&engine);
    engine.reset_audio_history();
    event_texts(&engine);

    let mut texts = Vec::new();
    for _ in 0..(ADOPTABLE_SHAPE_MAX_AGE.as_millis() as usize / 16 + 10) {
        clock.advance(Duration::from_millis(16));
        texts.extend(event_texts(&engine));
    }

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "once per release, got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=no_signal_timeout "),
        "got: {released:?}"
    );
}

#[test]
fn resetting_history_after_the_new_stream_spoke_names_the_hold_and_its_release() {
    let (engine, clock) = engine_with_clock();
    swiped_in_panel_holding(&engine);
    run_ticks(&engine, &clock, 1, false);
    event_texts(&engine);

    engine.reset_audio_history();
    let texts = event_texts(&engine);

    assert!(
        texts.contains(&"resetAudioHistory hold=signal_arrived hasLiveAudio=true".to_owned()),
        "got: {texts:?}"
    );
    let released = releases(&texts);
    assert_eq!(released.len(), 1, "got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=history_reset displayedMean="),
        "got: {released:?}"
    );
    assert!(released[0].contains(" smootherMean="), "got: {released:?}");
}

#[test]
fn resetting_history_without_a_hold_reports_the_reset_alone() {
    let (engine, _clock) = engine_with_clock();
    engine.set_playing(true);
    event_texts(&engine);

    engine.reset_audio_history();
    let texts = event_texts(&engine);

    assert_eq!(
        texts,
        vec!["resetAudioHistory hold=inactive hasLiveAudio=false".to_owned()]
    );
}

#[test]
fn a_hold_that_hears_nothing_reports_silence_exceeded_once() {
    let (engine, clock) = engine_with_clock();
    swiped_in_panel_holding(&engine);
    event_texts(&engine);

    let texts = run_ticks(&engine, &clock, SILENT_TICKS, true);

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "once per release, got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=silence_exceeded "),
        "got: {released:?}"
    );
}

#[test]
fn a_hold_whose_boundary_window_completes_reports_it_with_both_band_means() {
    let (engine, clock) = engine_with_clock();
    swiped_in_panel_holding(&engine);
    event_texts(&engine);

    let texts = run_ticks(&engine, &clock, TONE_TICKS, false);

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "once per release, got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=boundary_complete displayedMean="),
        "got: {released:?}"
    );
    assert!(released[0].contains(" smootherMean="), "got: {released:?}");
    assert!(
        !released[0].contains("n/a"),
        "a tick release knows the smoother: {released:?}"
    );
}

#[test]
fn a_stream_reset_over_a_hold_reports_the_release() {
    let (engine, _clock) = engine_with_clock();
    swiped_in_panel_holding(&engine);
    event_texts(&engine);

    engine.reset_audio_stream();
    let texts = event_texts(&engine);

    let released = releases(&texts);
    assert_eq!(released.len(), 1, "got: {texts:?}");
    assert!(
        released[0].starts_with("holdReleased reason=stream_boundary "),
        "got: {released:?}"
    );
}

#[test]
fn stale_live_audio_reports_its_expiry_once() {
    let (engine, clock) = engine_with_clock();
    engine.set_playback_intended(true);
    engine.set_playing(true);
    run_ticks(&engine, &clock, 60, false);
    event_texts(&engine);

    // The stream stops delivering: display ticks go on, the buffered PCM runs
    // dry, and the live audio goes stale half a second after its last frame.
    let mut texts = Vec::new();
    for _ in 0..120 {
        clock.advance(Duration::from_millis(16));
        texts.extend(event_texts(&engine));
    }

    let expiries: Vec<_> = texts
        .iter()
        .filter(|text| text.starts_with("staleExpiry"))
        .collect();
    assert_eq!(expiries.len(), 1, "an edge, once, got: {texts:?}");
    assert!(
        expiries[0].starts_with("staleExpiry silentMs=")
            && expiries[0].ends_with(" staleAfterMs=500 intent=playing hold=inactive"),
        "got: {expiries:?}"
    );
}

#[test]
fn the_first_live_pcm_of_each_generation_is_reported_once() {
    let (engine, clock) = engine_with_clock();
    engine.set_playing(true);
    event_texts(&engine);

    let first_generation = run_ticks(&engine, &clock, 5, false);
    engine.reset_audio_stream();
    let second_generation = run_ticks(&engine, &clock, 5, false);

    let firsts = |texts: &[String]| {
        texts
            .iter()
            .filter(|text| text.starts_with("firstLivePcm"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(
        firsts(&first_generation),
        vec!["firstLivePcm generation=0".to_owned()]
    );
    assert_eq!(
        firsts(&second_generation),
        vec!["firstLivePcm generation=1".to_owned()]
    );
}

#[test]
fn an_event_is_stamped_with_the_engine_time_it_happened_at() {
    let (engine, clock) = engine_with_clock();
    engine.set_playing(true);
    clock.advance(Duration::from_millis(1_000));
    engine.reset_audio_history();
    clock.advance(Duration::from_millis(250));

    let frame = engine.frame();

    assert_eq!(frame.now_ms, 1_250);
    assert_eq!(frame.events.len(), 1);
    assert_eq!(frame.events[0].at_ms, 1_000);
}

#[test]
fn the_pending_events_never_outgrow_their_bound() {
    let (engine, _clock) = engine_with_clock();
    engine.set_playing(true);

    // No frame drains them: the panel is not drawn while audio keeps resetting.
    for _ in 0..1_000 {
        engine.reset_audio_history();
    }
    let texts = event_texts(&engine);

    assert!(
        texts.len() <= 65,
        "bound plus the drop notice: {}",
        texts.len()
    );
    assert!(
        texts
            .last()
            .is_some_and(|text| text.starts_with("eventsDropped count=")),
        "got: {texts:?}"
    );
}
