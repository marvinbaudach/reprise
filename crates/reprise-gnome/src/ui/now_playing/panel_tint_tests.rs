use super::*;

const RED_MEAN: [f64; 3] = [0.55, 0.02, 0.03];
const GREY_MEAN: [f64; 3] = [0.30, 0.30, 0.30];

fn plain() -> [u8; 3] {
    crate::ui::style::accent::sidebar_background_rgb()
}

#[test]
fn npp_21_the_cast_is_painted_not_restyled() {
    let source = include_str!("panel_tint.rs");
    assert!(
        !source.contains("CssProvider"),
        "a provider reload restyles the whole window; the cast is painted"
    );
    assert!(!source.contains("load_from"));
}

#[test]
fn npp_21_a_cover_without_a_cast_leaves_the_ground_alone() {
    let tint = PanelTint::new();
    assert_eq!(tint.ground(), plain());
    tint.set_mean_for_test(GREY_MEAN);
    assert_eq!(tint.ground(), plain());
    assert_eq!(tint.cast_over_plain(), None);
}

#[test]
fn npp_21_a_coloured_cover_leans_the_ground_towards_it() {
    let tint = PanelTint::new();
    tint.set_mean_for_test(RED_MEAN);
    let ground = tint.ground();
    assert_ne!(ground, plain());
    assert!(ground[0] > ground[2], "{ground:?} does not lean red");
    assert_eq!(tint.cast_over_plain(), Some(ground));
}

#[test]
fn npp_21_the_tint_state_rests_with_the_backdrop() {
    let tint = PanelTint::new();
    tint.set_mean_for_test(RED_MEAN);
    tint.set_resting(true);
    assert_eq!(tint.ground(), plain());
    tint.set_resting(false);
    assert_ne!(tint.ground(), plain());
}

#[test]
fn npp_21_the_same_cover_delivered_again_starts_no_fade() {
    let tint = PanelTint::new();
    tint.set_mean_for_test(RED_MEAN);
    assert!(!tint.fade_requested_for_test(RED_MEAN));
    assert!(!tint.fade_requested_for_test([0.5502, 0.0201, 0.0301]));
    assert!(tint.fade_requested_for_test(GREY_MEAN));
}

#[test]
fn npp_21_the_mean_of_nothing_is_no_cast() {
    assert!(same_mean(NO_CAST, NO_CAST));
    assert!(!same_mean(NO_CAST, RED_MEAN));
}

mod display {
    use super::*;
    use crate::ui::now_playing::render_probe::{
        realized_panel, render_widget, set_appearance, settle, solid_cover,
    };
    use crate::ui::podcasts::source_image::ArtworkStage;
    use crate::ui::style::color_math::relative_luminance;
    use std::time::Duration;

    /// Longer than the Ambient fade, so a cast has arrived.
    const FADE_SETTLED: Duration = Duration::from_millis(700);
    /// Where the list ground is read: left of any row, well below the head.
    const LIST_SAMPLE_X: i32 = 3;
    const LIST_SAMPLE_DEPTH: f32 = 60.0;

    /// Waits until the cast has finished moving towards `mean`, which is when
    /// the ground is the one `mean` names and no earlier. Without animations
    /// that is at once.
    fn settle_cast(tint: &PanelTint, mean: [f64; 3]) -> bool {
        crate::ui::test_settle::settle_until(FADE_SETTLED, || {
            same_mean(tint.to.get(), mean) && tint.progress.get() >= 1.0
        })
    }

    fn start_visuals(panel: &crate::ui::now_playing::surface::NowPlayingPanel) {
        panel.set_transient_visibility(true);
        panel.set_song_visuals_enabled(true);
        settle();
    }

