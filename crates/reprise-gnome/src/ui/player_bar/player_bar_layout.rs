//! Widget construction for the full-width Library player bar.

use gtk4::{pango, prelude::*};
use libadwaita as adw;
use libadwaita::prelude::*;

use super::cover_loader::CoverLoader;
use super::strings;
use super::transport_glyph::{Glyph, TransportGlyph};
use super::{ICON_NEXT, ICON_PREVIOUS, ICON_REPEAT_ALL, ICON_SHUFFLE};
use crate::ui::cover_lift::CoverLift;
use crate::ui::playing_links;
use crate::ui::style::buttons;

pub(in crate::ui) const VOLUME_MIN: f64 = 0.0;
pub(in crate::ui) const VOLUME_MAX: f64 = 1.0;
const VOLUME_STEP: f64 = 0.05;
const VOLUME_DEFAULT: f64 = 1.0;

const COVER_PIXEL_SIZE: i32 = 56;
const BAR_HEIGHT: i32 = 86;
// The info zone also owns a 12 px leading margin. Keep its requested content
// width below 300 so the complete 1,170 px three-zone layout fits inside a
// 1,200 px decorated window without a transient two-pixel overflow.
const START_ZONE_WIDTH: i32 = 288;
const END_ZONE_WIDTH: i32 = 250;
const CENTER_ZONE_MAX_WIDTH: i32 = 620;
const NARROW_BREAKPOINT_WIDTH: i32 = 900;
const NARROW_START_ZONE_WIDTH: i32 = 160;
const NARROW_END_ZONE_WIDTH: i32 = 172;
const TRACK_INFO_MAX_WIDTH: i32 = 220;
const NARROW_TRACK_INFO_MAX_WIDTH: i32 = 84;
const VOLUME_SLIDER_WIDTH: i32 = 80;
const PLAY_BUTTON_SIZE: i32 = 44;
const TRACK_LABEL_MAX_CHARS: i32 = 22;

const ZERO_TIME_LABEL: &str = "0:00";
const ZONE_SPACING: i32 = 8;

const COVER_CSS_CLASS: &str = "player-bar-cover";
const PLAY_CSS_CLASS: &str = "player-bar-play";
const SURFACE_CSS_CLASS: &str = "player-bar-surface";
/// CSS class on the transport button row, targeted by the hover-highlight rules.
const TRANSPORT_ROW_CSS_CLASS: &str = "player-bar-transport";
pub(in crate::ui) const LIVE_BADGE_CLASS: &str = "player-bar-live-badge";
pub(in crate::ui) const LIVE_DOT_CLASS: &str = "player-bar-live-dot";
pub(in crate::ui) const LIVE_DOT_PULSING_CLASS: &str = "pulsing";
const LIVE_LABEL_CLASS: &str = "player-bar-live-label";
/// CSS class on the volume scale, toggled on hover to reveal the knob.
const VOLUME_SCALE_CSS_CLASS: &str = "player-bar-volume";
/// CSS class added/removed by the hover controller to show the volume knob.
pub(in crate::ui) const KNOB_VISIBLE_CSS_CLASS: &str = "knob-visible";

const ICON_VOLUME_HIGH: &str = "audio-volume-high-symbolic";

