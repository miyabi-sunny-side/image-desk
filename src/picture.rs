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

/// The side of the blocks the WebP encoder works in, in pixels.
const BLOCK: u32 = 16;

/// The pixels `data` of `channels` bytes each, `size` (width, height), grown to whole blocks by
/// repeating the last column and the last row, as libwebp does; and the size grown to. The
/// WebP encoder leaves what lies beyond the picture in its last blocks unset (dark green,
/// which bleeds into the edge), and the colour of a last odd column or row as well.
fn padded(data: &[u8], channels: usize, size: (u32, u32)) -> (Vec<u8>, (u32, u32)) {
    let grown = (
        size.0.next_multiple_of(BLOCK),
        size.1.next_multiple_of(BLOCK),
    );
    if grown == size {
        return (data.to_vec(), size);
    }
    let length = |side: u32| usize::try_from(side).unwrap_or(usize::MAX);
    let (width, height) = (length(size.0), length(size.1));
    let (wide, high) = (length(grown.0), length(grown.1));
    let mut out = Vec::with_capacity(wide * high * channels);
    for y in 0..high {
        let row = &data[y.min(height - 1) * width * channels..][..width * channels];
        out.extend_from_slice(row);
        let last = &row[(width - 1) * channels..];
        for _ in width..wide {
            out.extend_from_slice(last);
        }
    }
    (out, grown)
}

/// Where the frame header of a lossy WebP in the simple container tells the size of the
/// picture: after `RIFF`, its length, `WEBP`, `VP8 `, the length of the frame, the frame tag
/// and the start code.
const SIZE_AT: usize = 26;

/// The PNG `png` as a lossy WebP whose longest side is at most [`LONGEST`]: with what of it is
/// transparent as it is, when any of it is (a picture whose background was taken out).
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
    // the colours, and the alpha apart (none when all of it is opaque, as a draft is)
    let split = |channels: usize| -> (Vec<u8>, Option<Vec<u8>>) {
        let alpha: Vec<u8> = data
            .chunks_exact(channels)
            .map(|pixel| pixel[channels - 1])
            .collect();
        let colours = data
            .chunks_exact(channels)
            .flat_map(|pixel| pixel[..channels - 1].iter().copied())
            .collect();
        (colours, alpha.iter().any(|&a| a < u8::MAX).then_some(alpha))
    };
    let (data, alpha, color, channels) = match frame.color_type {
        ::png::ColorType::Rgb => (data, None, image_webp::ColorType::Rgb8, 3),
        ::png::ColorType::Rgba => {
            let (colours, alpha) = split(4);
            (colours, alpha, image_webp::ColorType::Rgb8, 3)
        }
        ::png::ColorType::Grayscale => (data, None, image_webp::ColorType::L8, 1),
        ::png::ColorType::GrayscaleAlpha => {
            let (colours, alpha) = split(2);
            (colours, alpha, image_webp::ColorType::L8, 1)
        }
        ::png::ColorType::Indexed => return Err(told(&"its palette was not widened")),
    };
    let size = within(frame.width, frame.height);
    let shrunk = |data: Vec<u8>, channels: usize| {
        if size == (frame.width, frame.height) {
            data
        } else {
            shrink(&data, channels, (frame.width, frame.height), size)
        }
    };
    let data = shrunk(data, channels);
    let alpha = alpha.map(|alpha| shrunk(alpha, 1));
    // drawn in whole blocks, and told to be of its own size: the blocks are as many, and a
    // decoder shows what the frame header says of them
    let (data, grown) = padded(&data, channels, size);
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    let mut params = image_webp::EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = QUALITY;
    encoder.set_params(params);
    encoder
        .encode(&data, grown.0, grown.1, color)
        .map_err(|error| format!("the picture could not be made a WebP: {error}"))?;
    if out.get(12..16) != Some(b"VP8 ") || out.get(SIZE_AT - 3..SIZE_AT) != Some(&[0x9d, 1, 0x2a]) {
        return Err("the WebP encoder wrote a frame of another form".into());
    }
    for (at, length) in [(SIZE_AT, size.0), (SIZE_AT + 2, size.1)] {
        // 14 bits of length, and no scaling
        let length = u16::try_from(length).map_err(|_| "the picture is too large".to_owned())?;
        out[at..at + 2].copy_from_slice(&(length & 0x3fff).to_le_bytes());
    }
    match alpha {
        Some(alpha) => with_alpha(&out, &alpha, size),
        None => Ok(out),
    }
}