    fn list_ground(
        window: &libadwaita::ApplicationWindow,
        panel: &crate::ui::now_playing::surface::NowPlayingPanel,
    ) -> [u8; 3] {
        let widgets = &panel.widgets;
        let list = widgets
            .tab_stack
            .compute_bounds(&widgets.stage)
            .expect("the tab content has bounds");
        let y = (list.y() + LIST_SAMPLE_DEPTH).round() as i32;
        render_widget(window, &widgets.stage).rgb_at(LIST_SAMPLE_X, y)
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_a_red_cover_tints_the_list_ground() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.GroundTintRedTest");
        set_appearance("dark");
        // The dark ground, read while the pixels are rendered under it.
        let plain_ground = crate::ui::style::accent::sidebar_background_rgb();
        start_visuals(&panel);
        let plain = list_ground(&window, &panel);
        let cover = solid_cover([200, 30, 40]);
        panel.widgets.tint.set_cover(Some(&cover));
        let arrived = settle_cast(&panel.widgets.tint, mean_of(&cover).unwrap());
        let tinted = list_ground(&window, &panel);
        set_appearance("default");
        window.close();

        assert!(arrived, "the cast never arrived");
        assert_eq!(plain, plain_ground);
        assert!(
            tinted[0] > tinted[1] && tinted[0] > tinted[2],
            "the ground under a red cover is not red: {tinted:?}"
        );
        let difference = (relative_luminance(tinted) - relative_luminance(plain)).abs();
        assert!(
            difference < 0.01,
            "the cast moved luminance by {difference}"
        );
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_a_grey_cover_leaves_the_ground_alone() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.GroundTintGreyTest");
        set_appearance("dark");
        let plain = crate::ui::style::accent::sidebar_background_rgb();
        start_visuals(&panel);
        let cover = solid_cover([120, 120, 120]);
        panel.widgets.tint.set_cover(Some(&cover));
        let arrived = settle_cast(&panel.widgets.tint, mean_of(&cover).unwrap());
        let ground = list_ground(&window, &panel);
        set_appearance("default");
        window.close();

        assert!(arrived, "the cast never arrived");
        assert_eq!(ground, plain);
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_the_cast_rests_with_the_backdrop() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.GroundTintRestTest");
        set_appearance("dark");
        let plain = crate::ui::style::accent::sidebar_background_rgb();
        let settings = gtk4::Settings::default().unwrap();
        let animations_were_enabled = settings.is_gtk_enable_animations();
        settings.set_gtk_enable_animations(true);
        start_visuals(&panel);
        let cover = solid_cover([200, 30, 40]);
        panel.widgets.tint.set_cover(Some(&cover));
        let arrived = settle_cast(&panel.widgets.tint, mean_of(&cover).unwrap());
        let live = list_ground(&window, &panel);
        panel.set_song_visuals_enabled(false);
        // The cast leaves by the same cross-fade it arrived by, not by a snap.
        let leaving = panel.widgets.tint.ground();
        let left = settle_cast(&panel.widgets.tint, NO_CAST);
        let resting = list_ground(&window, &panel);
        settings.set_gtk_enable_animations(animations_were_enabled);
        set_appearance("default");
        window.close();

        assert!(arrived && left, "the cast never arrived or never left");
        assert_ne!(live, plain);
        assert_ne!(leaving, plain, "the cast snapped away instead of fading");
        assert_eq!(resting, plain);
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_the_scrim_ends_in_the_tinted_ground() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.GroundTintScrimTest");
        set_appearance("dark");
        let plain = crate::ui::style::accent::sidebar_background_rgb();
        start_visuals(&panel);
        let cover = solid_cover([200, 30, 40]);
        panel
            .widgets
            .cloud
            .set_cover(Some(&cover), 1, ArtworkStage::Primary);
        panel.widgets.tint.set_cover(Some(&cover));
        panel.widgets.cloud.set_frame_time(1_000_000);
        let arrived = settle_cast(&panel.widgets.tint, mean_of(&cover).unwrap());
        let rendered = render_widget(&window, &panel.widgets.stage);
        let band = crate::ui::style::tokens::NOW_PLAYING_ARTWORK_BAND;
        // Beyond the left fade, which is nearly opaque at the edge and would
        // hide the vertical scrim's own end colour.
        let fade_width = crate::ui::style::tokens::NOW_PLAYING_LEFT_FADE_SHARE
            * f64::from(panel.widgets.cloud.widget().width());
        let x = fade_width.ceil() as i32 + 2;
        let last_of_band = rendered.rgb_at(x, band - 1);
        let first_below = rendered.rgb_at(x, band);
        set_appearance("default");
        window.close();

        assert!(arrived, "the cast never arrived");
        for (inside, below) in last_of_band.into_iter().zip(first_below) {
            assert!(
                inside.abs_diff(below) <= 2,
                "a step at the band's edge: {last_of_band:?} over {first_below:?}"
            );
        }
        assert_ne!(
            first_below, plain,
            "the ground below the band carries no cast to match"
        );
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_the_cast_keeps_the_stage_hairline() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) =
            realized_panel("io.github.marvinbaudach.Reprise.GroundTintHairlineTest");
        set_appearance("dark");
        start_visuals(&panel);
        let widgets = &panel.widgets;
        let list = widgets
            .tab_stack
            .compute_bounds(&widgets.stage)
            .expect("the tab content has bounds");
        let y = (list.y() + LIST_SAMPLE_DEPTH).round() as i32;
        let before = render_widget(&window, &widgets.stage).rgb_at(0, y);
        let cover = solid_cover([200, 30, 40]);
        widgets.tint.set_cover(Some(&cover));
        let arrived = settle_cast(&widgets.tint, mean_of(&cover).unwrap());
        let after = render_widget(&window, &widgets.stage).rgb_at(0, y);
        set_appearance("default");
        window.close();