pub(in crate::ui) struct PlayerBarWidgets {
    pub(in crate::ui) root: gtk4::Box,
    #[cfg(test)]
    pub(in crate::ui) center_box: gtk4::CenterBox,
    #[cfg(test)]
    pub(in crate::ui) info_box: gtk4::Box,
    pub(in crate::ui) cover: gtk4::Image,
    pub(in crate::ui) cover_button: gtk4::Button,
    pub(in crate::ui) cover_lift: CoverLift,
    pub(in crate::ui) title_label: gtk4::Label,
    pub(in crate::ui) title_button: gtk4::Button,
    pub(in crate::ui) artist_label: gtk4::Label,
    pub(in crate::ui) artist_button: gtk4::Button,
    pub(in crate::ui) shuffle_button: gtk4::ToggleButton,
    pub(in crate::ui) prev_button: gtk4::Button,
    pub(in crate::ui) play_pause_button: gtk4::Button,
    pub(super) play_glyph: TransportGlyph,
    pub(in crate::ui) next_button: gtk4::Button,
    pub(in crate::ui) repeat_button: gtk4::ToggleButton,
    pub(in crate::ui) play_next_episode_button: gtk4::Button,
    pub(in crate::ui) retry_external_button: gtk4::Button,
    pub(in crate::ui) position_label: gtk4::Label,
    pub(in crate::ui) duration_label: gtk4::Label,
    pub(in crate::ui) streaming_status_label: gtk4::Label,
    pub(in crate::ui) progress_stack: gtk4::Stack,
    #[cfg(test)]
    pub(in crate::ui) live_badge: gtk4::Box,
    pub(in crate::ui) live_dot: gtk4::Box,
    #[cfg(test)]
    pub(in crate::ui) live_label: gtk4::Label,
    pub(in crate::ui) live_station_label: gtk4::Label,
    pub(in crate::ui) waveform: super::waveform_seek::WaveformSeek,
    pub(in crate::ui) legend: super::seek_legend::SeekLegend,
    /// Keeps the transport row centered while contextual actions appear to
    /// its right. `GtkSizeGroup` stops aligning when its last owner is dropped.
    pub(in crate::ui) transport_alignment: gtk4::SizeGroup,
    /// Kept alive with the widgets: a `GtkSizeGroup` that nothing holds stops
    /// aligning, and the legend would slide out from under the bar.
    pub(in crate::ui) time_alignment: gtk4::SizeGroup,
    pub(in crate::ui) volume_icon: gtk4::Button,
    pub(in crate::ui) volume_scale: gtk4::Scale,
    pub(in crate::ui) sleep_timer: super::sleep_timer_button::SleepTimerButton,
}

