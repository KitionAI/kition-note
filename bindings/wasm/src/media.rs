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

/// One active local recording. The editor takes the samples once and asks
/// for the picture due on its playback clock, including after a seek.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) struct Recording {
    video: Option<VideoClock>,
    audio: Option<kition_media_playback::Pcm>,
    pub info: serde_json::Value,
}

#[cfg(any(target_arch = "wasm32", test))]
impl Recording {
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > 32 << 20 {
            return Err("expected a recording up to 32 MiB".into());
        }
        let data: Bytes = bytes.into();
        let metadata = probe(&data).map_err(|e| e.to_string())?;
        if !(1..=120000).contains(&metadata.duration_ms)
            || metadata.audio.as_ref().is_some_and(|a| !(1..=2).contains(&a.channels) || !(8000..=96000).contains(&a.sample_rate))
            || metadata.video.as_ref().is_some_and(|v| u64::from(v.width) * u64::from(v.height) > 4_194_304)
        {
            return Err("use a clip up to two minutes with mono or stereo audio and up to four megapixels".into());
        }
        let audio = metadata.audio.as_ref().map(|_| audio::decode(&data)).transpose().map_err(|e| e.to_string())?;
        let mut video = metadata.video.as_ref().map(|_| VideoClock::open(data)).transpose().map_err(|e| e.to_string())?;
        if audio.is_none() && video.is_none() {
            return Err("no playable tracks".into());
        }
        let (width, height) = if let Some(clock) = &mut video {
            let frame = clock.at(0.).map_err(|e| e.to_string())?;
            (frame.width, frame.height)
        } else {
            (0, 0)
        };
        let (rate, channels) = audio.as_ref().map_or((0, 0), |a| (a.rate, a.channels));
        let info = serde_json::json!({"duration":metadata.duration(),"rate":rate,"channels":channels,"width":width,"height":height});
        Ok(Self { video, audio, info })
    }

    pub fn samples(&mut self) -> Vec<f32> {
        self.audio.take().map(|audio| audio.samples).unwrap_or_default()
    }

    pub fn frame(&mut self, seconds: f64) -> Result<Vec<u8>, String> {
        let clock = self.video.as_mut().ok_or("no video")?;
        let frame = clock.at(seconds).map_err(|e| e.to_string())?;
        if self.info.get("width").and_then(serde_json::Value::as_u64) != Some(u64::from(frame.width))
            || self.info.get("height").and_then(serde_json::Value::as_u64) != Some(u64::from(frame.height))
        {
            return Err("video changed size".into());
        }
        Ok(frame.rgba.clone())
    }
}