        assert!(arrived, "the cast never arrived");
        assert_eq!(before, after, "the cast painted over the hairline");
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn npp_21_a_cover_change_cross_fades_and_switches_hard_without_animations() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.GroundTintFadeTest");
        set_appearance("dark");
        start_visuals(&panel);
        let settings = gtk4::Settings::default().unwrap();
        let animations_were_enabled = settings.is_gtk_enable_animations();
        let plain = crate::ui::style::accent::sidebar_background_rgb();

        // Where the red cover's fade ends, from a tint with no host to fade
        // in: it snaps.
        let red = solid_cover([200, 30, 40]);
        let reference = PanelTint::new();
        reference.set_cover(Some(&red));
        let target = reference.ground();

        settings.set_gtk_enable_animations(true);
        panel.widgets.tint.set_cover(Some(&red));
        let at_start = panel.widgets.tint.ground();
        // Partway: neither the old ground nor the new one. A one-frame snap
        // never shows such a ground.
        let moving = crate::ui::test_settle::settle_until(FADE_SETTLED, || {
            let ground = panel.widgets.tint.ground();
            ground != plain && ground != target
        });
        let arrived = settle_cast(&panel.widgets.tint, mean_of(&red).unwrap());
        let arrived_ground = panel.widgets.tint.ground();

        settings.set_gtk_enable_animations(false);
        panel
            .widgets
            .tint
            .set_cover(Some(&solid_cover([30, 60, 210])));
        let hard = panel.widgets.tint.ground();
        settle();
        settings.set_gtk_enable_animations(animations_were_enabled);
        set_appearance("default");
        window.close();

        assert_eq!(at_start, plain, "the fade starts from the old ground");
        assert!(moving, "the ground never showed a value between the two");
        assert!(arrived, "the cast never arrived");
        assert_ne!(target, plain);
        assert_eq!(arrived_ground, target);
        assert!(
            hard[2] > hard[0],
            "without animations the blue cast is there at once: {hard:?}"
        );
    }
}

