//! The pictures the desk keeps: a small WebP of every picture drawn, made from the PNG
//! `ComfyUI` showed; a draft is no more than that, a finished picture is kept whole beside it.
use std::io::Cursor;

/// The quality of the lossy WebP of a small picture, from 0 to 100.
const QUALITY: u8 = 80;
/// The longest side of a small picture, in pixels: that of a draft as `ComfyUI` shows it.
pub const LONGEST: u32 = 384;

/// The size of the small picture of one `width` by `height`: its longest side at most
/// [`LONGEST`], of the same shape, and at least a pixel each way.
#[must_use]
pub fn within(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= LONGEST {
        return (width, height);
    }
    let scaled = |side: u32| {
        let (side, longest) = (u64::from(side), u64::from(longest));
        // rounded to the nearest pixel
        let side = (side * u64::from(LONGEST) * 2 + longest) / (2 * longest);
        u32::try_from(side).unwrap_or(LONGEST).max(1)
    };
    (scaled(width), scaled(height))
}

/// The pixels `data` of `channels` bytes each, `from` (width, height), shrunk to `to`: each
/// pixel the average of what it covers, a pixel it covers in part counting for that part.
fn shrink(data: &[u8], channels: usize, from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    // Along a side of `from` pixels shrunk to `to`, on a scale where a pixel of the source is
    // `to` long and one shrunk is `from` long: what of each source pixel each one covers.
    let spans = |from: u32, to: u32| -> Vec<Vec<(usize, u64)>> {
        let (from, to) = (u64::from(from), u64::from(to));
        (0..to)
            .map(|at| {
                let (start, end) = (at * from, (at + 1) * from);
                (start / to..end.div_ceil(to))
                    .map(|source| {
                        let covered = end.min((source + 1) * to) - start.max(source * to);
                        (usize::try_from(source).unwrap_or(usize::MAX), covered)
                    })
                    .collect()
            })
            .collect()
    };
    let (across, down) = (spans(from.0, to.0), spans(from.1, to.1));
    let width = usize::try_from(from.0).unwrap_or(usize::MAX);
    let whole = u64::from(from.0) * u64::from(from.1);
    let mut out = Vec::with_capacity(across.len() * down.len() * channels);
    for rows in &down {
        for columns in &across {
            for channel in 0..channels {
                let mut sum = 0;
                for &(y, height) in rows {
                    for &(x, width_covered) in columns {
                        let value = data[(y * width + x) * channels + channel];
                        sum += u64::from(value) * width_covered * height;
                    }
                }
                // rounded to the nearest value
                out.push(u8::try_from((sum + whole / 2) / whole).unwrap_or(u8::MAX));
            }
        }
    }
    out
}

