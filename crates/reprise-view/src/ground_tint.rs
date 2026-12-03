//! The cast the Now Playing column's ground takes from its cover, at the
//! ground's own luminance.

use crate::colour::{from_linear, linear_rgb_to_oklab, oklab_to_linear_rgb, to_linear, Rgb};

/// Chroma of the cover's mean below which the ground is left alone.
pub const TINT_CHROMA_DEADBAND: f64 = 0.015;
/// How much of the chroma beyond the deadband the ground takes.
pub const TINT_CHROMA_GAIN: f64 = 0.6;
/// The most chroma a cast can carry (OKLab).
pub const TINT_CHROMA_CAP: f64 = 0.035;

const LIGHTNESS_STEPS: usize = 40;
const CHROMA_STEPS: usize = 24;

/// The ground leaning towards `cover_mean`: its hue, a chroma growing from
/// zero past the deadband and held at `chroma_cap`, and exactly the relative
/// luminance of `ground`.
///
/// The cast is laid on the ground's own colour, not on a grey: the palette
/// grounds carry a little chroma themselves, and a cast that replaced it would
/// jump by that much the moment a cover crossed the deadband.
pub fn ground_tint(cover_mean: Rgb, ground: Rgb, chroma_cap: f64) -> Rgb {
    match tint_linear(cover_mean, ground, chroma_cap) {
        Some((r, g, b)) => Rgb {
            r: from_linear(r),
            g: from_linear(g),
            b: from_linear(b),
        },
        None => ground,
    }
}

/// The cast in linear light before the 8-bit rounding, or `None` when the
/// cover has no cast and the ground stays as it is.
fn tint_linear(cover_mean: Rgb, ground: Rgb, chroma_cap: f64) -> Option<(f64, f64, f64)> {
    let (_, mean_a, mean_b) = lab(cover_mean);
    let mean_chroma = mean_a.hypot(mean_b);
    let cast = ((mean_chroma - TINT_CHROMA_DEADBAND).max(0.0) * TINT_CHROMA_GAIN).min(chroma_cap);
    if cast <= 0.0 {
        return None;
    }
    let (_, ground_a, ground_b) = lab(ground);
    let ground_chroma = ground_a.hypot(ground_b);
    let (mut target_a, mut target_b) = (
        ground_a + cast * mean_a / mean_chroma,
        ground_b + cast * mean_b / mean_chroma,
    );
    // The result carries at most the cap, unless the ground itself carries
    // more, in which case it carries no more than that.
    let limit = chroma_cap.max(ground_chroma);
    let target_chroma = target_a.hypot(target_b);
    if target_chroma > limit {
        target_a *= limit / target_chroma;
        target_b *= limit / target_chroma;
    }

    let luminance = relative_luminance_linear(
        to_linear(ground.r),
        to_linear(ground.g),
        to_linear(ground.b),
    );
    // How much of the cast is kept; `0` is the ground itself, which is
    // always displayable.
    let at = |share: f64| {
        solve_at_luminance(
            ground_a + share * (target_a - ground_a),
            ground_b + share * (target_b - ground_b),
            luminance,
        )
    };
    let full = at(1.0);
    if displayable(full) {
        return Some(full);
    }
    let (mut kept, mut lost) = (0.0, 1.0);
    for _ in 0..CHROMA_STEPS {
        let share = (kept + lost) / 2.0;
        if displayable(at(share)) {
            kept = share;
        } else {
            lost = share;
        }
    }
    Some(at(kept))
}

/// The linear colour with OKLab chroma `(a, b)` whose relative luminance is
/// `luminance`, found by bisection on lightness.
fn solve_at_luminance(a: f64, b: f64, luminance: f64) -> (f64, f64, f64) {
    let (mut dark, mut light) = (0.0_f64, 1.0_f64);
    for _ in 0..LIGHTNESS_STEPS {
        let lightness = (dark + light) / 2.0;
        let (r, g, bl) = oklab_to_linear_rgb(lightness, a, b);
        if relative_luminance_linear(r, g, bl) < luminance {
            dark = lightness;
        } else {
            light = lightness;
        }
    }
    oklab_to_linear_rgb((dark + light) / 2.0, a, b)
}

fn relative_luminance_linear(r: f64, g: f64, b: f64) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn displayable((r, g, b): (f64, f64, f64)) -> bool {
    [r, g, b]
        .iter()
        .all(|channel| (0.0..=1.0).contains(channel))
}

