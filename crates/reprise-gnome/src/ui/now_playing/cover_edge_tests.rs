use gtk4::prelude::*;

use crate::ui::now_playing::render_probe::{
    paint_cover, paint_ground, realized_panel, render_widget, set_appearance, settle, sheet_covers,
    sheet_path, solid_cover,
};
use crate::ui::style::color_math::{parse_hex_rgb, relative_luminance};
use crate::ui::style::theme::Theme;

/// The cover's outermost pixel on its top edge and a pixel 4 px inside it.
fn ring_and_inside(
    window: &libadwaita::ApplicationWindow,
    panel: &super::surface::NowPlayingPanel,
) -> ([u8; 3], [u8; 3]) {
    let widgets = &panel.widgets;
    let cover = widgets
        .cover
        .compute_bounds(&widgets.stage)
        .expect("the cover has bounds");
    let rendered = render_widget(window, &widgets.stage);
    let x = (cover.x() + cover.width() / 2.0).round() as i32;
    let top = cover.y().round() as i32;
    (rendered.rgb_at(x, top), rendered.rgb_at(x, top + 4))
}

/// The contour's own box, found by its class: it is no field of the panel.
fn edge_box(panel: &super::surface::NowPlayingPanel) -> gtk4::Widget {
    let mut pending = vec![panel.widgets.stage.clone().upcast::<gtk4::Widget>()];
    while let Some(widget) = pending.pop() {
        if widget.has_css_class("reprise-now-playing-cover-edge") {
            return widget;
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            pending.push(next);
        }
    }
    panic!("the cover has a contour box");
}

/// The pixel directly below the middle of the cover's bottom edge: the
/// contour's outer ring, over the shadow.
fn outside_bottom(
    window: &libadwaita::ApplicationWindow,
    panel: &super::surface::NowPlayingPanel,
) -> [u8; 3] {
    let widgets = &panel.widgets;
    let cover = widgets
        .cover
        .compute_bounds(&widgets.stage)
        .expect("the cover has bounds");
    let rendered = render_widget(window, &widgets.stage);
    let x = (cover.x() + cover.width() / 2.0).round() as i32;
    let bottom = (cover.y() + cover.height()).round() as i32;
    rendered.rgb_at(x, bottom)
}

/// The outer ring with the contour shown and with it hidden.
fn outer_ring_with_and_without(
    window: &libadwaita::ApplicationWindow,
    panel: &super::surface::NowPlayingPanel,
) -> ([u8; 3], [u8; 3]) {
    let edge = edge_box(panel);
    let shown = outside_bottom(window, panel);
    edge.set_visible(false);
    settle();
    let hidden = outside_bottom(window, panel);
    edge.set_visible(true);
    (shown, hidden)
}

fn rule_body<'a>(css: &'a str, selector: &str) -> &'a str {
    let start = css.find(selector).expect("the rule exists");
    let rest = &css[start..];
    let open = rest.find('{').expect("the rule has a body");
    let close = rest.find('}').expect("the rule closes");
    &rest[open + 1..close]
}

