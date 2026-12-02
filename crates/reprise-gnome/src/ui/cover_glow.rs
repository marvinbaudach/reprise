//! Shared cover-to-light rasterization for the now-playing panel and player bar.
//!
//! Each cover is rasterized to a small surface and Gaussian-blurred once. The
//! cached result is enlarged with bilinear filtering; live spectrum frames
//! only alter drawing alpha and scale.

use gtk4::cairo;
use gtk4::prelude::SnapshotExt;

pub(in crate::ui) const BLUR_EDGE: i32 = 64;
pub(in crate::ui) const BLUR_SIGMA_PX: f32 = 4.5;

/// Rasterizes a cover at `size` and blurs it once for later enlarged drawing.
pub(in crate::ui) fn blurred_surface(
    texture: &gtk4::gdk::Texture,
    size: i32,
) -> Option<cairo::ImageSurface> {
    blurred_surface_with_sigma(texture, size, BLUR_SIGMA_PX)
}

fn blurred_surface_with_sigma(
    texture: &gtk4::gdk::Texture,
    size: i32,
    sigma: f32,
) -> Option<cairo::ImageSurface> {
    let mut surface = rasterized_surface(texture, size)?;
    blur_surface_in_place(&mut surface, sigma)?;
    Some(surface)
}

fn rasterized_surface(texture: &gtk4::gdk::Texture, size: i32) -> Option<cairo::ImageSurface> {
    let snapshot = gtk4::Snapshot::new();
    let bounds = gtk4::graphene::Rect::new(0.0, 0.0, size as f32, size as f32);
    snapshot.append_texture(texture, &bounds);
    let node = snapshot.to_node()?;
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        node.draw(&cr);
    }
    Some(surface)
}

fn blur_surface_in_place(surface: &mut cairo::ImageSurface, sigma: f32) -> Option<()> {
    surface.flush();
    let width = usize::try_from(surface.width()).ok()?;
    let height = usize::try_from(surface.height()).ok()?;
    let stride = usize::try_from(surface.stride()).ok()?;
    let row_bytes = width.checked_mul(4)?;
    let mut pixels = Vec::with_capacity(row_bytes.checked_mul(height)?);
    {
        let data = surface.data().ok()?;
        for row in 0..height {
            let start = row.checked_mul(stride)?;
            pixels.extend_from_slice(data.get(start..start.checked_add(row_bytes)?)?);
        }
    }
    if let Err(error) = reprise_core::cover::blur_pixels_in_place(
        &mut pixels,
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        sigma,
    ) {
        tracing::warn!("Could not blur the now-playing cover raster: {error}");
        return None;
    }
    {
        let mut data = surface.data().ok()?;
        for row in 0..height {
            let start = row.checked_mul(stride)?;
            let source = row.checked_mul(row_bytes)?;
            let end = start.checked_add(row_bytes)?;
            data.get_mut(start..end)?
                .copy_from_slice(pixels.get(source..source.checked_add(row_bytes)?)?);
        }
    }
    surface.mark_dirty();
    Some(())
}

#[cfg(test)]
mod tests {
    use gtk4::prelude::Cast;

    use super::*;

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn blurred_surface_uses_the_requested_raster_size() {
        gtk4::init().expect("gtk");
        let texture: gtk4::gdk::Texture = gtk4::gdk::MemoryTexture::new(
            1,
            1,
            gtk4::gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &gtk4::glib::Bytes::from_static(&[0, 0, 0, 255]),
            4,
        )
        .upcast();

        for size in [BLUR_EDGE, 56] {
            let surface = blurred_surface(&texture, size).expect("blurred surface");
            assert_eq!(surface.width(), size);
            assert_eq!(surface.height(), size);
        }
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn ac_24_the_blurred_cover_shows_no_texel_facets() {
        gtk4::init().expect("gtk");
        let texture = cover_texture(|x, _| if x < 32 { 0 } else { 255 });
        for size in [BLUR_EDGE, 56] {
            let pixels = surface_pixels(blurred_surface(&texture, size).expect("blurred surface"));
            let stride = size as usize * 4;
            for y in 0..size as usize {
                let row = &pixels[y * stride..(y + 1) * stride];
                for x in 1..size as usize {
                    let before = row[(x - 1) * 4];
                    let current = row[x * 4];
                    assert!(
                        current >= before,
                        "size {size}, row {y}, x {x}: {before} -> {current}"
                    );
                    assert!(
                        current - before <= 32,
                        "size {size}, row {y}, x {x}: {before} -> {current}"
                    );
                }
                for x in 1..size as usize - 1 {
                    let before = i16::from(row[(x - 1) * 4]);
                    let current = i16::from(row[x * 4]);
                    let after = i16::from(row[(x + 1) * 4]);
                    assert!((after - 2 * current + before).abs() <= 8);
                }
            }
            let mean = pixels
                .chunks_exact(4)
                .map(|pixel| f64::from(pixel[0]))
                .sum::<f64>()
                / (size as f64 * size as f64);
            assert!((mean - 127.5).abs() <= 1.5, "size {size} mean was {mean}");
        }
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn ac_24_a_flat_cover_stays_flat_under_the_blur() {
        gtk4::init().expect("gtk");
        let texture = cover_texture(|_, _| 73);
        for size in [BLUR_EDGE, 56] {
            let pixels = surface_pixels(blurred_surface(&texture, size).expect("blurred surface"));
            assert!(pixels
                .chunks_exact(4)
                .all(|pixel| pixel == [73, 73, 73, 255]));
        }
    }

    fn cover_texture(red_at: impl Fn(usize, usize) -> u8) -> gtk4::gdk::Texture {
        let edge = 64usize;
        let mut data = vec![0_u8; edge * edge * 4];
        for y in 0..edge {
            for x in 0..edge {
                let offset = (y * edge + x) * 4;
                let value = red_at(x, y);
                data[offset..offset + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        gtk4::gdk::MemoryTexture::new(
            edge as i32,
            edge as i32,
            gtk4::gdk::MemoryFormat::R8g8b8a8,
            &gtk4::glib::Bytes::from_owned(data),
            edge * 4,
        )
        .upcast()
    }

    fn surface_pixels(mut surface: cairo::ImageSurface) -> Vec<u8> {
        surface.flush();
        let stride = surface.stride() as usize;
        let width = surface.width() as usize;
        let height = surface.height() as usize;
        let data = surface.data().expect("surface data");
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            pixels.extend_from_slice(&data[y * stride..y * stride + width * 4]);
        }
        pixels
    }
}
