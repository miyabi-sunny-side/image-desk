//! The pictures the desk keeps: a draft as a small WebP, made from the PNG `ComfyUI` showed.
use std::io::Cursor;

/// The quality of the lossy WebP of a draft, from 0 to 100.
const QUALITY: u8 = 80;

/// The PNG `png` as a lossy WebP of the same size.
///
/// # Errors
///
/// Tells why `png` is no picture that can be read.
pub fn webp(png: &[u8]) -> Result<Vec<u8>, String> {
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
    let (data, color) = match frame.color_type {
        ::png::ColorType::Rgb => (data, image_webp::ColorType::Rgb8),
        ::png::ColorType::Rgba => (opaque(4), image_webp::ColorType::Rgb8),
        ::png::ColorType::Grayscale => (data, image_webp::ColorType::L8),
        ::png::ColorType::GrayscaleAlpha => (opaque(2), image_webp::ColorType::L8),
        ::png::ColorType::Indexed => return Err(told(&"its palette was not widened")),
    };
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    let mut params = image_webp::EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = QUALITY;
    encoder.set_params(params);
    encoder
        .encode(&data, frame.width, frame.height, color)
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
    fn a_draft_is_kept_as_a_lossy_webp_of_its_size_and_colours() {
        for channels in [3, 4] {
            let made = webp(&png(263, 384, channels)).unwrap();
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
        let made = webp(&shown).unwrap();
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
            assert!(webp(bytes).is_err(), "{bytes:?}");
        }
    }
}