/// The lossy WebP `lossy` (of the simple container) of `size`, with the alpha `alpha`, one byte
/// a pixel of that size: in the extended container, its alpha written without loss beside the
/// frame, as libwebp writes one (`VP8X`, `ALPH`, `VP8 `). The alpha is of the size of the
/// picture, not of the whole blocks its frame is drawn in.
fn with_alpha(lossy: &[u8], alpha: &[u8], size: (u32, u32)) -> Result<Vec<u8>, String> {
    // the alpha as a lossless picture of its own, whose frame is the alpha's but for its head:
    // its signature and size, which the alpha takes from the canvas
    let mut plane = Vec::new();
    image_webp::WebPEncoder::new(&mut plane)
        .encode(alpha, size.0, size.1, image_webp::ColorType::L8)
        .map_err(|error| format!("the alpha could not be written: {error}"))?;
    let (Some(frame), Some(stream)) = (lossy.get(12..), plane.get(20 + 5..)) else {
        return Err("the WebP encoder wrote too little".into());
    };
    if plane.get(12..16) != Some(b"VP8L") {
        return Err("the WebP encoder wrote the alpha in another form".into());
    }
    let chunk = |out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]| -> Result<(), String> {
        let length = u32::try_from(data.len()).map_err(|_| "the picture is too large")?;
        out.extend_from_slice(name);
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        Ok(())
    };
    let mut head = vec![0b1_0000, 0, 0, 0];
    for side in [size.0, size.1] {
        head.extend_from_slice(&(side - 1).to_le_bytes()[..3]);
    }
    let mut body = b"WEBP".to_vec();
    chunk(&mut body, b"VP8X", &head)?;
    // lossless, unfiltered
    let mut alph = vec![1];
    alph.extend_from_slice(stream);
    chunk(&mut body, b"ALPH", &alph)?;
    body.extend_from_slice(frame);
    let length = u32::try_from(body.len()).map_err(|_| "the picture is too large")?;
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// `larger`, a picture `original` was made larger into (which loses its alpha), with the alpha
/// of the original grown to its size, when any of the original is transparent; else `larger`
/// as it is.
///
/// # Errors
///
/// When a picture cannot be read.
pub fn alpha_grown(original: &[u8], larger: &[u8]) -> Result<Vec<u8>, String> {
    let (original, from, alpha) =
        rgba(original, None).map_err(|error| format!("the original: {error}"))?;
    let plane: Vec<u8> = original.chunks_exact(4).map(|pixel| pixel[3]).collect();
    if !alpha || plane.iter().all(|&a| a == u8::MAX) {
        return Ok(larger.to_vec());
    }
    let (made, to, _) = rgba(larger, None).map_err(|error| format!("the picture made: {error}"))?;
    let grown = grown(&plane, from, to);
    let pixels: Vec<u8> = made
        .chunks_exact(4)
        .zip(grown)
        .flat_map(|(pixel, alpha)| [pixel[0], pixel[1], pixel[2], alpha])
        .collect();
    encoded(&pixels, to, ::png::ColorType::Rgba)
}

/// The plane `plane` of one byte a pixel, `from` (width, height), grown to `to` between its
/// pixels (bilinear, their centres matched), its edges held.
fn grown(plane: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    // where each pixel of a side of `to` falls between two of `from`, and how far to the second,
    // in `2 * to`ths
    let along = |from: u32, to: u32| -> Vec<(usize, usize, u64)> {
        let (from, to) = (i64::from(from), i64::from(to));
        (0..to)
            .map(|at| {
                let centre = (2 * at + 1) * from - to;
                let whole = 2 * to;
                let (first, part) = if centre <= 0 {
                    (0, 0)
                } else {
                    (centre / whole, centre % whole)
                };
                let (first, part) = if first >= from - 1 {
                    (from - 1, 0)
                } else {
                    (first, part)
                };
                let index = |at: i64| usize::try_from(at).unwrap_or(0);
                (
                    index(first),
                    index((first + 1).min(from - 1)),
                    u64::try_from(part).unwrap_or(0),
                )
            })
            .collect()
    };
    let (across, down) = (along(from.0, to.0), along(from.1, to.1));
    let (wide, high) = (2 * u64::from(to.0), 2 * u64::from(to.1));
    let width = usize::try_from(from.0).unwrap_or(usize::MAX);
    let mut out = Vec::with_capacity(across.len() * down.len());
    for &(top, bottom, y) in &down {
        for &(left, right, x) in &across {
            let at = |row: usize, column: usize| u64::from(plane[row * width + column]);
            let upper = at(top, left) * (wide - x) + at(top, right) * x;
            let lower = at(bottom, left) * (wide - x) + at(bottom, right) * x;
            let whole = wide * high;
            let value = (upper * (high - y) + lower * y + whole / 2) / whole;
            out.push(u8::try_from(value).unwrap_or(u8::MAX));
        }
    }
    out
}

/// The longest side of a picture the user brings, in pixels.
pub const MOST_SIDE: u32 = 8192;
/// The most pixels of a picture the user brings.
pub const MOST_PIXELS: u64 = 40_000_000;

/// A normalized PNG picture without a WebP thumbnail (used for `ControlNet` guidance images).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    pub png: Vec<u8>,
    pub size: (u32, u32),
}

/// A picture the user brought, as it is kept: a PNG, its small picture, and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub png: Vec<u8>,
    pub small: Vec<u8>,
    pub size: (u32, u32),
}

/// Validates and normalizes `bytes` (PNG, JPEG, or WebP) into a clean PNG with its dimensions,
/// without generating a WebP thumbnail.
///
/// # Errors
///
/// Tells why it is not kept: it is of another kind, broken, or larger than [`MOST_SIDE`] or
/// [`MOST_PIXELS`].
pub fn normalized(bytes: &[u8]) -> Result<Normalized, String> {
    normalized_within(bytes, MOST_SIDE, MOST_PIXELS)
}

/// `bytes`, a picture the user brought, as it is kept: a PNG as it is, a JPEG or a WebP made a
/// PNG, each with its small picture.
///
/// # Errors
///
/// Tells why it is not kept: it is of another kind, broken, or larger than [`MOST_SIDE`] or
/// [`MOST_PIXELS`].
pub fn imported(bytes: &[u8]) -> Result<Imported, String> {
    imported_within(bytes, MOST_SIDE, MOST_PIXELS)
}

/// As [`imported`], with sides of at most `most_side` pixels and at most `most_pixels`.
fn imported_within(bytes: &[u8], most_side: u32, most_pixels: u64) -> Result<Imported, String> {
    let norm = normalized_within(bytes, most_side, most_pixels)?;
    let small = small(&norm.png)?;
    Ok(Imported {
        png: norm.png,
        small,
        size: norm.size,
    })
}