pub(in crate::ui) fn build() -> PlayerBarWidgets {
    // A freshly built bar has nothing loaded, so it starts in exactly the
    // state `clear_track` returns it to (`PLAY-12`).
    let link_labels = playing_links::idle_player_bar_labels();
    // — Cover —
    let cover = gtk4::Image::new();
    cover.set_pixel_size(COVER_PIXEL_SIZE);
    cover.add_css_class(COVER_CSS_CLASS);
    CoverLoader::set_placeholder(&cover);
    let cover_button = gtk4::Button::builder()
        .child(&cover)
        .has_frame(false)
        .tooltip_text(strings::text(link_labels.cover))
        .build();
    cover_button.update_property(&[gtk4::accessible::Property::Label(&strings::text(
        link_labels.cover,
    ))]);
    cover_button.set_halign(gtk4::Align::Center);
    cover_button.set_valign(gtk4::Align::Center);
    let cover_lift = CoverLift::new(&cover_button, COVER_PIXEL_SIZE);

    // — Track labels —
    let title_label = build_track_label();
    title_label.add_css_class("player-bar-title");

    let artist_label = build_track_label();
    artist_label.add_css_class("player-bar-artist");

    // Title row: the title alone. The running state lives on the play/pause
    // button (NAV-10b) — a second animated marker here doubles the track
    // list's on every view where the running track is visible.
    let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    title_row.append(&title_label);
    title_row.set_valign(gtk4::Align::Center);
    let title_button = gtk4::Button::builder()
        .child(&title_row)
        .has_frame(false)
        .tooltip_text(strings::text(link_labels.title))
        .build();
    title_button.update_property(&[gtk4::accessible::Property::Label(&strings::text(
        link_labels.title,
    ))]);
    // Wrapped in a row for the same reason the title is: a `GtkButton` centres
    // a bare child, which put the artist seven pixels right of the title above
    // it — the label's own `halign: Start` does not survive that. Filling the
    // button with a box and letting the label start inside it is what makes
    // the two line up.
    let artist_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    artist_row.append(&artist_label);
    artist_row.set_valign(gtk4::Align::Center);
    let artist_button = gtk4::Button::builder()
        .child(&artist_row)
        .has_frame(false)
        .tooltip_text(strings::text(link_labels.subtitle))
        .build();

    let track_box = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    track_box.append(&title_button);
    track_box.append(&artist_button);
    track_box.set_valign(gtk4::Align::Center);
    let track_info_clamp = adw::Clamp::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .maximum_size(TRACK_INFO_MAX_WIDTH)
        .tightening_threshold(TRACK_INFO_MAX_WIDTH)
        .child(&track_box)
        .build();
    track_info_clamp.set_hexpand(true);

    // — Start zone (cover + track info) —
    let info_box = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    info_box.set_margin_start(12);
    info_box.append(cover_lift.widget());
    info_box.append(&track_info_clamp);
    info_box.set_valign(gtk4::Align::Center);
    info_box.set_width_request(START_ZONE_WIDTH);

    // — Transport controls —
    // Shuffle and Repeat are both toggles, so both speak the one `:checked`
    // state language from `style::buttons` (BTN-2) — Repeat's three modes ride
    // on top of it via the icon swap in `set_repeat_indicator`.
    let shuffle_button = transport_toggle(ICON_SHUFFLE, strings::SHUFFLE);
    let prev_button = transport_button(ICON_PREVIOUS, strings::TOOLTIP_PREVIOUS);
    prev_button.set_sensitive(false);
    // The play/pause control is the accent-glow focal point of the bar and the
    // primary tier of BTN-3: it may react more visibly than its neighbours.
    let play_glyph = TransportGlyph::new(Glyph::Play);
    let play_pause_button = gtk4::Button::builder().child(play_glyph.widget()).build();
    play_pause_button.set_tooltip_text(Some(&strings::text(strings::TOOLTIP_PLAY)));
    play_pause_button.update_property(&[gtk4::accessible::Property::Label(&strings::text(
        strings::TOOLTIP_PLAY,
    ))]);
    play_pause_button.set_valign(gtk4::Align::Center);
    play_pause_button.add_css_class("circular");
    play_pause_button.add_css_class(PLAY_CSS_CLASS);
    buttons::arm(&play_pause_button, buttons::PRIMARY_CLASS);
    // The transport control stays completely still. It is the one element a
    // pointer aims at and, once the running track scrolls out of the list, the
    // only place the playback state is read from — a control that answers the
    // music moves under the cursor and competes with the state it reports.
    play_pause_button.set_halign(gtk4::Align::Center);
    let next_button = transport_button(ICON_NEXT, strings::TOOLTIP_NEXT);
    next_button.set_sensitive(false);
    let repeat_button = transport_toggle(ICON_REPEAT_ALL, strings::REPEAT);
    let play_next_episode_button =
        gtk4::Button::with_label(&strings::text(strings::PODCAST_PLAY_NEXT_EPISODE));
    play_next_episode_button.set_visible(false);
    buttons::arm(&play_next_episode_button, buttons::ADD_ACTION_CLASS);
    let retry_external_button = gtk4::Button::with_label(&strings::text(strings::RADIO_RETRY));
    retry_external_button.set_visible(false);
    buttons::arm(&retry_external_button, buttons::ADD_ACTION_CLASS);

    let transport_row = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    transport_row.append(&shuffle_button);
    transport_row.append(&prev_button);
    transport_row.append(&play_pause_button);
    transport_row.append(&next_button);
    transport_row.append(&repeat_button);
    transport_row.set_halign(gtk4::Align::Center);
    // CSS class lets transport hover rules target only these buttons (spec 1.5).
    transport_row.add_css_class(TRANSPORT_ROW_CSS_CLASS);

    // — Seek row —
    let position_label = gtk4::Label::new(Some(ZERO_TIME_LABEL));
    position_label.add_css_class("player-bar-time");
    let duration_label = gtk4::Label::new(Some(ZERO_TIME_LABEL));
    duration_label.add_css_class("player-bar-time");

    let waveform = super::waveform_seek::WaveformSeek::new();
    waveform
        .widget()
        .set_tooltip_text(Some(&strings::text(strings::PLAYBACK_POSITION)));

    let live_dot = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    live_dot.add_css_class(LIVE_DOT_CLASS);
    live_dot.set_accessible_role(gtk4::AccessibleRole::Presentation);
    let live_label = gtk4::Label::new(Some(&strings::text(strings::RADIO_LIVE)));
    live_label.add_css_class(LIVE_LABEL_CLASS);
    let live_station_label = gtk4::Label::new(None);
    live_station_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    live_station_label.set_max_width_chars(36);
    let live_badge = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    live_badge.add_css_class(LIVE_BADGE_CLASS);
    live_badge.set_halign(gtk4::Align::Center);
    live_badge.set_valign(gtk4::Align::Center);
    live_badge.append(&live_dot);
    live_badge.append(&live_label);
    live_badge.append(&live_station_label);

    let progress_stack = gtk4::Stack::new();
    progress_stack.set_hexpand(true);
    progress_stack.set_transition_type(gtk4::StackTransitionType::None);
    progress_stack.add_named(waveform.widget(), Some("progress"));
    progress_stack.add_named(&live_badge, Some("live"));
    progress_stack.set_visible_child_name("progress");

    let seek_row = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    seek_row.append(&position_label);
    seek_row.append(&progress_stack);
    seek_row.append(&duration_label);
    seek_row.set_hexpand(true);

    let streaming_status_label = gtk4::Label::new(None);
    streaming_status_label.add_css_class("dim-label");
    streaming_status_label.add_css_class("caption");
    streaming_status_label.set_halign(gtk4::Align::Center);
    streaming_status_label.set_visible(false);

    // — Center zone (transport + seek) —
    // — Colour-scale legend, under the bar and at the height of the times —
    // An empty leader in a size group with the position label so the legend
    // starts where the bar does. Measuring the label at build time would be a
    // guess: it is 0:00 now and 1:04:12 later, and the row would drift.
    let legend = super::seek_legend::SeekLegend::new();
    let legend_leader = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    let time_alignment = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    time_alignment.add_widget(&position_label);
    time_alignment.add_widget(&legend_leader);
    let legend_row = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    legend_row.append(&legend_leader);
    legend_row.append(legend.widget());

    // — Center zone (transport + seek + legend) —
    let center_zone = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    // External recovery actions sit outside the transport group because they
    // operate on the loaded source rather than playback mode.
    let transport_leading_balance = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    let transport_actions = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    transport_actions.append(&play_next_episode_button);
    transport_actions.append(&retry_external_button);
    let transport_alignment = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    transport_alignment.add_widget(&transport_leading_balance);
    transport_alignment.add_widget(&transport_actions);

    // A symmetric leading balance keeps the transport row's own midpoint on
    // the bar midpoint. Centering the row plus its one-sided actions as a
    // single box would shift Play/Pause left when an action becomes visible.
    let transport_shell = gtk4::Grid::builder()
        .column_spacing(ZONE_SPACING)
        .halign(gtk4::Align::Center)
        .build();
    transport_shell.attach(&transport_leading_balance, 0, 0, 1, 1);
    transport_shell.attach(&transport_row, 1, 0, 1, 1);
    transport_shell.attach(&transport_actions, 2, 0, 1, 1);
    center_zone.append(&transport_shell);
    center_zone.append(&seek_row);
    center_zone.append(&streaming_status_label);
    center_zone.append(&legend_row);
    center_zone.set_hexpand(true);
    center_zone.set_size_request(CENTER_ZONE_MAX_WIDTH, -1);
    center_zone.set_valign(gtk4::Align::Center);

    // — End zone (volume icon + slider) —
    let volume_scale = gtk4::Scale::with_range(
        gtk4::Orientation::Horizontal,
        VOLUME_MIN,
        VOLUME_MAX,
        VOLUME_STEP,
    );
    volume_scale.set_value(VOLUME_DEFAULT);
    volume_scale.set_draw_value(false);
    volume_scale.set_width_request(VOLUME_SLIDER_WIDTH);
    volume_scale.set_tooltip_text(Some(&strings::text(strings::VOLUME)));
    volume_scale.set_valign(gtk4::Align::Center);
    // CSS class so knob-hiding rules target this scale specifically.
    volume_scale.add_css_class(VOLUME_SCALE_CSS_CLASS);

    // Scroll ±5 % per tick on the volume slider (spec 1.5).
    // input-parity: ACC-8 keyboard=native-range
    let volume_scroll =
        gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    volume_scroll.connect_scroll({
        let volume_scale = volume_scale.clone();
        move |_, _dx, dy| {
            let new_val = (volume_scale.value() - dy * VOLUME_STEP).clamp(VOLUME_MIN, VOLUME_MAX);
            volume_scale.set_value(new_val);
            gtk4::glib::Propagation::Stop
        }
    });
    volume_scale.add_controller(volume_scroll);

    // Hover controller reveals the knob (spec 1.5: "Knob nur bei Hover sichtbar").
    let knob_motion = gtk4::EventControllerMotion::new();
    knob_motion.connect_enter({
        let volume_scale = volume_scale.clone();
        move |_, _, _| {
            volume_scale.add_css_class(KNOB_VISIBLE_CSS_CLASS);
        }
    });
    knob_motion.connect_leave({
        let volume_scale = volume_scale.clone();
        move |_| {
            volume_scale.remove_css_class(KNOB_VISIBLE_CSS_CLASS);
        }
    });
    volume_scale.add_controller(knob_motion);

    let volume_icon = gtk4::Button::from_icon_name(ICON_VOLUME_HIGH);
    volume_icon.set_tooltip_text(Some(&strings::text(strings::VOLUME)));
    volume_icon.set_valign(gtk4::Align::Center);
    volume_icon.add_css_class("flat");

    let end_zone = gtk4::Box::new(gtk4::Orientation::Horizontal, ZONE_SPACING);
    let sleep_timer = super::sleep_timer_button::SleepTimerButton::new();
    end_zone.append(sleep_timer.widget());
    end_zone.append(&volume_icon);
    end_zone.append(&volume_scale);
    end_zone.set_valign(gtk4::Align::Center);
    end_zone.set_halign(gtk4::Align::End);
    end_zone.set_width_request(END_ZONE_WIDTH);

    // — CenterBox assembles the three zones —
    let center_box = gtk4::CenterBox::new();
    center_box.set_start_widget(Some(&info_box));
    center_box.set_center_widget(Some(&center_zone));
    center_box.set_end_widget(Some(&end_zone));
    center_box.set_hexpand(true);

    // Preserve the spacious three-zone proportions at normal widths while
    // letting every zone surrender its decorative width reservation before it
    // can force the containing window wider.
    let responsive = adw::BreakpointBin::new();
    responsive.set_size_request(1, BAR_HEIGHT);
    responsive.set_child(Some(&center_box));
    let narrow = adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        f64::from(NARROW_BREAKPOINT_WIDTH),
        adw::LengthUnit::Px,
    );
    let breakpoint = adw::Breakpoint::new(narrow);
    breakpoint.add_setter(
        &info_box,
        "width-request",
        Some(&NARROW_START_ZONE_WIDTH.to_value()),
    );
    breakpoint.add_setter(
        &track_info_clamp,
        "maximum-size",
        Some(&NARROW_TRACK_INFO_MAX_WIDTH.to_value()),
    );
    breakpoint.add_setter(
        &track_info_clamp,
        "tightening-threshold",
        Some(&NARROW_TRACK_INFO_MAX_WIDTH.to_value()),
    );
    breakpoint.add_setter(&center_zone, "width-request", Some(&(-1_i32).to_value()));
    breakpoint.add_setter(
        &end_zone,
        "width-request",
        Some(&NARROW_END_ZONE_WIDTH.to_value()),
    );
    responsive.add_breakpoint(breakpoint);

    // — Root wrapper gives us height-request without fighting CenterBox —
    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    root.add_css_class(SURFACE_CSS_CLASS);
    root.append(&responsive);
    root.set_height_request(BAR_HEIGHT);
    root.set_sensitive(false);

    PlayerBarWidgets {
        root,
        #[cfg(test)]
        center_box,
        #[cfg(test)]
        info_box,
        cover,
        cover_button,
        cover_lift,
        title_label,
        title_button,
        artist_label,
        artist_button,
        shuffle_button,
        prev_button,
        play_pause_button,
        next_button,
        repeat_button,
        play_glyph,
        play_next_episode_button,
        retry_external_button,
        position_label,
        duration_label,
        streaming_status_label,
        progress_stack,
        #[cfg(test)]
        live_badge,
        live_dot,
        #[cfg(test)]
        live_label,
        live_station_label,
        waveform,
        legend,
        transport_alignment,
        time_alignment,
        volume_icon,
        volume_scale,
        sleep_timer,
    }
}

