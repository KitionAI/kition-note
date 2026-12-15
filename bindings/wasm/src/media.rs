//! Local attachments get a lightweight picture in the reading view. No
//! recording or decoder is retained by the note after a cover is made.
use image::{Rgba, RgbaImage};
use kition_media_playback::{Bytes, VideoClock, audio, probe};

pub(super) fn cover(kind: &str, data: Vec<u8>) -> Option<RgbaImage> {
    if data.is_empty() || data.len() > 32 << 20 {
        return None;
    }
    let bytes: Bytes = data.into();
    if kind == "video" {
        let mut clock = VideoClock::open(bytes).ok()?;
        let frame = clock.at(0.).ok()?;
        let picture = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())?;
        if frame.width > 1280 || frame.height > 720 {
            return Some(image::DynamicImage::ImageRgba8(picture).thumbnail(1280, 720).to_rgba8());
        }
        return Some(picture);
    }
    let info = probe(&bytes).ok()?;
    let stream = info.audio?;
    if !(1..=120_000).contains(&info.duration_ms) || stream.channels > 2 || stream.sample_rate > 96_000 {
        return None;
    }
    let pcm = audio::decode(&bytes).ok()?;
    let mut picture = RgbaImage::new(640, 80);
    let n = pcm.samples.len();
    if n == 0 {
        return None;
    }
    // A long stereo waveform can exceed 32-bit range during multiplication.
    let at = |x: u32| (n as u64 * u64::from(x) / 640) as usize;
    for x in 0..640 {
        let start = at(x);
        let end = at(x + 1).max(start + 1);
        let peak = pcm.samples.get(start..end)?.iter().fold(0f32, |p, s| p.max(s.abs())).min(1.);
        let height = (peak * 36.).round() as u32;
        for y in 39 - height..=40 + height {
            picture.put_pixel(x, y, Rgba([100, 88, 210, 255]));
        }
    }
    Some(picture)
}