/// As [`normalized`], with sides of at most `most_side` pixels and at most `most_pixels`.
fn normalized_within(bytes: &[u8], most_side: u32, most_pixels: u64) -> Result<Normalized, String> {
    let within = |(width, height): (u32, u32)| {
        if width.max(height) > most_side {
            Err(format!(
                "the picture is {width}x{height}: its sides are {most_side} pixels at most"
            ))
        } else if u64::from(width) * u64::from(height) > most_pixels {
            Err(format!(
                "the picture is {width}x{height}: it is {most_pixels} pixels at most"
            ))
        } else {
            Ok((width, height))
        }
    };
    let png = if bytes.starts_with(PNG_SIGNATURE) {
        within(png_size(bytes).ok_or("the PNG is broken: it tells no size")?)?;
        // what rides on it (texts, chunks unknown, bytes after its end) is not kept
        rewritten(bytes)?
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        let told = |error: zune_jpeg::errors::DecodeErrors| format!("the JPEG is broken: {error}");
        let options = zune_jpeg::zune_core::options::DecoderOptions::default()
            .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(Cursor::new(bytes), options);
        decoder.decode_headers().map_err(told)?;
        let (width, height) = decoder
            .dimensions()
            .ok_or("the JPEG is broken: it tells no size")?;
        let length = |pixels: usize| u32::try_from(pixels).unwrap_or(u32::MAX);
        let size = within((length(width), length(height)))?;
        let pixels = decoder.decode().map_err(told)?;
        // a camera keeps what it took as it took it, and tells how to turn it to be upright
        let orientation = decoder
            .exif()
            .and_then(|exif| exif_orientation(exif))
            .unwrap_or(1);
        let (pixels, size) = oriented(&pixels, 3, size, orientation);
        encoded(&pixels, size, ::png::ColorType::Rgb)?
    } else if bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        let told = |error: image_webp::DecodingError| format!("the WebP is broken: {error}");
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(told)?;
        let size = within(decoder.dimensions())?;
        let length = decoder
            .output_buffer_size()
            .ok_or("the WebP is too large")?;
        let mut pixels = vec![0; length];
        decoder.read_image(&mut pixels).map_err(told)?;
        let color = if decoder.has_alpha() {
            ::png::ColorType::Rgba
        } else {
            ::png::ColorType::Rgb
        };
        encoded(&pixels, size, color)?
    } else {
        return Err("the picture is no PNG, JPEG or WebP".into());
    };
    let size = png_size(&png).ok_or("the PNG is broken: it tells no size")?;
    Ok(Normalized { png, size })
}

/// The PNG `png` (of a size already checked) written anew with its pixels as they are: of the
/// same kind, depth, palette and transparency, and with what it tells of its colours (gamma,
/// chromaticities, sRGB); nothing else of it is kept.
fn rewritten(png: &[u8]) -> Result<Vec<u8>, String> {
    let broken = |error: &dyn std::fmt::Display| format!("the PNG is broken: {error}");
    let mut decoder = ::png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(::png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(|error| broken(&error))?;
    let length = reader
        .output_buffer_size()
        .ok_or_else(|| broken(&"it is too large"))?;
    let mut data = vec![0; length];
    let frame = reader
        .next_frame(&mut data)
        .map_err(|error| broken(&error))?;
    data.truncate(frame.buffer_size());
    let info = reader.info();
    let told =
        |error: ::png::EncodingError| format!("the picture could not be made a PNG: {error}");
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, info.width, info.height);
    encoder.set_color(info.color_type);
    encoder.set_depth(info.bit_depth);
    if let Some(palette) = &info.palette {
        encoder.set_palette(palette.to_vec());
    }
    if let Some(trns) = &info.trns {
        encoder.set_trns(trns.to_vec());
    }
    if let Some(gamma) = info.source_gamma {
        encoder.set_source_gamma(gamma);
    }
    if let Some(chromaticities) = info.source_chromaticities {
        encoder.set_source_chromaticities(chromaticities);
    }
    if let Some(intent) = info.srgb {
        encoder.set_source_srgb(intent);
    }
    let mut writer = encoder.write_header().map_err(told)?;
    writer.write_image_data(&data).map_err(told)?;
    writer.finish().map_err(told)?;
    Ok(out)
}