/// Measurement, not a test: the ground a cover would cast, in four columns on
/// the dark and the light ground of the default theme. The first column is the
/// cover on today's plain ground, so each row carries its own control arm; the
/// others are the plain ground with the cast at chroma cap 0.02, 0.035 and
/// 0.05, each with the cover's thumbnail and a line of the panel's text.
#[test]
#[ignore = "measurement: render with COVER_TINT_SHEET_PPM set"]
fn render_ground_tint_sheet_ppm() {
    use crate::ui::now_playing::render_probe::{
        paint_ground, paint_texture, sheet_covers, sheet_path,
    };
    use crate::ui::style::color_math::parse_hex_rgb;
    use crate::ui::style::theme::Theme;

    gtk4::init().expect("gtk");
    const TILE_WIDTH: i32 = 300;
    const TILE_HEIGHT: i32 = 260;
    const THUMBNAIL: f64 = 120.0;
    const CAPS: [Option<f64>; 4] = [None, Some(0.02), Some(0.035), Some(0.05)];

    let covers = sheet_covers();
    let appearances = ["dark", "light"];
    let sheet = gtk4::cairo::ImageSurface::create(
        gtk4::cairo::Format::ARgb32,
        TILE_WIDTH * CAPS.len() as i32,
        TILE_HEIGHT * (covers.len() * appearances.len()) as i32,
    )
    .expect("tint sheet");
    let cr = gtk4::cairo::Context::new(&sheet).expect("tint sheet context");
    for (appearance, scheme) in appearances.into_iter().enumerate() {
        crate::ui::style::set_color_scheme(scheme);
        let palette = if appearance == 0 {
            Theme::DEFAULT.palette()
        } else {
            Theme::DEFAULT.light_palette()
        };
        let plain = crate::ui::style::accent::sidebar_background_rgb();
        let foreground = parse_hex_rgb(palette.fg).expect("palette foreground");
        for (row, (label, texture)) in covers.iter().enumerate() {
            let row_index = (appearance * covers.len() + row) as i32;
            let mean = mean_of(texture).unwrap_or(NO_CAST);
            let mean = Rgb {
                r: from_linear(mean[0]),
                g: from_linear(mean[1]),
                b: from_linear(mean[2]),
            };
            println!("row {row_index}: {scheme}, {label}; columns are plain, then cap {CAPS:?}");
            for (column, cap) in CAPS.into_iter().enumerate() {
                let ground = cap.map_or(plain, |cap| {
                    let tinted = ground_tint(
                        mean,
                        Rgb {
                            r: plain[0],
                            g: plain[1],
                            b: plain[2],
                        },
                        cap,
                    );
                    [tinted.r, tinted.g, tinted.b]
                });
                cr.save().expect("save");
                cr.translate(
                    f64::from(column as i32 * TILE_WIDTH),
                    f64::from(row_index * TILE_HEIGHT),
                );
                cr.rectangle(0.0, 0.0, f64::from(TILE_WIDTH), f64::from(TILE_HEIGHT));
                cr.clip();
                paint_ground(&cr, ground);
                let x = (f64::from(TILE_WIDTH) - THUMBNAIL) / 2.0;
                paint_texture(
                    &cr,
                    texture,
                    (x as f32, 30.0, THUMBNAIL as f32, THUMBNAIL as f32),
                );
                cr.set_source_rgb(
                    f64::from(foreground[0]) / 255.0,
                    f64::from(foreground[1]) / 255.0,
                    f64::from(foreground[2]) / 255.0,
                );
                cr.set_font_size(15.0);
                cr.move_to(x, 190.0);
                cr.show_text("Title of the track").expect("title");
                cr.set_font_size(12.0);
                cr.move_to(x, 212.0);
                cr.show_text("Artist - Album").expect("subtitle");
                cr.restore().expect("restore");
            }
        }
    }
    crate::ui::style::set_color_scheme("default");
    drop(cr);
    let path = sheet_path("COVER_TINT_SHEET_PPM", "target/cover-tint.ppm");
    crate::ui::cover_glow::tests::write_ppm(sheet, &path);
    println!("wrote {path}");
}
