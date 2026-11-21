//! The miniature: a mod's picture made small enough to cross the conduit in one message (the user,
//! 2026-11-21: "the Overwatch shrinks the picture to a 150×150 thumbnail before sending it"). A
//! Dev Kit `preview.png` can be any size (845 KB for one of the user's mods), and a reply over
//! the conduit's 64 KiB drops the window's connection (`TODO.md`, step A4.3).
//!
//! Pure: PNG bytes in, PNG bytes out. The picture is fitted inside the card's 150×150, its shape
//! kept, by averaging the pixels each one covers; a picture that still encodes too large is made
//! smaller again, down to a size that can't (`STEPS`). Never larger than the picture was.

use std::io::Cursor;

/// The sides tried, largest first. The last is a guarantee: 96×96 RGBA is 36,864 bytes before
/// compression, under `MOST` whatever the picture holds.
const STEPS: [u32; 3] = [150, 120, 96];
/// The most a miniature may be: its data URL, with the reply around it, fits one 64 KiB message.
pub const MOST: usize = 40 * 1024;
/// Memory the decoder may take for one picture: 4096×4096 RGBA.
const DECODE_LIMIT: usize = 4096 * 4096 * 4;

/// Why a picture can't be made into a miniature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable(pub String);

/// The picture as a PNG of at most `MOST` bytes, inside 150×150.
pub fn miniature(png: &[u8]) -> Result<Vec<u8>, Unreadable> {
    let (width, height, rgba) = decode(png)?;
    for side in STEPS {
        let (w, h) = fit(width, height, side);
        let small = if (w, h) == (width, height) { rgba.clone() } else { shrink(&rgba, width, height, w, h) };
        let encoded = encode(&small, w, h)?;
        if encoded.len() <= MOST {
            return Ok(encoded);
        }
    }
    Err(Unreadable(format!("a {width}×{height} picture didn't encode under {MOST} bytes even at {}×{}", STEPS[2], STEPS[2])))
}

/// The picture's pixels as 8-bit RGBA.
fn decode(png: &[u8]) -> Result<(u32, u32, Vec<u8>), Unreadable> {
    let unreadable = |error: png::DecodingError| Unreadable(format!("it isn't a PNG that can be read: {error}"));
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(png), png::Limits { bytes: DECODE_LIMIT });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(unreadable)?;
    let size = reader.output_buffer_size().ok_or_else(|| Unreadable("its size overflows".into()))?;
    let mut buffer = vec![0; size];
    let frame = reader.next_frame(&mut buffer).map_err(unreadable)?;
    let pixels = &buffer[..frame.buffer_size()];
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err(Unreadable("its palette wasn't expanded".into())),
    };
    if frame.bit_depth != png::BitDepth::Eight || rgba.len() != frame.width as usize * frame.height as usize * 4 {
        return Err(Unreadable(format!("it decoded to an unexpected shape ({:?}, {:?})", frame.color_type, frame.bit_depth)));
    }
    Ok((frame.width, frame.height, rgba))
}

/// The size that fits inside `side`×`side` with the picture's shape, never larger than it is.
fn fit(width: u32, height: u32, side: u32) -> (u32, u32) {
    if width <= side && height <= side {
        return (width, height);
    }
    let longest = u64::from(width.max(height));
    let scale = |length: u32| ((u64::from(length) * u64::from(side)).div_ceil(longest).max(1)) as u32;
    (scale(width).min(side), scale(height).min(side))
}

/// Each new pixel is the average of the source pixels it covers, weighted by alpha so a
/// transparent edge doesn't darken the colour beside it.
fn shrink(rgba: &[u8], width: u32, height: u32, w: u32, h: u32) -> Vec<u8> {
    let (sw, sh, w64, h64) = (u64::from(width), u64::from(height), u64::from(w), u64::from(h));
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h64 {
        let (top, bottom) = (y * sh / h64, ((y + 1) * sh / h64).max(y * sh / h64 + 1));
        for x in 0..w64 {
            let (left, right) = (x * sw / w64, ((x + 1) * sw / w64).max(x * sw / w64 + 1));
            let mut sum = [0u64; 4];
            for sy in top..bottom {
                for sx in left..right {
                    let at = ((sy * sw + sx) * 4) as usize;
                    let alpha = u64::from(rgba[at + 3]);
                    for channel in 0..3 {
                        sum[channel] += u64::from(rgba[at + channel]) * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = (bottom - top) * (right - left);
            // A fully transparent pixel has no colour to keep.
            let colour = |channel: usize| sum[channel].checked_div(sum[3]).map_or(0, |value| value as u8);
            out.extend([colour(0), colour(1), colour(2), (sum[3] / count) as u8]);
        }
    }
    out
}

fn encode(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Unreadable> {
    let failed = |error: png::EncodingError| Unreadable(format!("its miniature couldn't be encoded: {error}"));
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(rgba).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let pixels: Vec<u8> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
        encode(&pixels, width, height).expect("encode")
    }

    fn size_of(png: &[u8]) -> (u32, u32) {
        let (w, h, _) = decode(png).expect("decode");
        (w, h)
    }

    #[test]
    fn a_large_picture_fits_the_card_with_its_shape() {
        let wide = picture(1000, 500, |x, y| [(x % 256) as u8, (y % 256) as u8, 90, 255]);
        let small = miniature(&wide).expect("miniature");
        assert!(small.len() <= MOST);
        assert_eq!(size_of(&small), (150, 75));
    }

    #[test]
    fn a_small_picture_keeps_its_size() {
        let tiny = picture(64, 40, |_, _| [10, 20, 30, 255]);
        assert_eq!(size_of(&miniature(&tiny).expect("miniature")), (64, 40));
    }

    #[test]
    fn noise_that_wont_compress_is_made_smaller_until_it_fits() {
        let mut seed = 0x2545_F491u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let noise: Vec<[u8; 4]> = (0..600 * 600).map(|_| next().to_le_bytes()).collect();
        let noisy = picture(600, 600, |x, y| noise[(y * 600 + x) as usize]);
        let small = miniature(&noisy).expect("miniature");
        assert!(small.len() <= MOST, "{}", small.len());
        assert!(size_of(&small).0 < 150, "150×150 noise can't fit, so a smaller step was taken");
    }

    #[test]
    fn transparency_doesnt_darken_a_colour_edge() {
        let half = picture(300, 300, |x, _| if x < 150 { [255, 0, 0, 255] } else { [0, 0, 0, 0] });
        let (_, _, rgba) = decode(&miniature(&half).expect("miniature")).expect("decode");
        let edge = &rgba[(74 * 4) as usize..(74 * 4 + 4) as usize];
        assert_eq!(edge[0], 255, "the red stays red beside the transparent half: {edge:?}");
    }

    #[test]
    fn what_isnt_a_png_is_refused_with_why() {
        assert!(miniature(b"not a picture").expect_err("refused").0.contains("isn't a PNG"));
        let mut truncated = picture(200, 200, |x, y| [x as u8, y as u8, 0, 255]);
        truncated.truncate(truncated.len() / 2);
        assert!(miniature(&truncated).is_err());
    }

    #[test]
    fn fit_never_enlarges_and_never_reaches_zero() {
        assert_eq!(fit(150, 150, 150), (150, 150));
        assert_eq!(fit(3000, 10, 150), (150, 1));
        assert_eq!(fit(10, 3000, 96), (1, 96));
    }
}
