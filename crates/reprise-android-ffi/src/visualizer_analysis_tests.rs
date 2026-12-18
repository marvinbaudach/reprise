//! The live-PCM analysis runs on its own thread: the display tick neither
//! waits for it nor loses the picture while it is busy.

use super::*;

const SAMPLE_RATE_HZ: u32 = 48_000;
const DISPLAY_FRAME: Duration = Duration::from_millis(16);
const TICK_MUST_RETURN_WITHIN: Duration = Duration::from_millis(250);
const SCENE_SIDE: f32 = 272.0;
const LIFECYCLE_ROUNDS: usize = 25;
const DEADLOCK_DEADLINE: Duration = Duration::from_secs(10);

fn playing_engine_with_pcm() -> (Arc<AndroidVisualEngine>, Arc<FakeMonotonicClock>) {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = Arc::new(AndroidVisualEngine::with_clock(clock.clone()));
    engine.set_playing(true);
    // Past a fresh start's wait for the first PCM; the tick spends that time
    // so the ticks a test makes afterwards each owe one display frame.
    clock.advance(Duration::from_millis(500));
    engine.tick();
    feed_pcm(&engine, 0);
    (engine, clock)
}

fn feed_pcm(engine: &AndroidVisualEngine, chunk: usize) {
    let pcm = stereo_sine_pcm16(200.0, SAMPLE_RATE_HZ, chunk, 4_096);
    assert!(engine.ingest_pcm_i16(pcm.clone(), pcm.len() as u32, SAMPLE_RATE_HZ, 2));
}

fn bar_count(engine: &AndroidVisualEngine) -> usize {
    main_bar_segments(
        &decode_scene(&engine.scene(SCENE_SIDE, SCENE_SIDE)),
        SCENE_SIDE,
    )
    .len()
}

/// Ticks on another thread, so a tick that waits fails the test instead of
/// hanging it.
fn tick_on_another_thread(
    engine: &Arc<AndroidVisualEngine>,
) -> Result<bool, mpsc::RecvTimeoutError> {
    let (sender, receiver) = mpsc::channel();
    let engine = Arc::clone(engine);
    let ticker = thread::spawn(move || {
        sender
            .send(engine.tick())
            .expect("test receiver remains alive");
    });
    let answer = receiver.recv_timeout(TICK_MUST_RETURN_WITHIN);
    if answer.is_ok() {
        ticker.join().expect("the ticking thread finishes");
    }
    answer
}

#[test]
fn a_tick_returns_while_an_analysis_is_in_progress() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.set_analysis_settling_for_testing(false);

    // The worker's analysis waits for the live-audio lock held here, which is
    // what an analysis still running looks like to the tick.
    let answer = engine.with_live_processor_locked_for_testing(|| {
        clock.advance(DISPLAY_FRAME);
        tick_on_another_thread(&engine)
    });

    assert!(
        answer.is_ok(),
        "the tick waited for the analysis instead of returning"
    );
}

#[test]
fn a_tick_during_an_analysis_holds_the_previous_frame() {
    let (engine, clock) = playing_engine_with_pcm();
    clock.advance(DISPLAY_FRAME);
    assert!(engine.tick(), "the first analyzed frame is shown");
    let shown = engine.scene(SCENE_SIDE, SCENE_SIDE);
    assert!(!shown.is_empty());
    engine.set_analysis_settling_for_testing(false);

    let answer = engine.with_live_processor_locked_for_testing(|| {
        clock.advance(DISPLAY_FRAME);
        tick_on_another_thread(&engine)
    });

    assert!(answer.is_ok(), "the tick waited for the analysis");
    assert!(
        engine.has_live_audio(),
        "the engine kept showing live audio while the analysis ran"
    );
    assert!(
        bar_count(&engine) > 0,
        "the previous frame stayed on screen"
    );
}

#[test]
fn the_tick_after_an_analysis_finishes_shows_its_frame() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.set_analysis_settling_for_testing(false);

    // The tick that asks for an analysis cannot show it: it is still running.
    engine.with_live_processor_locked_for_testing(|| {
        clock.advance(DISPLAY_FRAME);
        assert!(tick_on_another_thread(&engine).is_ok());
        assert!(!engine.has_live_audio());
    });
    engine.settle_analysis_for_testing();
    clock.advance(DISPLAY_FRAME);
    let advanced = engine.tick();

    assert!(advanced, "a newly finished live frame reports an advance");
    assert!(engine.has_live_audio());
    assert!(bar_count(&engine) > 0);
}