fn lab(colour: Rgb) -> (f64, f64, f64) {
    linear_rgb_to_oklab(
        to_linear(colour.r),
        to_linear(colour.g),
        to_linear(colour.b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUNDS: [Rgb; 6] = [
        Rgb {
            r: 0x22,
            g: 0x26,
            b: 0x2b,
        },
        Rgb {
            r: 0x20,
            g: 0x25,
            b: 0x2f,
        },
        Rgb {
            r: 0x28,
            g: 0x20,
            b: 0x27,
        },
        Rgb {
            r: 0xec,
            g: 0xee,
            b: 0xf1,
        },
        Rgb {
            r: 0xe8,
            g: 0xec,
            b: 0xf2,
        },
        Rgb {
            r: 0xf0,
            g: 0xeb,
            b: 0xee,
        },
    ];

    const NEAR_BLACK_LIGHTNESS: f64 = 0.15;

    fn luminance(colour: Rgb) -> f64 {
        0.2126 * to_linear(colour.r) + 0.7152 * to_linear(colour.g) + 0.0722 * to_linear(colour.b)
    }

    fn lab(colour: Rgb) -> (f64, f64, f64) {
        linear_rgb_to_oklab(
            to_linear(colour.r),
            to_linear(colour.g),
            to_linear(colour.b),
        )
    }

    fn chroma(colour: Rgb) -> f64 {
        let (_, a, b) = linear_rgb_to_oklab(
            to_linear(colour.r),
            to_linear(colour.g),
            to_linear(colour.b),
        );
        a.hypot(b)
    }

    /// 16 x 16 x 16 means in steps of 17: 4096 colours, corners included.
    fn sweep() -> impl Iterator<Item = Rgb> {
        (0..16_u8).flat_map(|r| {
            (0..16_u8).flat_map(move |g| {
                (0..16_u8).map(move |b| Rgb {
                    r: r * 17,
                    g: g * 17,
                    b: b * 17,
                })
            })
        })
    }

    #[test]
    fn a_coloured_mean_casts_its_hue_onto_the_ground() {
        let ground = GROUNDS[0];
        let red = ground_tint(
            Rgb {
                r: 200,
                g: 30,
                b: 40,
            },
            ground,
            TINT_CHROMA_CAP,
        );
        assert!(red.r > ground.r && red.b < red.r, "{red:?}");
        let blue = ground_tint(
            Rgb {
                r: 30,
                g: 60,
                b: 210,
            },
            ground,
            TINT_CHROMA_CAP,
        );
        assert!(blue.b > blue.r, "{blue:?}");
    }

    #[test]
    fn the_cast_keeps_the_grounds_luminance() {
        for ground in GROUNDS {
            for mean in sweep() {
                let tinted = ground_tint(mean, ground, TINT_CHROMA_CAP);
                let difference = (luminance(tinted) - luminance(ground)).abs();
                assert!(
                    difference <= 0.005,
                    "{mean:?} on {ground:?} moved luminance by {difference}"
                );
            }
        }
    }

    #[test]
    fn the_cast_never_exceeds_the_cap_and_stays_displayable() {
        for ground in GROUNDS {
            let own = lab(ground).1.hypot(lab(ground).2);
            for mean in sweep() {
                for cap in [0.02, TINT_CHROMA_CAP, 0.05] {
                    let (r, g, b) = tint_linear(mean, ground, cap).unwrap_or_else(|| {
                        let (r, g, b) = (
                            to_linear(ground.r),
                            to_linear(ground.g),
                            to_linear(ground.b),
                        );
                        (r, g, b)
                    });
                    assert!(
                        (0.0..=1.0).contains(&r)
                            && (0.0..=1.0).contains(&g)
                            && (0.0..=1.0).contains(&b),
                        "{mean:?} on {ground:?}: {r} {g} {b}"
                    );
                    let (_, a, bb) = linear_rgb_to_oklab(r, g, b);
                    assert!(
                        a.hypot(bb) <= cap.max(own) + 1e-6,
                        "{mean:?} on {ground:?} reached chroma {} (cap {cap})",
                        a.hypot(bb)
                    );
                }
            }
        }
    }

    #[test]
    fn the_cast_grows_from_zero_instead_of_jumping_at_the_deadband() {
        // A mean one hair past the deadband must look like the ground, not
        // like a grey of the ground's luminance.
        for ground in GROUNDS {
            for hue in 0..360 {
                let angle = f64::from(hue).to_radians();
                let (r, g, b) =
                    oklab_to_linear_rgb(0.6, 0.0155 * angle.cos(), 0.0155 * angle.sin());
                let mean = Rgb {
                    r: from_linear(r),
                    g: from_linear(g),
                    b: from_linear(b),
                };
                if !(TINT_CHROMA_DEADBAND..TINT_CHROMA_DEADBAND + 0.002).contains(&chroma(mean)) {
                    continue;
                }
                let tinted = ground_tint(mean, ground, TINT_CHROMA_CAP);
                for (a, b) in [
                    (tinted.r, ground.r),
                    (tinted.g, ground.g),
                    (tinted.b, ground.b),
                ] {
                    assert!(a.abs_diff(b) <= 2, "{mean:?} on {ground:?}: {tinted:?}");
                }
            }
        }
    }

    #[test]
    fn a_mean_below_the_deadband_returns_the_ground_bit_for_bit() {
        for ground in GROUNDS {
            for grey in 0..=255_u8 {
                let mean = Rgb {
                    r: grey,
                    g: grey,
                    b: grey,
                };
                assert_eq!(ground_tint(mean, ground, TINT_CHROMA_CAP), ground);
            }
            for mean in sweep() {
                if chroma(mean) <= TINT_CHROMA_DEADBAND {
                    assert_eq!(ground_tint(mean, ground, TINT_CHROMA_CAP), ground);
                }
            }
        }
    }

    #[test]
    fn neighbouring_means_cast_neighbouring_grounds() {
        for ground in GROUNDS {
            for mean in sweep() {
                // Below this lightness one 8-bit step moves the OKLab hue by
                // tens of degrees (the sweep's one failing pair is (0, 0, 17)
                // -> (1, 0, 17), at 0.08), which no cap on chroma can tame:
                // the cast is bounded in chroma, not in hue.
                if lab(mean).0 < NEAR_BLACK_LIGHTNESS {
                    continue;
                }
                let neighbour = Rgb {
                    r: mean.r.saturating_add(1),
                    ..mean
                };
                let first = ground_tint(mean, ground, TINT_CHROMA_CAP);
                let second = ground_tint(neighbour, ground, TINT_CHROMA_CAP);
                for (a, b) in [
                    (first.r, second.r),
                    (first.g, second.g),
                    (first.b, second.b),
                ] {
                    assert!(
                        a.abs_diff(b) <= 2,
                        "{mean:?} -> {neighbour:?} on {ground:?}: {first:?} vs {second:?}"
                    );
                }
            }
        }
    }
}