/// The orientation EXIF `exif` (from its TIFF header on) tells of its picture: 1 upright, 2 to
/// 8 turned or mirrored, if it tells one.
#[must_use]
pub fn exif_orientation(exif: &[u8]) -> Option<u16> {
    let little = match exif.get(..4)? {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let number = |at: usize, length: usize| -> Option<u32> {
        let bytes = exif.get(at..at + length)?;
        Some(bytes.iter().enumerate().fold(0, |value, (place, byte)| {
            let shift = if little { place } else { length - 1 - place };
            value | (u32::from(*byte) << (8 * shift))
        }))
    };
    let directory = usize::try_from(number(4, 4)?).ok()?;
    let entries = usize::try_from(number(directory, 2)?).ok()?;
    (0..entries).find_map(|entry| {
        let at = directory + 2 + entry * 12;
        (number(at, 2)? == 0x0112)
            .then(|| number(at + 8, 2))
            .flatten()
            .and_then(|value| u16::try_from(value).ok())
    })
}

/// `pixels` of `channels` bytes each, of `size`, turned upright as EXIF `orientation` says
/// (any other than 2 to 8 leaves them as they are), with their size then.
#[must_use]
pub fn oriented(
    pixels: &[u8],
    channels: usize,
    size: (u32, u32),
    orientation: u16,
) -> (Vec<u8>, (u32, u32)) {
    if !(2..=8).contains(&orientation) {
        return (pixels.to_vec(), size);
    }
    let length = |side: u32| usize::try_from(side).unwrap_or(usize::MAX);
    let (wide, high) = (length(size.0), length(size.1));
    // 5 to 8 swap the sides
    let across = orientation >= 5;
    let (out_wide, out_high) = if across { (high, wide) } else { (wide, high) };
    let mut out = Vec::with_capacity(pixels.len());
    for y in 0..out_high {
        for x in 0..out_wide {
            // where the pixel at (x, y) of the picture turned comes from
            let (from_x, from_y) = match orientation {
                2 => (wide - 1 - x, y),
                3 => (wide - 1 - x, high - 1 - y),
                4 => (x, high - 1 - y),
                5 => (y, x),
                6 => (y, high - 1 - x),
                7 => (wide - 1 - y, high - 1 - x),
                _ => (wide - 1 - y, x),
            };
            let start = (from_y * wide + from_x) * channels;
            out.extend_from_slice(&pixels[start..start + channels]);
        }
    }
    let size = if across { (size.1, size.0) } else { size };
    (out, size)
}

/// The value below which a mask paints nothing, of 255: the `mask_hipass_filter` of 0.1 the
/// inpaint node is drawn with ignores what is fainter.
const FAINT: u8 = 26;

/// The pixels of a picture as RGBA, eight bits a sample, with its size and whether it has
/// alpha.
type Rgba = (Vec<u8>, (u32, u32), bool);

/// The pixels of the PNG `png`, which is to be of `size` when one is given: see [`Rgba`]. Its
/// size is read from its header before its pixels, which are not read when it is another, or
/// more than [`MOST_PIXELS`].
fn rgba(png: &[u8], size: Option<(u32, u32)>) -> Result<Rgba, String> {
    let told = |error: &dyn std::fmt::Display| format!("no PNG it can read: {error}");
    let mut decoder = ::png::Decoder::new(Cursor::new(png));
    decoder.set_transformations(::png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|error| told(&error))?;
    let header = (reader.info().width, reader.info().height);
    if let Some(size) = size
        && header != size
    {
        return Err(format!(
            "it is {}x{}, and the picture {}x{}",
            header.0, header.1, size.0, size.1
        ));
    }
    if u64::from(header.0) * u64::from(header.1) > MOST_PIXELS {
        return Err(format!(
            "it is {}x{}: {MOST_PIXELS} pixels at most",
            header.0, header.1
        ));
    }
    let length = reader
        .output_buffer_size()
        .ok_or_else(|| told(&"it is too large"))?;
    let mut data = vec![0; length];
    let frame = reader.next_frame(&mut data).map_err(|error| told(&error))?;
    data.truncate(frame.buffer_size());
    let pixels: Vec<u8> = match frame.color_type {
        ::png::ColorType::Rgba => data,
        ::png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], u8::MAX])
            .collect(),
        ::png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
            .collect(),
        ::png::ColorType::Grayscale => data
            .iter()
            .flat_map(|&value| [value, value, value, u8::MAX])
            .collect(),
        ::png::ColorType::Indexed => return Err(told(&"its palette was not widened")),
    };
    let alpha = matches!(
        frame.color_type,
        ::png::ColorType::Rgba | ::png::ColorType::GrayscaleAlpha
    );
    Ok((pixels, (frame.width, frame.height), alpha))
}

/// Whether the mask pixel `pixel` (RGBA) paints: its red, as `LoadImageMask` reads it, is not
/// faint.
fn paints(pixel: &[u8]) -> bool {
    pixel[0] >= FAINT
}

/// Refuses `png` as the mask of a picture of `size` unless it is a PNG of that size that paints
/// some of it, not all: what it paints white is drawn again.
///
/// # Errors
///
/// Tells why the mask is refused.
pub fn mask_checked(png: &[u8], size: (u32, u32)) -> Result<(), String> {
    let (pixels, _, _) = rgba(png, Some(size)).map_err(|error| format!("mask: {error}"))?;
    let painted = pixels.chunks_exact(4).filter(|pixel| paints(pixel)).count();
    if painted == 0 {
        return Err("mask: it paints nothing".into());
    }
    if painted == pixels.len() / 4 {
        return Err("mask: it paints all the picture: ask for an edit of it instead".into());
    }
    Ok(())
}

/// `redrawn`, a picture drawn again where `mask` paints, with every pixel the mask does not
/// paint as it is in `original`, to the bit; a pixel drawn again keeps the alpha it had. Of the
/// samples of the original: RGBA when it has alpha, RGB otherwise.
///
/// # Errors
///
/// When a picture cannot be read, or the three are not of one size.
pub fn kept_outside(original: &[u8], redrawn: &[u8], mask: &[u8]) -> Result<Vec<u8>, String> {
    let (original, size, alpha) =
        rgba(original, None).map_err(|error| format!("the original: {error}"))?;
    let (redrawn, _, _) =
        rgba(redrawn, Some(size)).map_err(|error| format!("the picture drawn: {error}"))?;
    let (mask, _, _) = rgba(mask, Some(size)).map_err(|error| format!("the mask: {error}"))?;
    let channels = if alpha { 4 } else { 3 };
    let mut out = Vec::with_capacity(original.len() / 4 * channels);
    for ((kept, drawn), painted) in original
        .chunks_exact(4)
        .zip(redrawn.chunks_exact(4))
        .zip(mask.chunks_exact(4))
    {
        let pixel = if paints(painted) {
            [drawn[0], drawn[1], drawn[2], kept[3]]
        } else {
            [kept[0], kept[1], kept[2], kept[3]]
        };
        out.extend_from_slice(&pixel[..channels]);
    }
    let color = if alpha {
        ::png::ColorType::Rgba
    } else {
        ::png::ColorType::Rgb
    };
    encoded(&out, size, color)
}

/// The bytes of `text`: a data URL in base64 (`data:image/png;base64,...`) or base64 alone,
/// with or without its padding, its spaces and line breaks left out.
///
/// # Errors
///
/// When it is longer than `most` characters, or not in base64.
pub fn data_url(text: &str, most: usize) -> Result<Vec<u8>, String> {
    if text.len() > most {
        return Err(format!("it is longer than {most} characters"));
    }
    let text = text.trim();
    let text = match text.strip_prefix("data:") {
        Some(url) => url
            .split_once(";base64,")
            .map(|(_, data)| data)
            .ok_or("the data URL is not in base64")?,
        None => text,
    };
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let six = value(c).ok_or_else(|| format!("`{}` is not of base64", char::from(c)))?;
        bits = (bits << 6) | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xff).unwrap_or_default());
        }
    }
    Ok(out)
}

