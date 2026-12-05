//! Media for the AI intake: type and size checks, image resizing, audio duration.

use std::io::Cursor;

use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, GenericImageView};

use super::llm::PreparedImage;
use crate::error::AppError;

pub const MAX_MEDIA_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_AUDIO_SECS: f64 = 60.0;
pub const MAX_IMAGE_SIDE: u32 = 1280;
/// Photos smaller than this (shortest side) are too small to show a problem.
pub const MIN_IMAGE_SIDE: u32 = 200;

fn ext(key: &str) -> String {
    key.rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Images: jpg / png / webp only.
pub fn check_image_key(key: &str) -> Result<(), AppError> {
    match ext(key).as_str() {
        "jpg" | "jpeg" | "png" | "webp" => Ok(()),
        other => Err(AppError::BadRequest(format!(
            "unsupported image type `.{other}`; use jpg, png or webp"
        ))),
    }
}

/// Audio: m4a / mp3 / wav / ogg only. Returns (file name for the API, mime type).
pub fn audio_meta(key: &str) -> Result<(String, &'static str), AppError> {
    let e = ext(key);
    let mime = match e.as_str() {
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        other => {
            return Err(AppError::BadRequest(format!(
                "unsupported audio type `.{other}`; use m4a, mp3, wav or ogg"
            )))
        }
    };
    Ok((format!("voice.{e}"), mime))
}

/// Decode, shrink so the longest side is at most 1280 px, and re-encode as JPEG.
pub fn prepare_image(bytes: &[u8]) -> Result<PreparedImage, AppError> {
    let img = image::load_from_memory(bytes).map_err(|_| {
        AppError::BadRequest("could not read the image; use jpg, png or webp".into())
    })?;
    let (w, h) = img.dimensions();
    let img = if w.max(h) > MAX_IMAGE_SIDE {
        img.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, FilterType::Triangle)
    } else {
        img
    };
    let (width, height) = img.dimensions();
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img.to_rgb8())
        .map_err(|e| AppError::Internal(e.into()))?;
    Ok(PreparedImage {
        jpeg: out.into_inner(),
        width,
        height,
    })
}

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .map(u32::from_be_bytes)
}

fn be_u64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8)
        .and_then(|s| s.try_into().ok())
        .map(u64::from_be_bytes)
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
}

/// Duration in seconds for m4a (from the `mvhd` box) and wav (from the header), if known.
/// mp3 / ogg are only limited by size.
pub fn audio_duration_secs(bytes: &[u8], key: &str) -> Option<f64> {
    match ext(key).as_str() {
        "m4a" => {
            let p = bytes.windows(4).position(|w| w == b"mvhd")?;
            let version = *bytes.get(p + 4)?;
            let (timescale, duration) = if version == 1 {
                (be_u32(bytes, p + 24)?, be_u64(bytes, p + 28)?)
            } else {
                (be_u32(bytes, p + 16)?, u64::from(be_u32(bytes, p + 20)?))
            };
            (timescale > 0).then(|| duration as f64 / f64::from(timescale))
        }
        "wav" => {
            if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
                return None;
            }
            let mut at = 12;
            let mut byte_rate = None;
            while at + 8 <= bytes.len() {
                let id = &bytes[at..at + 4];
                let size = le_u32(bytes, at + 4)? as usize;
                if id == b"fmt " {
                    byte_rate = le_u32(bytes, at + 16);
                } else if id == b"data" {
                    let rate = byte_rate.filter(|r| *r > 0)?;
                    return Some(size as f64 / f64::from(rate));
                }
                at += 8 + size + (size % 2);
            }
            None
        }
        _ => None,
    }
}

/// Reject audio longer than 60 s (when the duration can be read).
pub fn check_audio(bytes: &[u8], key: &str) -> Result<(), AppError> {
    if let Some(secs) = audio_duration_secs(bytes, key) {
        if secs > MAX_AUDIO_SECS + 0.5 {
            return Err(AppError::BadRequest(format!(
                "voice note is {secs:.0} s long; the limit is 60 s"
            )));
        }
    }
    Ok(())
}

/// A WAV file of `secs` seconds of 8 kHz mono 8-bit silence (test helper).
pub fn silent_wav(secs: u32) -> Vec<u8> {
    let rate: u32 = 8000;
    let data_len = rate * secs;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes()); // byte rate
    v.extend_from_slice(&1u16.to_le_bytes()); // block align
    v.extend_from_slice(&8u16.to_le_bytes()); // bits
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.resize(44 + data_len as usize, 128);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, ImageFormat, Rgb};

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = ImageBuffer::from_fn(w, h, |x, y| Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).expect("png");
        out.into_inner()
    }

    #[test]
    fn images_are_resized_to_1280() {
        let p = prepare_image(&png(2560, 1440)).expect("prepare");
        assert_eq!((p.width, p.height), (1280, 720));
        assert_eq!(&p.jpeg[..2], &[0xFF, 0xD8], "jpeg");
        let small = prepare_image(&png(640, 480)).expect("prepare");
        assert_eq!((small.width, small.height), (640, 480));
        assert!(prepare_image(b"not an image").is_err());
    }

    #[test]
    fn types() {
        assert!(check_image_key("image/u/a.jpg").is_ok());
        assert!(check_image_key("image/u/a.webp").is_ok());
        assert!(check_image_key("image/u/a.heic").is_err());
        assert_eq!(audio_meta("voice/u/a.m4a").expect("m4a").1, "audio/mp4");
        assert!(audio_meta("voice/u/a.webm").is_err());
        assert!(audio_meta("voice/u/a.3gp").is_err());
    }

    #[test]
    fn durations() {
        let wav = silent_wav(70);
        assert_eq!(audio_duration_secs(&wav, "a.wav"), Some(70.0));
        assert!(check_audio(&wav, "a.wav").is_err());
        assert!(check_audio(&silent_wav(30), "a.wav").is_ok());

        // Minimal mvhd v0: timescale 1000, duration 45_000 (45 s), then 61 s.
        let mvhd = |ms: u32| {
            let mut b = vec![0, 0, 0, 108];
            b.extend_from_slice(b"mvhd");
            b.extend_from_slice(&[0, 0, 0, 0]); // version 0 + flags
            b.extend_from_slice(&[0; 8]); // creation + modification
            b.extend_from_slice(&1000u32.to_be_bytes());
            b.extend_from_slice(&ms.to_be_bytes());
            b
        };
        assert_eq!(audio_duration_secs(&mvhd(45_000), "a.m4a"), Some(45.0));
        assert!(check_audio(&mvhd(61_000), "a.m4a").is_err());
        assert_eq!(audio_duration_secs(b"no boxes here", "a.m4a"), None);
        assert!(
            check_audio(b"no boxes here", "a.m4a").is_ok(),
            "unknown duration is allowed"
        );
    }
}