/// The PNG `png` as a lossy WebP whose longest side is at most [`LONGEST`].
///
/// # Errors
///
/// Tells why `png` is no picture that can be read.
pub fn small(png: &[u8]) -> Result<Vec<u8>, String> {
    let told =
        |error: &dyn std::fmt::Display| format!("the picture is no PNG it can read: {error}");
    let mut decoder = ::png::Decoder::new(Cursor::new(png));
    // 8 bits a channel, palettes and grey widened to their colours
    decoder.set_transformations(::png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|error| told(&error))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| told(&"it is too large"))?;
    let mut data = vec![0; size];
    let frame = reader.next_frame(&mut data).map_err(|error| told(&error))?;
    data.truncate(frame.buffer_size());
    // a draft is opaque: what alpha a PNG has is left out, so that the WebP is a plain one
    let opaque = |channels: usize| {
        data.chunks_exact(channels)
            .flat_map(|pixel| pixel[..channels - 1].iter().copied())
            .collect()
    };
    let (data, color, channels) = match frame.color_type {
        ::png::ColorType::Rgb => (data, image_webp::ColorType::Rgb8, 3),
        ::png::ColorType::Rgba => (opaque(4), image_webp::ColorType::Rgb8, 3),
        ::png::ColorType::Grayscale => (data, image_webp::ColorType::L8, 1),
        ::png::ColorType::GrayscaleAlpha => (opaque(2), image_webp::ColorType::L8, 1),
        ::png::ColorType::Indexed => return Err(told(&"its palette was not widened")),
    };
    let size = within(frame.width, frame.height);
    let data = if size == (frame.width, frame.height) {
        data
    } else {
        shrink(&data, channels, (frame.width, frame.height), size)
    };
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    let mut params = image_webp::EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = QUALITY;
    encoder.set_params(params);
    encoder
        .encode(&data, size.0, size.1, color)
        .map_err(|error| format!("the picture could not be made a WebP: {error}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of `width` by `height` of `channels` (3: RGB, 4: RGBA), left red and right blue.
    fn png(width: u32, height: u32, channels: usize) -> Vec<u8> {
        drawn(width, height, channels, |x, _| {
            if x < width / 2 {
                [230, 20, 20]
            } else {
                [20, 20, 230]
            }
        })
    }

    /// A PNG of `width` by `height` of `channels`, each pixel as `colour` has it.
    fn drawn(
        width: u32,
        height: u32,
        channels: usize,
        colour: impl Fn(u32, u32) -> [u8; 3],
    ) -> Vec<u8> {
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = colour(x, y);
                data.extend_from_slice(&[r, g, b, 255][..channels]);
            }
        }
        let mut out = Vec::new();
        let mut encoder = ::png::Encoder::new(&mut out, width, height);
        encoder.set_color(if channels == 4 {
            ::png::ColorType::Rgba
        } else {
            ::png::ColorType::Rgb
        });
        encoder.set_depth(::png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        out
    }

    /// The size of the WebP `webp` and its pixels as RGB.
    fn decoded(webp: &[u8]) -> ((u32, u32), Vec<u8>) {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(webp)).unwrap();
        let size = decoder.dimensions();
        let mut data = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.read_image(&mut data).unwrap();
        let channels = if decoder.has_alpha() { 4 } else { 3 };
        let rgb = data
            .chunks(channels)
            .flat_map(|pixel| pixel[..3].to_vec())
            .collect();
        (size, rgb)
    }

    #[test]
    fn a_small_picture_has_its_longest_side_at_most_384_and_keeps_its_shape() {
        for ((width, height), small) in [
            ((1024, 1344), (293, 384)),
            ((1344, 1024), (384, 293)),
            ((1024, 1024), (384, 384)),
            ((2048, 256), (384, 48)),
            ((384, 263), (384, 263)),
            ((100, 50), (100, 50)),
            ((4000, 1), (384, 1)),
        ] {
            assert_eq!(within(width, height), small, "{width}x{height}");
        }
    }

    #[test]
    fn shrinking_averages_what_each_pixel_covers() {
        // four by two of one channel into two by one: each takes a square of four
        let shrunk = shrink(&[0, 40, 100, 100, 80, 120, 100, 100], 1, (4, 2), (2, 1));
        assert_eq!(shrunk, [60, 100]);
        // three by one into two by one: each takes one and a half, the middle one shared
        let shrunk = shrink(&[0, 0, 30, 90, 60, 60], 2, (3, 1), (2, 1));
        assert_eq!(shrunk, [10, 30, 50, 70]);
        // the size it has
        let same = [1, 2, 3, 4, 5, 6];
        assert_eq!(shrink(&same, 3, (2, 1), (2, 1)), same);
    }

    #[test]
    fn a_finished_picture_is_made_small_with_its_colours() {
        let made = small(&png(1024, 1344, 3)).unwrap();
        let ((width, height), rgb) = decoded(&made);
        assert_eq!((width, height), (293, 384));
        let at = |x: usize, y: usize| &rgb[(y * 293 + x) * 3..][..3];
        for (pixel, near) in [(at(40, 200), [230, 20, 20]), (at(250, 200), [20, 20, 230])] {
            for (got, wanted) in pixel.iter().zip(near) {
                assert!(got.abs_diff(wanted) < 24, "{pixel:?} for {near:?}");
            }
        }
    }

    #[test]
    fn a_draft_is_kept_as_a_lossy_webp_of_its_size_and_colours() {
        for channels in [3, 4] {
            let made = small(&png(263, 384, channels)).unwrap();
            assert_eq!(&made[..4], b"RIFF", "{channels}");
            assert_eq!(&made[8..16], b"WEBPVP8 ", "lossy: {channels}");
            let ((width, height), rgb) = decoded(&made);
            assert_eq!((width, height), (263, 384), "{channels}");
            // a pixel well inside each half keeps its colour, give or take what is lost
            let at = |x: usize, y: usize| &rgb[(y * 263 + x) * 3..][..3];
            for (pixel, near) in [(at(40, 200), [230, 20, 20]), (at(220, 200), [20, 20, 230])] {
                for (got, wanted) in pixel.iter().zip(near) {
                    assert!(
                        got.abs_diff(wanted) < 24,
                        "{channels}: {pixel:?} for {near:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_webp_is_a_fraction_of_the_png_comfyui_showed() {
        // shades and grain, as a picture has them
        let shown = drawn(263, 384, 3, |x, y| {
            let grain = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)) % 23;
            let shade = |of: u32, by: u32| u8::try_from((of * 200 / by + grain) % 256).unwrap();
            [shade(x, 263), shade(y, 384), shade(x + y, 647)]
        });
        let made = small(&shown).unwrap();
        assert!(
            made.len() * 3 < shown.len(),
            "{} of {}",
            made.len(),
            shown.len()
        );
    }

    #[test]
    fn what_is_no_png_is_refused() {
        for bytes in [&b""[..], b"not a picture", &png(4, 4, 3)[..20]] {
            assert!(small(bytes).is_err(), "{bytes:?}");
        }
    }
}