/// What a PNG starts with.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The size of the PNG `head` begins, read from its header.
#[must_use]
pub fn png_size(head: &[u8]) -> Option<(u32, u32)> {
    if !head.starts_with(PNG_SIGNATURE) || head.get(12..16) != Some(b"IHDR") {
        return None;
    }
    let number = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}

/// A picture that shows nothing: one transparent pixel, as a PNG. It is written over a
/// picture uploaded into `ComfyUI`, which has no way to delete one.
///
/// # Panics
///
/// Never: a pixel is always a PNG.
#[must_use]
pub fn blank() -> Vec<u8> {
    encoded(&[0; 4], (1, 1), ::png::ColorType::Rgba).expect("one pixel is a PNG")
}

/// `pixels` of `size` and `color`, eight bits a sample, as a PNG.
fn encoded(pixels: &[u8], size: (u32, u32), color: ::png::ColorType) -> Result<Vec<u8>, String> {
    let told =
        |error: ::png::EncodingError| format!("the picture could not be made a PNG: {error}");
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, size.0, size.1);
    encoder.set_color(color);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(told)?;
    writer.write_image_data(pixels).map_err(told)?;
    writer.finish().map_err(told)?;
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
            ((1344, 768), (384, 219)),
            ((832, 1216), (263, 384)),
            ((1024, 1024), (384, 384)),
            ((2048, 256), (384, 48)),
            ((384, 263), (384, 263)),
            ((100, 50), (100, 50)),
            ((8000, 16), (384, 1)),
        ] {
            assert_eq!(within(width, height), small, "{width}x{height}");
        }
    }

    #[test]
    fn a_picture_is_grown_to_whole_blocks_by_repeating_its_last_column_and_row() {
        // three by two of one channel
        let (grown, size) = padded(&[1, 2, 3, 4, 5, 6], 1, (3, 2));
        assert_eq!(size, (16, 16));
        let row = |at: usize| &grown[at * 16..][..16];
        let mut first = vec![1, 2];
        first.extend([3; 14]);
        let mut last = vec![4, 5];
        last.extend([6; 14]);
        assert_eq!(row(0), first);
        for at in 1..16 {
            assert_eq!(row(at), last, "row {at}");
        }
        // two channels, and a size of whole blocks kept as it is
        let pixels: Vec<u8> = (0..16 * 32 * 2)
            .map(|n| u8::try_from(n % 251).unwrap())
            .collect();
        assert_eq!(padded(&pixels, 2, (16, 32)), (pixels.clone(), (16, 32)));
        let (grown, size) = padded(&[9, 8], 2, (1, 1));
        assert_eq!(size, (16, 16));
        assert!(grown.chunks(2).all(|pixel| pixel == [9, 8]));
    }

    #[test]
    fn the_edges_of_a_small_picture_keep_their_colour_whatever_its_size() {
        // the WebP encoder leaves what is beyond a whole block, and a last odd column or row,
        // unset (dark green)
        for (width, height) in [
            (1344, 768),
            (1024, 1344),
            (293, 384),
            (262, 382),
            (263, 383),
        ] {
            let grey = drawn(width, height, 3, |_, _| [128, 128, 128]);
            let ((w, h), rgb) = decoded(&small(&grey).unwrap());
            let w = usize::try_from(w).unwrap();
            let h = usize::try_from(h).unwrap();
            let at = |x: usize, y: usize| &rgb[(y * w + x) * 3..][..3];
            for (x, y) in [(w - 1, 0), (w - 1, h / 2), (0, h - 1), (w - 1, h - 1)] {
                for value in at(x, y) {
                    assert!(
                        value.abs_diff(128) < 12,
                        "{width}x{height}: the pixel at {x},{y} is {:?}",
                        at(x, y)
                    );
                }
            }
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

    /// The size of the WebP `webp` and its pixels as RGBA, and whether it has alpha.
    fn decoded_rgba(webp: &[u8]) -> ((u32, u32), Vec<u8>, bool) {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(webp)).unwrap();
        let size = decoder.dimensions();
        let alpha = decoder.has_alpha();
        let mut data = vec![0; decoder.output_buffer_size().unwrap()];
        decoder.read_image(&mut data).unwrap();
        let rgba = if alpha {
            data
        } else {
            data.chunks(3)
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
                .collect()
        };
        (size, rgba, alpha)
    }

    #[test]
    fn a_small_picture_keeps_what_of_the_picture_is_transparent() {
        // the left half red and opaque, the right half blue and clear, of an odd size
        let (width, height) = (1001, 777);
        let cut = painted(width, height, true, |x, _| {
            if x < width / 2 {
                [230, 20, 20, 255]
            } else {
                [20, 20, 230, 0]
            }
        });
        let made = small(&cut).unwrap();
        let ((w, h), rgba, alpha) = decoded_rgba(&made);
        assert!(alpha, "a WebP with alpha");
        assert_eq!((w, h), within(width, height));
        let at = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..][..4];
        assert!(near(&at(40, 150)[..3], [230, 20, 20]), "{:?}", at(40, 150));
        assert_eq!(at(40, 150)[3], 255, "the opaque half");
        assert_eq!(at(w - 1, h - 1)[3], 0, "the clear half, to its edge");
        assert_eq!(at(300, 0)[3], 0);
        // an opaque picture of RGBA is a plain WebP, as before
        let opaque = small(&png(1001, 777, 4)).unwrap();
        assert!(!decoded_rgba(&opaque).2);
    }

    #[test]
    fn a_blank_picture_is_one_transparent_pixel() {
        let (pixels, size, alpha) = rgba(&blank(), None).unwrap();
        assert_eq!((pixels, size, alpha), (vec![0, 0, 0, 0], (1, 1), true));
    }

    #[test]
    fn a_picture_made_larger_takes_the_alpha_of_its_original_grown_with_it() {
        let original = painted(8, 4, true, |x, _| {
            if x < 4 {
                [200, 10, 10, 255]
            } else {
                [10, 10, 200, 0]
            }
        });
        let larger = painted(16, 8, false, |x, _| {
            if x < 8 {
                [201, 11, 11, 255]
            } else {
                [11, 11, 201, 255]
            }
        });
        let kept = alpha_grown(&original, &larger).unwrap();
        let (rgba, size, alpha) = rgba(&kept, None).unwrap();
        assert_eq!((size, alpha), ((16, 8), true));
        let at = |x: usize, y: usize| &rgba[(y * 16 + x) * 4..][..4];
        assert_eq!(at(0, 0), [201, 11, 11, 255], "its own colours");
        assert_eq!(at(15, 7), [11, 11, 201, 0]);
        assert_eq!(at(6, 3)[3], 255);
        assert_eq!(at(9, 3)[3], 0);
        // the edge between them is told between
        assert!((1..255).contains(&at(7, 3)[3]) || (1..255).contains(&at(8, 3)[3]));
        // an original with no alpha, or one opaque all through, leaves the picture as it is
        let opaque = painted(8, 4, true, |_, _| [5, 5, 5, 255]);
        assert_eq!(alpha_grown(&opaque, &larger).unwrap(), larger);
        assert_eq!(alpha_grown(&png(8, 4, 3), &larger).unwrap(), larger);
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

    /// The pixels of the PNG `png`, as RGB.
    fn pixels(png: &[u8]) -> ((u32, u32), Vec<u8>) {
        let mut decoder = ::png::Decoder::new(Cursor::new(png));
        decoder.set_transformations(::png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut data).unwrap();
        let channels = frame.color_type.samples();
        let rgb = data[..frame.buffer_size()]
            .chunks(channels)
            .flat_map(|pixel| pixel[..3].to_vec())
            .collect();
        ((frame.width, frame.height), rgb)
    }

    /// Whether `rgb` is near the colour `wanted`.
    fn near(rgb: &[u8], wanted: [u8; 3]) -> bool {
        rgb.iter()
            .zip(wanted)
            .all(|(got, wanted)| got.abs_diff(wanted) < 24)
    }

    /// A lossless WebP of `width` by `height`, red on the left and blue on the right.
    fn webp(width: u32, height: u32) -> Vec<u8> {
        let mut data = Vec::new();
        for _ in 0..height {
            for x in 0..width {
                data.extend(if x < width / 2 {
                    [230, 20, 20]
                } else {
                    [20, 20, 230]
                });
            }
        }
        let mut out = Vec::new();
        image_webp::WebPEncoder::new(&mut out)
            .encode(&data, width, height, image_webp::ColorType::Rgb8)
            .unwrap();
        out
    }

    #[test]
    fn a_picture_brought_as_png_jpeg_or_webp_is_kept_as_a_png_with_its_small_picture() {
        let given = png(64, 48, 4);
        let kept = imported(&given).unwrap();
        assert_eq!(kept.size, (64, 48));
        assert_eq!(kept.png, given, "a PNG is kept as it came");
        assert_eq!(decoded(&kept.small).0, (64, 48));
        for (bytes, kind) in [
            (include_bytes!("testdata/two-colours.jpg").to_vec(), "JPEG"),
            (webp(64, 48), "WebP"),
        ] {
            let kept = imported(&bytes).unwrap_or_else(|error| panic!("{kind}: {error}"));
            assert_eq!(kept.size, (64, 48), "{kind}");
            assert_eq!(png_size(&kept.png), Some((64, 48)), "{kind}");
            let ((width, _), rgb) = pixels(&kept.png);
            let at = |x: u32, y: u32| {
                let start = usize::try_from((y * width + x) * 3).unwrap();
                rgb[start..start + 3].to_vec()
            };
            assert!(near(&at(4, 20), [230, 20, 20]), "{kind}: {:?}", at(4, 20));
            assert!(near(&at(60, 20), [20, 20, 230]), "{kind}: {:?}", at(60, 20));
            assert_eq!(decoded(&kept.small).0, (64, 48), "{kind}");
        }
    }

    #[test]
    fn a_picture_that_is_of_another_kind_broken_or_too_large_is_refused_with_why() {
        let error = imported(b"GIF89a\x01\x00\x01\x00").unwrap_err();
        assert!(error.contains("PNG, JPEG or WebP"), "{error}");
        let given = png(64, 48, 3);
        assert!(imported(&given[..given.len() - 20]).is_err(), "cut short");
        let jpeg = include_bytes!("testdata/two-colours.jpg");
        assert!(imported(&jpeg[..jpeg.len() / 2]).is_err(), "cut short");
        assert!(imported(&webp(64, 48)[..30]).is_err(), "cut short");
        for bytes in [given.clone(), jpeg.to_vec(), webp(64, 48)] {
            let error = imported_within(&bytes, 32, 10_000).unwrap_err();
            assert!(error.contains("64x48") && error.contains("32"), "{error}");
            let error = imported_within(&bytes, 100, 1000).unwrap_err();
            assert!(error.contains("1000"), "{error}");
        }
    }

    #[test]
    fn the_size_of_a_png_is_read_from_its_head() {
        assert_eq!(png_size(&png(64, 48, 3)), Some((64, 48)));
        assert_eq!(png_size(&png(64, 48, 3)[..24]), Some((64, 48)));
        assert_eq!(png_size(b"not a png at all, not at all"), None);
    }

    #[test]
    fn the_orientation_of_a_jpeg_is_read_from_its_exif() {
        let little = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0,
        ];
        assert_eq!(exif_orientation(&little), Some(6));
        let big = [
            b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 8, 0, 0, 0, 0, 0,
            0,
        ];
        assert_eq!(exif_orientation(&big), Some(8));
        assert_eq!(exif_orientation(b"nonsense"), None);
        assert_eq!(exif_orientation(&little[..12]), None, "cut short");
    }

    #[test]
    fn a_picture_is_turned_as_its_orientation_says() {
        // three by two of one channel: 1 2 3 above 4 5 6
        let pixels = [1, 2, 3, 4, 5, 6];
        let turned = |orientation| oriented(&pixels, 1, (3, 2), orientation);
        assert_eq!(turned(1), (vec![1, 2, 3, 4, 5, 6], (3, 2)));
        assert_eq!(turned(2), (vec![3, 2, 1, 6, 5, 4], (3, 2)));
        assert_eq!(turned(3), (vec![6, 5, 4, 3, 2, 1], (3, 2)));
        assert_eq!(turned(4), (vec![4, 5, 6, 1, 2, 3], (3, 2)));
        assert_eq!(turned(5), (vec![1, 4, 2, 5, 3, 6], (2, 3)));
        assert_eq!(
            turned(6),
            (vec![4, 1, 5, 2, 6, 3], (2, 3)),
            "a quarter clockwise"
        );
        assert_eq!(turned(7), (vec![6, 3, 5, 2, 4, 1], (2, 3)));
        assert_eq!(
            turned(8),
            (vec![3, 6, 2, 5, 1, 4], (2, 3)),
            "a quarter the other way"
        );
        assert_eq!(turned(0), turned(1), "no orientation known");
        let rgb = [1, 1, 1, 2, 2, 2];
        assert_eq!(
            oriented(&rgb, 3, (2, 1), 6),
            (vec![1, 1, 1, 2, 2, 2], (1, 2))
        );
    }

    #[test]
    fn a_jpeg_taken_turned_is_kept_upright() {
        let kept = imported(include_bytes!("testdata/turned.jpg")).unwrap();
        assert_eq!(kept.size, (48, 64));
        let ((width, _), rgb) = pixels(&kept.png);
        let at = |x: u32, y: u32| {
            let start = usize::try_from((y * width + x) * 3).unwrap();
            rgb[start..start + 3].to_vec()
        };
        // the left of what was taken is above
        assert!(near(&at(24, 4), [230, 20, 20]), "{:?}", at(24, 4));
        assert!(near(&at(24, 60), [20, 20, 230]), "{:?}", at(24, 60));
    }

    /// A PNG of `width` by `height` whose pixels `colour` gives, with alpha when `alpha`.
    fn painted(
        width: u32,
        height: u32,
        alpha: bool,
        colour: impl Fn(u32, u32) -> [u8; 4],
    ) -> Vec<u8> {
        let channels = if alpha { 4 } else { 3 };
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| colour(x, y)[..channels].to_vec())
            .collect();
        let kind = if alpha {
            ::png::ColorType::Rgba
        } else {
            ::png::ColorType::Rgb
        };
        encoded(&pixels, (width, height), kind).unwrap()
    }

    /// A mask of `width` by `height` painted where `paints`.
    fn mask(width: u32, height: u32, paints: impl Fn(u32, u32) -> bool) -> Vec<u8> {
        painted(width, height, false, |x, y| {
            if paints(x, y) {
                [255; 4]
            } else {
                [0, 0, 0, 255]
            }
        })
    }

    #[test]
    fn a_mask_paints_some_of_a_picture_of_its_size() {
        let half = mask(8, 4, |x, _| x < 4);
        assert_eq!(mask_checked(&half, (8, 4)), Ok(()));
        let told = |png: &[u8], size| mask_checked(png, size).unwrap_err();
        assert!(told(&half, (8, 5)).contains("8x4"), "another size");
        assert!(told(&mask(8, 4, |_, _| false), (8, 4)).contains("nothing"));
        assert!(told(&mask(8, 4, |_, _| true), (8, 4)).contains("all"));
        assert!(told(b"not a png", (8, 4)).contains("PNG"));
        // what is nearly black paints nothing, as the node reads it
        let faint = painted(8, 4, false, |x, _| {
            if x < 4 {
                [25, 25, 25, 255]
            } else {
                [0, 0, 0, 255]
            }
        });
        assert!(told(&faint, (8, 4)).contains("nothing"));
    }

    #[test]
    fn what_the_mask_does_not_paint_is_the_original_to_the_pixel() {
        let original = painted(6, 2, true, |x, y| {
            [u8::try_from(x * 10 + y).unwrap(), 7, 9, 200]
        });
        let redrawn = painted(6, 2, false, |_, _| [250, 250, 250, 255]);
        let paints = mask(6, 2, |x, _| x >= 4);
        let kept = kept_outside(&original, &redrawn, &paints).unwrap();
        let mut decoder = ::png::Decoder::new(Cursor::new(&kept[..]));
        decoder.set_transformations(::png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut data).unwrap();
        assert_eq!(
            (frame.width, frame.height, frame.color_type),
            (6, 2, ::png::ColorType::Rgba)
        );
        let at = |x: usize, y: usize| data[(y * 6 + x) * 4..][..4].to_vec();
        for y in 0..2 {
            for x in 0..4 {
                let value = u8::try_from(x * 10 + y).unwrap();
                assert_eq!(at(x, y), [value, 7, 9, 200], "({x}, {y}) as it was");
            }
            for x in 4..6 {
                assert_eq!(
                    at(x, y),
                    [250, 250, 250, 200],
                    "({x}, {y}) redrawn, of the alpha it had"
                );
            }
        }
        let other = painted(5, 2, false, |_, _| [0; 4]);
        assert!(
            kept_outside(&original, &other, &paints).is_err(),
            "of another size"
        );
    }

    #[test]
    fn a_picture_comes_as_a_data_url_or_as_base64() {
        assert_eq!(
            data_url("data:image/png;base64,iVBORw0KGgo=", usize::MAX),
            Ok(b"\x89PNG\r\n\x1a\n".to_vec())
        );
        assert_eq!(
            data_url("aGVsbG8gd29ybGQ=", usize::MAX),
            Ok(b"hello world".to_vec())
        );
        assert_eq!(
            data_url("aGk", usize::MAX),
            Ok(b"hi".to_vec()),
            "without its padding"
        );
        assert_eq!(
            data_url(" aG\nVs bG8= ", usize::MAX),
            Ok(b"hello".to_vec()),
            "with spaces"
        );
        assert!(data_url("not*base64", usize::MAX).is_err());
        assert!(
            data_url("data:image/png,raw", usize::MAX).is_err(),
            "not in base64"
        );
    }

    /// The CRC of a PNG chunk of `bytes` (its kind and data).
    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A PNG chunk of `kind` holding `data`.
    fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
        out
    }

    /// A PNG of 68 bytes that tells it is `width` by `height` (RGBA) and holds no picture.
    fn claiming(width: u32, height: u32) -> Vec<u8> {
        let mut header = width.to_be_bytes().to_vec();
        header.extend_from_slice(&height.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut out = PNG_SIGNATURE.to_vec();
        out.extend(chunk(*b"IHDR", &header));
        out.extend(chunk(*b"IDAT", &[]));
        out.extend(chunk(*b"IEND", &[]));
        out
    }

    #[test]
    fn a_mask_or_a_picture_drawn_that_tells_another_size_is_refused_before_it_is_read() {
        for (width, height) in [(5000, 5000), (1_000_000, 1_000_000)] {
            let told = mask_checked(&claiming(width, height), (64, 64)).unwrap_err();
            assert!(
                told.contains(&format!("{width}x{height}")) && told.contains("64x64"),
                "{told}"
            );
            let original = png(8, 8, 3);
            let half = mask(8, 8, |x, _| x < 4);
            let told = kept_outside(&original, &claiming(width, height), &half).unwrap_err();
            assert!(told.contains(&format!("{width}x{height}")), "{told}");
            let told = kept_outside(&original, &original, &claiming(width, height)).unwrap_err();
            assert!(told.contains(&format!("{width}x{height}")), "{told}");
        }
    }

    #[test]
    fn a_data_url_longer_than_its_bound_is_refused_unread() {
        let text = "aGVsbG8gd29ybGQ=";
        assert_eq!(data_url(text, text.len()), Ok(b"hello world".to_vec()));
        let told = data_url(text, text.len() - 1).unwrap_err();
        assert!(told.contains("15"), "the bound: {told}");
    }

    /// The pixels of a PNG as they are kept, with how: its kind, depth, palette and alpha.
    type Kept = (
        Vec<u8>,
        ::png::ColorType,
        ::png::BitDepth,
        Option<Vec<u8>>,
        Option<Vec<u8>>,
    );

    /// The pixels of `png` as they are kept: see [`Kept`].
    fn kept(png: &[u8]) -> Kept {
        let mut decoder = ::png::Decoder::new(Cursor::new(png));
        decoder.set_transformations(::png::Transformations::IDENTITY);
        let mut reader = decoder.read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut data).unwrap();
        data.truncate(frame.buffer_size());
        let info = reader.info();
        (
            data,
            info.color_type,
            info.bit_depth,
            info.palette.as_ref().map(|palette| palette.to_vec()),
            info.trns.as_ref().map(|trns| trns.to_vec()),
        )
    }

    /// A PNG of 4 by 2 pixels of `color` and `depth`, of `data`, with `palette` and `trns`.
    fn made(
        color: ::png::ColorType,
        depth: ::png::BitDepth,
        data: &[u8],
        palette: Option<&[u8]>,
        trns: Option<&[u8]>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = ::png::Encoder::new(&mut out, 4, 2);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(palette) = palette {
            encoder.set_palette(palette.to_vec());
        }
        if let Some(trns) = trns {
            encoder.set_trns(trns.to_vec());
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_png_brought_is_written_anew_without_what_rides_on_it() {
        let plain = png(8, 4, 4);
        // a text chunk before its end, and more after it
        let end = plain.len() - 12;
        let mut riding = plain[..end].to_vec();
        riding.extend(chunk(
            *b"tEXt",
            b"Comment\0a payload that rides on the picture",
        ));
        riding.extend_from_slice(&plain[end..]);
        riding.extend_from_slice(b"more of the payload after the end");
        let brought = imported(&riding).unwrap();
        let text = String::from_utf8_lossy(&brought.png);
        assert!(!text.contains("payload"), "it rides no more");
        assert_eq!(kept(&brought.png), kept(&plain));
    }

    #[test]
    fn a_png_brought_keeps_its_kind_of_pixels_its_depth_its_palette_and_its_alpha() {
        use ::png::{BitDepth, ColorType};
        for given in [
            made(
                ColorType::Grayscale,
                BitDepth::One,
                &[0b1010_0000, 0b0101_0000],
                None,
                None,
            ),
            made(
                ColorType::Indexed,
                BitDepth::Two,
                &[0b0001_1011, 0b1110_0100],
                Some(&[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]),
                Some(&[255, 128, 0]),
            ),
            made(
                ColorType::Rgba,
                BitDepth::Sixteen,
                &(0..64).map(|n| n * 3).collect::<Vec<u8>>(),
                None,
                None,
            ),
            made(
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                &(0..16).map(|n| n * 16).collect::<Vec<u8>>(),
                None,
                None,
            ),
        ] {
            let brought = imported(&given).unwrap();
            assert_eq!(kept(&brought.png), kept(&given));
        }
    }

    #[test]
    fn normalized_strips_metadata_and_rejects_broken_images_without_webp_thumbnail() {
        let plain = png(12, 8, 3);
        let norm = normalized(&plain).unwrap();
        assert_eq!(norm.size, (12, 8));
        assert_eq!(kept(&norm.png), kept(&plain));

        assert!(normalized(b"not an image").is_err());
        assert!(normalized(&plain[..12]).is_err());
        assert!(normalized_within(&plain, 8, MOST_PIXELS).is_err());
    }
}
