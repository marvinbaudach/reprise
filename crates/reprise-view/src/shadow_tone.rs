//! Low-lightness artwork colours used for the Now Playing cover shadow.

use crate::colour::{from_linear, linear_rgb_to_oklab, oklab_to_linear_rgb, to_linear, Rgb};

/// Chroma below which a pixel counts as neutral. Grey lands near 1e-9 in
/// OKLab, so anything under this has no hue worth keeping.
const NEUTRAL_CHROMA: f64 = 1e-3;
const BISECTION_STEPS: usize = 24;

/// Brings a cover pixel to `lightness`, preserving its OKLab hue and its
/// chroma unless the displayable sRGB gamut forbids it; then the chroma is
/// reduced by bisection until the colour fits.
pub fn shadow_tone(pixel: Rgb, lightness: f64) -> Rgb {
    let (r, g, b) = shadow_tone_linear(pixel, lightness);
    Rgb {
        r: from_linear(r),
        g: from_linear(g),
        b: from_linear(b),
    }
}

/// The same colour as `shadow_tone`, in linear light and before the 8-bit
/// rounding.
fn shadow_tone_linear(pixel: Rgb, lightness: f64) -> (f64, f64, f64) {
    let (_, a, b) = linear_rgb_to_oklab(to_linear(pixel.r), to_linear(pixel.g), to_linear(pixel.b));
    let chroma = a.hypot(b);
    if chroma < NEUTRAL_CHROMA {
        let channel = lightness.powi(3);
        return (channel, channel, channel);
    }

    let hue_a = a / chroma;
    let hue_b = b / chroma;
    let at = |candidate: f64| oklab_to_linear_rgb(lightness, hue_a * candidate, hue_b * candidate);
    let (r, g, b) = at(chroma);
    if displayable(r, g, b) {
        return (r, g, b);
    }

    let mut lower = 0.0;
    let mut upper = chroma;
    for _ in 0..BISECTION_STEPS {
        let candidate = (lower + upper) / 2.0;
        let (r, g, b) = at(candidate);
        if displayable(r, g, b) {
            lower = candidate;
        } else {
            upper = candidate;
        }
    }
    let (r, g, b) = at(lower);
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

fn displayable(r: f64, g: f64, b: f64) -> bool {
    (0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHTNESS: f64 = 0.22;

    fn lab(rgb: Rgb) -> (f64, f64, f64) {
        linear_rgb_to_oklab(to_linear(rgb.r), to_linear(rgb.g), to_linear(rgb.b))
    }

    /// 16 x 16 x 16 inputs in steps of 17: 4096 colours, corners and primaries
    /// included.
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

    fn hue_difference_degrees(first: (f64, f64), second: (f64, f64)) -> f64 {
        let difference = (first.1.atan2(first.0) - second.1.atan2(second.0)).abs();
        difference
            .min(std::f64::consts::TAU - difference)
            .to_degrees()
    }

    #[test]
    fn shadow_tone_lands_on_the_target_lightness() {
        for pixel in sweep() {
            let (l, _, _) = lab(shadow_tone(pixel, LIGHTNESS));
            assert!((l - LIGHTNESS).abs() < 0.01, "{pixel:?} gave lightness {l}");
        }
    }

    #[test]
    fn shadow_tone_keeps_the_hue_of_a_coloured_input() {
        // Checked on the unrounded result: at this lightness one 8-bit step is
        // about 0.002 in OKLab, which alone moves the hue of a faint colour by
        // several degrees. The rounding is not the function's decision.
        let mut checked = 0;
        for pixel in sweep() {
            let (_, a, b) = lab(pixel);
            if a.hypot(b) <= 0.02 {
                continue;
            }
            let (r, g, bl) = shadow_tone_linear(pixel, LIGHTNESS);
            let (_, out_a, out_b) = linear_rgb_to_oklab(r, g, bl);
            let difference = hue_difference_degrees((a, b), (out_a, out_b));
            assert!(
                difference < 2.0,
                "{pixel:?} moved its hue by {difference} degrees"
            );
            checked += 1;
        }
        assert!(checked > 1000, "the sweep barely held coloured inputs");
    }

    #[test]
    fn shadow_tone_keeps_the_hue_of_a_saturated_input_after_rounding() {
        let input = Rgb {
            r: 230,
            g: 42,
            b: 31,
        };
        let (_, a, b) = lab(input);
        let (_, out_a, out_b) = lab(shadow_tone(input, LIGHTNESS));
        assert!(hue_difference_degrees((a, b), (out_a, out_b)) < 2.0);
    }

    #[test]
    fn shadow_tone_keeps_neutral_input_neutral() {
        for value in 0..=255_u8 {
            let output = shadow_tone(
                Rgb {
                    r: value,
                    g: value,
                    b: value,
                },
                LIGHTNESS,
            );
            assert_eq!(output.r, output.g, "grey {value}");
            assert_eq!(output.g, output.b, "grey {value}");
        }
    }

    #[test]
    fn shadow_tone_outputs_stay_inside_the_gamut_before_rounding() {
        for pixel in sweep() {
            let (r, g, b) = shadow_tone_linear(pixel, LIGHTNESS);
            assert!(displayable(r, g, b), "{pixel:?} gave {r}, {g}, {b}");
        }
    }
}