/// Player-bar chrome CSS: accent-glow play button, hairline top border, cover
/// border-radius, title/artist/time label styling, transport hover,
/// volume-knob visibility, and artist-label hover colour.
pub(in crate::ui) fn css() -> String {
    use super::{motion, style::tokens::RADIUS_SURFACE, style::tokens::TRANSITION};
    let micro_ms = motion::MICRO_MS;
    let micro_easing = motion::MICRO_CSS_EASING;
    let ambient_ms = motion::AMBIENT_MS;
    let legend_css = super::seek_legend::css();
    let repaint_css = super::track_info_repaint::css();
    format!(
        ".{SURFACE_CSS_CLASS} {{ \
           background-color: @headerbar_bg_color; \
           border-top: 1px solid alpha(@window_fg_color, 0.07); }}\n\
         /* PLAY-16: the play button deliberately keeps the playback accent and
            a white glyph as its product identity. This measured 1.69:1 and does
            not meet the 3:1 a non-text control would otherwise owe. That is the
            dark measurement; in light, the playback accent follows the derived
            accent colour and raises the ratio to 6.02:1. */\n\
         .{PLAY_CSS_CLASS} {{ \
           min-width: {PLAY_BUTTON_SIZE}px; min-height: {PLAY_BUTTON_SIZE}px; \
           background-color: @reprise_player_accent; color: #ffffff; \
           box-shadow: inset 0 2px 1px alpha(#ffffff, 0.34), \
                       inset 0 -4px 3px alpha(#000000, 0.30), \
                       inset 0 0 0 1px @reprise_play_ring, \
                       0 6px 12px @reprise_play_drop, \
                       0 0 12px @reprise_play_glow_near, \
                       0 0 26px 6px @reprise_play_glow_far; \
           transition: box-shadow {TRANSITION}, background-color {TRANSITION}, \
                       transform {TRANSITION}; }}\n\
         .{PLAY_CSS_CLASS}:hover {{ \
           box-shadow: inset 0 2px 1px alpha(#ffffff, 0.42), \
                       inset 0 -4px 3px alpha(#000000, 0.26), \
                       inset 0 0 0 1px @reprise_play_ring, \
                       0 7px 14px @reprise_play_drop_hover, \
                       0 0 16px @reprise_play_glow_near_hover, \
                       0 0 34px 8px @reprise_play_glow_far_hover; }}\n\
         /* BTN-3: the main action may answer a press more loudly than its \
            neighbours — a ring pulse in the playback accent on top of the \
            shared press sink from `style::buttons`. The press ring is \
            momentary, and in light `@reprise_player_accent` already resolves \
            to the darkened accent, so it reads as a dark ring rather than the \
            glare the near/far glow tokens were zeroed to avoid. */\n\
         .{PLAY_CSS_CLASS}:active {{ \
           box-shadow: inset 0 4px 6px alpha(#000000, 0.44), \
                       inset 0 -1px 0 alpha(#ffffff, 0.12), \
                       inset 0 0 0 1px @reprise_play_ring, \
                       0 1px 2px alpha(#000000, 0.22), \
                       0 0 0 4px alpha(@reprise_player_accent, 0.45), \
                       0 0 18px alpha(@reprise_player_accent, 0.80); }}\n\
         .{PLAY_CSS_CLASS}.pulsing {{ \
           animation: reprise-play-pulse {micro_ms}ms {micro_easing} 1; }}\n\
         @keyframes reprise-play-pulse {{ \
           0%   {{ transform: scale(1.0); }} \
           50%  {{ transform: scale(0.92); }} \
           100% {{ transform: scale(1.0); }} }}\n\
         .{COVER_CSS_CLASS} {{ \
           border-radius: {RADIUS_SURFACE}; \
           box-shadow: inset 0 0 0 1px alpha(white, 0.08); \
           opacity: 0.92; transition: opacity {TRANSITION}; }}\n\
         .{COVER_CSS_CLASS}.hovered {{ opacity: 1.0; }}\n\
         .player-bar-title {{ font-weight: bold; font-size: 13.5px; }}\n\
         .player-bar-artist {{ \
           color: alpha(@window_fg_color, 0.82); font-size: 12px; \
           transition: color {TRANSITION}; }}\n\
         .player-bar-artist.artist-hovered {{ color: @window_fg_color; }}\n\
         .player-bar-time {{ font-feature-settings: \"tnum\"; }}\n\
         .waveform-seek {{ color: @reprise_player_accent; }}\n\
         .{LIVE_BADGE_CLASS} {{ color: alpha(@window_fg_color, 0.78); }}\n\
         .{LIVE_DOT_CLASS} {{ min-width: 8px; min-height: 8px; \
           border-radius: 999px; background-color: @reprise_player_accent; \
           box-shadow: 0 0 0 3px alpha(@reprise_player_accent, 0.16); }}\n\
         .{LIVE_DOT_CLASS}.{LIVE_DOT_PULSING_CLASS} {{ \
           animation: reprise-live-pulse {ambient_ms}ms ease-in-out infinite alternate; }}\n\
         @keyframes reprise-live-pulse {{ \
           from {{ opacity: 1.0; transform: scale(1.0); }} \
           to {{ opacity: 0.58; transform: scale(0.82); }} }}\n\
         .{LIVE_LABEL_CLASS} {{ color: @reprise_player_accent; \
           font-weight: 700; letter-spacing: 0.08em; }}\n\
         {legend_css}\n\
         {repaint_css}\n\
         /* Shape only. Hover, press, focus and the checked state all come from \
            the one central set in `style::buttons` (BTN-4) — no local tint. */\n\
         .{TRANSPORT_ROW_CSS_CLASS} button {{ border-radius: 50%; }}\n\
         .{TRANSPORT_ROW_CSS_CLASS} button.reprise-btn-add {{ border-radius: 8px; }}\n\
         .{VOLUME_SCALE_CSS_CLASS} trough > slider {{ \
           opacity: 0; transition: opacity {TRANSITION}; }}\n\
         .{VOLUME_SCALE_CSS_CLASS}.{KNOB_VISIBLE_CSS_CLASS} trough > slider {{ opacity: 1; }}"
    )
}

/// A standard-tier transport button (BTN-3): flat at rest, carrying the shared
/// hover/press/focus vocabulary from [`buttons`] rather than a local tint.
fn transport_button(icon: &str, tooltip: &str) -> gtk4::Button {
    let button = gtk4::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(&strings::text(tooltip)));
    button.set_valign(gtk4::Align::Center);
    button.add_css_class("flat");
    buttons::arm(&button, buttons::ICON_CLASS);
    button
}

/// The toggle variant of [`transport_button`], adding the persistent
/// `:checked` state display (BTN-2).
fn transport_toggle(icon: &str, tooltip: &str) -> gtk4::ToggleButton {
    let button = gtk4::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(strings::text(tooltip))
        .valign(gtk4::Align::Center)
        .build();
    button.add_css_class("flat");
    buttons::arm(&button, buttons::ICON_CLASS);
    buttons::arm(&button, buttons::TOGGLE_CLASS);
    button
}

fn build_track_label() -> gtk4::Label {
    let label = gtk4::Label::new(None);
    label.set_halign(gtk4::Align::Start);
    label.set_ellipsize(pango::EllipsizeMode::End);
    // `ellipsize` lowers the minimum but does not cap the natural width.
    // CenterBox considers natural widths when balancing its side zones, so a
    // very long title could otherwise pull the transport controls off-center.
    label.set_max_width_chars(TRACK_LABEL_MAX_CHARS);
    label.set_xalign(0.0);
    label
}

#[cfg(test)]
#[path = "player_bar_layout_tests.rs"]
mod tests;
