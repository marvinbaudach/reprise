use super::*;
use crate::ui::now_playing::render_probe::{
    paint_cover, paint_ground, paint_texture, realized_panel, render_widget, set_appearance,
    settle, sheet_covers, sheet_path, solid_cover, split_cover, texture_bytes,
};
use crate::ui::style::color_math::relative_luminance;

#[test]
fn npp_19_the_wide_layer_keeps_the_former_footprint() {
    assert_eq!(SHADOW_OFFSET_Y, 12.0);
    assert!((SHADOW_SIGMA - 15.0 * 64.0 / 184.0).abs() < 1e-4);
    assert!(SHADOW_MARGIN as f32 >= 3.0 * SHADOW_SIGMA);
    // The cover sits SHADOW_MARGIN raster pixels inside the texture: 46 px
    // out to the left and above, less the 12 px the shadow is laid down.
    assert_eq!(shadow_rect(184.0, 184.0), (-46.0, -34.0, 276.0, 276.0));
}

/// The pixel `below` px under the middle of the cover's bottom edge, and the
/// ground at the same height in the left margin, far from any shadow.
fn shadow_and_ground(
    window: &libadwaita::ApplicationWindow,
    panel: &super::super::surface::NowPlayingPanel,
    below: f32,
) -> ([u8; 3], [u8; 3]) {
    let widgets = &panel.widgets;
    let cover = widgets
        .cover
        .compute_bounds(&widgets.stage)
        .expect("the cover has bounds");
    let rendered = render_widget(window, &widgets.stage);
    let y = (cover.y() + cover.height() + below).round() as i32;
    let x = (cover.x() + cover.width() / 2.0).round() as i32;
    (rendered.rgb_at(x, y), rendered.rgb_at(4, y))
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_red_cover_casts_a_red_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverShadowRedTest");
    set_appearance("dark");
    panel
        .widgets
        .shadow
        .set_cover(Some(&solid_cover([210, 28, 36])));
    set_appearance("dark");
    let (shadow, ground) = shadow_and_ground(&window, &panel, 20.0);
    set_appearance("default");
    window.close();

    assert!(
        shadow[0] > shadow[1] && shadow[0] > shadow[2],
        "the shadow under a red cover is not red: {shadow:?}"
    );
    assert!(
        relative_luminance(shadow) < relative_luminance(ground),
        "the shadow {shadow:?} is not darker than the ground {ground:?}"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_grey_cover_casts_a_neutral_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverShadowGreyTest");
    set_appearance("dark");
    panel
        .widgets
        .shadow
        .set_cover(Some(&solid_cover([120, 120, 120])));
    set_appearance("dark");
    let (shadow, ground) = shadow_and_ground(&window, &panel, 20.0);
    set_appearance("default");
    window.close();

    // The allowance is the ground's own spread: a neutral shadow over a
    // non-neutral ground inherits it.
    let spread = |colour: [u8; 3]| colour.iter().max().unwrap() - colour.iter().min().unwrap();
    assert!(
        spread(shadow) <= spread(ground).max(6),
        "the shadow under a grey cover is tinted: {shadow:?} on {ground:?}"
    );
    assert!(
        relative_luminance(shadow) < relative_luminance(ground),
        "the grey cover casts no shadow: {shadow:?} on {ground:?}"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_the_placeholder_keeps_a_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) =
        realized_panel("io.github.marvinbaudach.Reprise.CoverShadowPlaceholderTest");
    set_appearance("dark");
    panel.widgets.shadow.set_cover(None);
    set_appearance("dark");
    let (shadow, ground) = shadow_and_ground(&window, &panel, 20.0);
    set_appearance("default");
    window.close();

    assert!(
        relative_luminance(shadow) < relative_luminance(ground),
        "the placeholder lies on no shadow: {shadow:?} on {ground:?}"
    );
}

/// The pixel 20 px under the cover, the ground beside it, and the bytes of the
/// region the shadow's texture covers, from a render of the stage.
fn shadow_region(
    window: &libadwaita::ApplicationWindow,
    panel: &super::super::surface::NowPlayingPanel,
) -> ([u8; 3], [u8; 3], Vec<u8>) {
    let widgets = &panel.widgets;
    let area = widgets
        .shadow
        .widget()
        .compute_bounds(&widgets.stage)
        .expect("the shadow has bounds");
    let (x, y, width, height) = shadow_rect(area.width(), area.height());
    let rendered = render_widget(window, &widgets.stage);
    let region = (
        (area.x() + x).floor() as i32,
        (area.y() + y).floor() as i32,
        width.ceil() as i32,
        height.ceil() as i32,
    );
    let below = (area.y() + area.height() + 20.0).round() as i32;
    let middle = (area.x() + area.width() / 2.0).round() as i32;
    (
        rendered.rgb_at(middle, below),
        rendered.rgb_at(4, below),
        rendered.region_bytes(region),
    )
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_the_shadow_never_follows_the_music() {
    use reprise_core::playback::PlaybackState;

    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverShadowMusicTest");
    panel.set_transient_visibility(true);
    panel.set_song_visuals_enabled(true);
    panel.set_playback_state(PlaybackState::Playing);
    panel
        .widgets
        .shadow
        .set_cover(Some(&solid_cover([210, 28, 36])));

    let shadow = &panel.widgets.shadow;
    let before = texture_bytes(&shadow.texture_for_test().expect("a shadow texture"));
    let opacity_before = shadow.widget().opacity();
    // The shadow widget's own render is clipped to its 184 px allocation, and
    // the texture lies mostly outside it. So the stage is rendered, with the
    // bloom and the clouds hidden because they legitimately react to the
    // music, and the region the shadow's texture covers is compared.
    panel.widgets.bloom.widget().set_visible(false);
    panel.widgets.cloud.widget().set_visible(false);
    settle();
    let drawn_before = shadow_region(&window, &panel);
    for frame in 1..=40_i64 {
        panel
            .swell_pressure
            .set(if frame % 2 == 0 { 0.95 } else { 0.1 });
        panel.advance_swell(frame * 16_000);
    }
    let after = texture_bytes(&shadow.texture_for_test().expect("a shadow texture"));
    let opacity_after = shadow.widget().opacity();
    settle();
    let drawn_after = shadow_region(&window, &panel);
    window.close();

    assert_eq!(before, after, "the shadow texture changed with the music");
    assert_eq!(opacity_before, opacity_after);
    let (below, ground, _) = &drawn_before;
    assert!(
        relative_luminance(*below) < relative_luminance(*ground),
        "the render lacks the part of the shadow outside the widget: {below:?} on {ground:?}"
    );
    // Not `assert_eq!`: a failure would print two megabytes of pixels.
    assert!(
        drawn_before.2 == drawn_after.2,
        "the drawn shadow changed with the music"
    );
}

/// The wide layer is built from the cover's own pixels: two halves cast two
/// colours, each under its own side.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_two_coloured_cover_casts_both_colours() {
    gtk4::init().unwrap();
    let texture = split_cover([30, 70, 220], [235, 200, 30]);
    let shadow = shadow_texture_with(&texture, SHADOW_LIGHTNESS, 1.0, SHADOW_SIGMA)
        .expect("a shadow texture");
    let bytes = texture_bytes(&shadow);
    let edge = shadow.width() as usize;
    let pixel = |x: usize, y: usize| {
        let offset = (y * edge + x) * 4;
        [bytes[offset + 2], bytes[offset + 1], bytes[offset]]
    };
    let middle = edge / 2;
    let left = pixel(middle - 16, middle);
    let right = pixel(middle + 16, middle);
    assert!(
        left[2] > left[0],
        "the left half did not cast blue: {left:?}"
    );
    assert!(
        right[0] > right[2],
        "the right half did not cast yellow: {right:?}"
    );
}

/// Measurement, not a test: renders the shadow in four strengths, each on the
/// dark and the light ground of the default theme, for a human to look at.
/// The first column is today's black `0 12px 30px` at 0.42, which is this
/// builder at lightness 0. The contact shadow is the same builder with the
/// narrow sigma of `0 2px 6px`.
#[test]
#[ignore = "measurement: render with COVER_SHADOW_SHEET_PPM set"]
fn render_cover_shadow_sheet_ppm() {
    gtk4::init().expect("gtk");
    const TILE_WIDTH: i32 = 320;
    const TILE_HEIGHT: i32 = 330;
    const STRENGTHS: [(f64, f64); 4] = [(0.0, 0.42), (0.16, 0.55), (0.22, 0.60), (0.30, 0.70)];
    const CONTACT_SIGMA: f32 = 3.0 * 64.0 / 184.0;
    const CONTACT_OFFSET_DELTA: f32 = 2.0 - SHADOW_OFFSET_Y;

    let covers = sheet_covers();
    let appearances = ["dark", "light"];
    let sheet = gtk4::cairo::ImageSurface::create(
        gtk4::cairo::Format::ARgb32,
        TILE_WIDTH * STRENGTHS.len() as i32,
        TILE_HEIGHT * (covers.len() * appearances.len()) as i32,
    )
    .expect("shadow sheet");
    let cr = gtk4::cairo::Context::new(&sheet).expect("shadow sheet context");
    for (appearance, scheme) in appearances.into_iter().enumerate() {
        crate::ui::style::set_color_scheme(scheme);
        let ground = crate::ui::style::accent::sidebar_background_rgb();
        for (row, (label, texture)) in covers.iter().enumerate() {
            let row_index = (appearance * covers.len() + row) as i32;
            println!(
                "row {row_index}: {scheme}, {label}; columns are lightness/alpha {STRENGTHS:?}"
            );
            for (column, (lightness, alpha)) in STRENGTHS.into_iter().enumerate() {
                cr.save().expect("save");
                cr.translate(
                    f64::from(column as i32 * TILE_WIDTH),
                    f64::from(row_index * TILE_HEIGHT),
                );
                cr.rectangle(0.0, 0.0, f64::from(TILE_WIDTH), f64::from(TILE_HEIGHT));
                cr.clip();
                paint_ground(&cr, ground);
                let cover_x = f64::from(TILE_WIDTH - 184) / 2.0;
                let cover_y = 50.0;
                cr.translate(cover_x, cover_y);
                let wide = shadow_texture_with(texture, lightness, alpha, SHADOW_SIGMA)
                    .expect("wide shadow");
                paint_texture(&cr, &wide, shadow_rect(184.0, 184.0));
                let contact =
                    shadow_texture_with(texture, 0.0, 0.42, CONTACT_SIGMA).expect("contact shadow");
                let (x, y, width, height) = shadow_rect(184.0, 184.0);
                paint_texture(&cr, &contact, (x, y + CONTACT_OFFSET_DELTA, width, height));
                cr.translate(-cover_x, -cover_y);
                paint_cover(&cr, texture, cover_x, cover_y);
                cr.restore().expect("restore");
            }
        }
    }
    crate::ui::style::set_color_scheme("default");
    drop(cr);
    let path = sheet_path("COVER_SHADOW_SHEET_PPM", "target/cover-shadow.ppm");
    crate::ui::cover_glow::tests::write_ppm(sheet, &path);
    println!("wrote {path}");
}