#[test]
fn npp_20_the_contour_is_static() {
    let css = super::surface_css::css();
    let body = rule_body(&css, ".reprise-now-playing-cover-edge");
    assert!(!body.contains("transition"));
    assert!(!body.contains("animation"));
    assert!(body.contains("border: 1px solid alpha(@sidebar_fg_color, 0.16)"));
    assert!(body.contains("box-shadow: 0 0 0 1px alpha(@sidebar_bg_color, 0.40)"));
    for source in [
        include_str!("cover_shadow.rs"),
        include_str!("now_playing_head.rs"),
    ] {
        for reading in ["pressure", "swell", "kick"] {
            assert!(
                !source.to_lowercase().contains(reading),
                "the cover's shadow and contour take no `{reading}` reading"
            );
        }
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_20_a_black_cover_shows_a_light_contour_on_a_dark_panel() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverEdgeBlackTest");
    set_appearance("dark");
    panel
        .widgets
        .cover
        .set_paintable(Some(&solid_cover([0, 0, 0])));
    set_appearance("dark");
    let (ring, inside) = ring_and_inside(&window, &panel);
    let (shown, hidden) = outer_ring_with_and_without(&window, &panel);
    set_appearance("default");
    window.close();

    assert!(
        relative_luminance(ring) > relative_luminance(inside),
        "the outermost pixel {ring:?} is not lighter than {inside:?}"
    );
    // The panel's foreground at 16 % over the black cover pixel.
    let foreground = parse_hex_rgb(Theme::DEFAULT.palette().fg).expect("palette foreground");
    for (channel, tone) in ring.into_iter().zip(foreground) {
        let expected = (f64::from(tone) * 0.16).round() as u8;
        assert!(
            channel.abs_diff(expected) <= 2,
            "the outermost pixel {ring:?} is not the foreground {foreground:?} at 16 %"
        );
    }
    assert!(
        relative_luminance(shown) > relative_luminance(hidden),
        "the outer ring {shown:?} is not lighter than the bare shadow {hidden:?}"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_20_a_white_cover_shows_a_dark_contour_on_a_light_panel() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverEdgeWhiteTest");
    set_appearance("light");
    panel
        .widgets
        .cover
        .set_paintable(Some(&solid_cover([255, 255, 255])));
    set_appearance("light");
    let (ring, inside) = ring_and_inside(&window, &panel);
    let (shown, hidden) = outer_ring_with_and_without(&window, &panel);
    set_appearance("default");
    window.close();

    assert!(
        relative_luminance(ring) < relative_luminance(inside),
        "the outermost pixel {ring:?} is not darker than {inside:?}"
    );
    assert!(
        relative_luminance(shown) > relative_luminance(hidden),
        "the outer ring {shown:?} is not lighter than the bare shadow {hidden:?}"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_20_the_contour_lies_over_external_artwork_too() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = realized_panel("io.github.marvinbaudach.Reprise.CoverEdgeExternalTest");
    set_appearance("dark");
    let stack = panel
        .widgets
        .cover
        .ancestor(gtk4::Stack::static_type())
        .and_downcast::<gtk4::Stack>()
        .expect("the cover lives in the cover stack");
    let external = stack
        .child_by_name("external")
        .and_downcast::<gtk4::Box>()
        .expect("the stack has an external page");
    let artwork = gtk4::Picture::for_paintable(&solid_cover([0, 0, 0]));
    artwork.set_hexpand(true);
    artwork.set_vexpand(true);
    external.append(&artwork);
    stack.set_visible_child_name("external");
    set_appearance("dark");
    let widgets = &panel.widgets;
    let cover = external
        .compute_bounds(&widgets.stage)
        .expect("the external cover has bounds");
    let rendered = render_widget(&window, &widgets.stage);
    let x = (cover.x() + cover.width() / 2.0).round() as i32;
    let top = cover.y().round() as i32;
    let (ring, inside) = (rendered.rgb_at(x, top), rendered.rgb_at(x, top + 4));
    set_appearance("default");
    window.close();

    assert!(
        relative_luminance(ring) > relative_luminance(inside),
        "the outermost pixel {ring:?} of external artwork is not lighter than {inside:?}"
    );
}

/// Measurement, not a test: composes the contour in four strengths on the dark
/// and the light ground of the default theme, in Cairo with the same two
/// strokes the CSS draws (the foreground tone inside the cover's edge, the
/// ground tone directly outside it). The display tests above are what prove
/// the real CSS. The first column is no contour at all.
#[test]
#[ignore = "measurement: render with COVER_CONTOUR_SHEET_PPM set"]
fn render_cover_contour_sheet_ppm() {
    use crate::ui::style::{color_math::parse_hex_rgb, theme::Theme};

    gtk4::init().expect("gtk");
    const TILE_WIDTH: i32 = 320;
    const TILE_HEIGHT: i32 = 280;
    const OUTER_ALPHA: f64 = 0.40;
    // Inner alpha per column; `None` is no contour at all.
    const STRENGTHS: [Option<f64>; 4] = [None, Some(0.10), Some(0.16), Some(0.24)];
    const EDGE: f64 = 184.0;
    const RADIUS: f64 = 12.0;

    let covers = sheet_covers();
    let appearances = ["dark", "light"];
    let sheet = gtk4::cairo::ImageSurface::create(
        gtk4::cairo::Format::ARgb32,
        TILE_WIDTH * STRENGTHS.len() as i32,
        TILE_HEIGHT * (covers.len() * appearances.len()) as i32,
    )
    .expect("contour sheet");
    let cr = gtk4::cairo::Context::new(&sheet).expect("contour sheet context");
    let rounded = |cr: &gtk4::cairo::Context, x: f64, y: f64, edge: f64, radius: f64| {
        use std::f64::consts::{FRAC_PI_2, PI};
        cr.new_sub_path();
        cr.arc(x + edge - radius, y + radius, radius, -FRAC_PI_2, 0.0);
        cr.arc(x + edge - radius, y + edge - radius, radius, 0.0, FRAC_PI_2);
        cr.arc(x + radius, y + edge - radius, radius, FRAC_PI_2, PI);
        cr.arc(x + radius, y + radius, radius, PI, PI + FRAC_PI_2);
        cr.close_path();
    };
    for (appearance, scheme) in appearances.into_iter().enumerate() {
        crate::ui::style::set_color_scheme(scheme);
        let palette = if appearance == 0 {
            Theme::DEFAULT.palette()
        } else {
            Theme::DEFAULT.light_palette()
        };
        let ground = crate::ui::style::accent::sidebar_background_rgb();
        let foreground = parse_hex_rgb(palette.fg).expect("palette foreground");
        let colour = |cr: &gtk4::cairo::Context, rgb: [u8; 3], alpha: f64| {
            cr.set_source_rgba(
                f64::from(rgb[0]) / 255.0,
                f64::from(rgb[1]) / 255.0,
                f64::from(rgb[2]) / 255.0,
                alpha,
            );
        };
        for (row, (label, texture)) in covers.iter().enumerate() {
            let row_index = (appearance * covers.len() + row) as i32;
            println!("row {row_index}: {scheme}, {label}; columns are inner alpha {STRENGTHS:?}");
            for (column, strength) in STRENGTHS.into_iter().enumerate() {
                cr.save().expect("save");
                cr.translate(
                    f64::from(column as i32 * TILE_WIDTH),
                    f64::from(row_index * TILE_HEIGHT),
                );
                cr.rectangle(0.0, 0.0, f64::from(TILE_WIDTH), f64::from(TILE_HEIGHT));
                cr.clip();
                paint_ground(&cr, ground);
                let x = f64::from(TILE_WIDTH - 184) / 2.0;
                let y = 50.0;
                paint_cover(&cr, texture, x, y);
                if let Some(inner) = strength {
                    // The ground tone directly outside the cover's edge.
                    cr.set_line_width(1.0);
                    colour(&cr, ground, OUTER_ALPHA);
                    rounded(&cr, x - 0.5, y - 0.5, EDGE + 1.0, RADIUS + 0.5);
                    cr.stroke().expect("outer stroke");
                    // The foreground tone on the cover's own outermost pixel.
                    colour(&cr, foreground, inner);
                    rounded(&cr, x + 0.5, y + 0.5, EDGE - 1.0, RADIUS - 0.5);
                    cr.stroke().expect("inner stroke");
                }
                cr.restore().expect("restore");
            }
        }
    }
    crate::ui::style::set_color_scheme("default");
    drop(cr);
    let path = sheet_path("COVER_CONTOUR_SHEET_PPM", "target/cover-contour.ppm");
    crate::ui::cover_glow::tests::write_ppm(sheet, &path);
    println!("wrote {path}");
}