#[test]
fn time_ticked_during_an_analysis_is_analyzed_by_the_next_one() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.set_analysis_settling_for_testing(false);

    engine.with_live_processor_locked_for_testing(|| {
        for _ in 0..3 {
            clock.advance(DISPLAY_FRAME);
            assert!(tick_on_another_thread(&engine).is_ok());
        }
    });
    engine.settle_analysis_for_testing();

    let ready = engine
        .take_ready_frame_for_testing()
        .expect("the three ticks' analysis finished");
    let owed = DISPLAY_FRAME * 3;
    let nominal = (owed.as_secs_f64() * f64::from(SAMPLE_RATE_HZ)) as usize;
    assert!(
        ready.analyzed_samples * 10 >= nominal * 8,
        "the analysis covered {} samples, the three ticks owed about {nominal}",
        ready.analyzed_samples
    );
}

#[test]
fn a_frame_finished_for_an_older_stream_is_not_shown_after_a_reset() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.set_analysis_settling_for_testing(false);
    clock.advance(DISPLAY_FRAME);
    engine.tick();
    engine.settle_analysis_for_testing();

    engine.reset_audio_stream();
    clock.advance(DISPLAY_FRAME);
    engine.tick();

    assert!(
        !engine.has_live_audio(),
        "a frame analyzed before the stream boundary was shown after it"
    );
}

#[test]
fn a_paused_tick_forgets_the_frame_that_finished_meanwhile() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.set_analysis_settling_for_testing(false);
    clock.advance(DISPLAY_FRAME);
    engine.tick();
    engine.settle_analysis_for_testing();
    engine.set_playing(false);
    clock.advance(DISPLAY_FRAME);

    engine.tick();

    assert!(
        engine.take_ready_frame_for_testing().is_none(),
        "a frame finished before the pause surfaced after it"
    );
}

#[test]
fn dropping_an_engine_stops_its_analysis_thread() {
    for round in 0..LIFECYCLE_ROUNDS {
        let (engine, clock) = playing_engine_with_pcm();
        clock.advance(DISPLAY_FRAME);
        engine.tick();
        let probe = engine.analysis_liveness_probe_for_testing();
        assert!(probe.upgrade().is_some());

        drop(engine);

        assert!(
            probe.upgrade().is_none(),
            "round {round}: the analysis thread outlived its engine"
        );
    }
}

#[test]
fn an_engine_that_never_received_pcm_starts_no_thread() {
    let clock = Arc::new(FakeMonotonicClock::default());
    let engine = AndroidVisualEngine::with_clock(clock.clone());
    engine.set_playing(true);
    clock.advance(DISPLAY_FRAME);
    engine.tick();

    let probe = engine.analysis_liveness_probe_for_testing();

    // The engine holds the only reference; a worker thread would hold a second.
    assert_eq!(probe.strong_count(), 1);
}

#[test]
fn an_engine_whose_thread_cannot_start_never_deadlocks_the_tick_and_a_resume() {
    const ROUNDS: usize = 3_000;
    let (engine, _clock) = playing_engine_with_pcm();
    engine.refuse_analysis_thread_for_testing();
    let (done_sender, done_receiver) = mpsc::channel();
    let ticker = {
        let engine = Arc::clone(&engine);
        let done = done_sender.clone();
        thread::spawn(move || {
            for _ in 0..ROUNDS {
                engine.tick();
            }
            done.send("tick").expect("test receiver remains alive");
        })
    };
    let resumer = {
        let engine = Arc::clone(&engine);
        thread::spawn(move || {
            for _ in 0..ROUNDS {
                engine.reset_audio_history();
            }
            done_sender
                .send("reset_audio_history")
                .expect("test receiver remains alive");
        })
    };

    for _ in 0..2 {
        assert!(
            done_receiver.recv_timeout(DEADLOCK_DEADLINE).is_ok(),
            "tick and reset_audio_history deadlocked on the two locks"
        );
    }
    ticker.join().expect("the ticking thread finishes");
    resumer.join().expect("the resuming thread finishes");
}

#[test]
fn a_panic_in_the_analysis_turns_live_analysis_off_and_the_tick_carries_on() {
    let (engine, clock) = playing_engine_with_pcm();
    engine.panic_in_next_analysis_for_testing();
    clock.advance(DISPLAY_FRAME);
    engine.tick();

    // A later submit notices the dead thread; the exit is not instant.
    let started = std::time::Instant::now();
    while !engine.analysis_is_off_for_testing() {
        assert!(
            started.elapsed() < DEADLOCK_DEADLINE,
            "the engine never noticed its analysis thread died"
        );
        clock.advance(DISPLAY_FRAME);
        engine.tick();
        thread::yield_now();
    }

    clock.advance(DISPLAY_FRAME);
    assert!(
        tick_on_another_thread(&engine).is_ok(),
        "the tick waited on a dead analysis thread"
    );
    feed_pcm(&engine, 1);
    engine.reset_audio_history();
    assert!(engine.analysis_is_off_for_testing());
}
