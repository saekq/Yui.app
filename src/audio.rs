//! Sound files for the Echo Chamber: reading WAV files (any other kind is read by the
//! system's own decoder on Windows), everything brought to 44.1 kHz stereo, the bass
//! line followed for the lanterns, and a small track of the demo's own for the night
//! garden's studio. All of it hostile-input safe: sizes are checked before anything
//! is allocated, and a song is at most ten minutes.

/// Everything plays at this rate, in stereo.
pub const RATE: u32 = 44_100;
/// The longest song kept (frames).
pub const MAX_FRAMES: usize = RATE as usize * 600;
/// Frames per step of the bass envelope.
pub const ENV_BLOCK: usize = 1024;

/// A song ready to play: interleaved stereo at 44.1 kHz, and its bass envelope (one
/// value per `ENV_BLOCK` frames, 0..1).
#[derive(Clone, Debug)]
pub struct Song {
    pub pcm: Vec<i16>,
    pub bass: Vec<f32>,
}

impl Song {
    pub fn new(pcm: Vec<i16>) -> Song {
        let bass = bass_envelope(&pcm);
        Song { pcm, bass }
    }

    pub fn frames(&self) -> usize {
        self.pcm.len() / 2
    }

    /// The bass at a moment (seconds into the song), 0..1.
    pub fn bass_at(&self, secs: f32) -> f32 {
        if self.bass.is_empty() {
            return 0.0;
        }
        let f = (secs.max(0.0) * RATE as f32) / ENV_BLOCK as f32;
        let i = f.floor() as usize;
        let a = self.bass[i % self.bass.len()];
        let b = self.bass[(i + 1) % self.bass.len()];
        a + (b - a) * f.fract()
    }
}

/// Read a WAV file (PCM 8, 16, 24 or 32 bit, or 32 bit float; any number of channels)
/// as 44.1 kHz stereo. None for anything else.
pub fn decode_wav(d: &[u8]) -> Option<Vec<i16>> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    let u16_at = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) };
    let u32_at = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    let mut i = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut data: Option<&[u8]> = None;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let len = u32_at(i + 4)? as usize;
        let body = i + 8;
        let end = body.checked_add(len)?.min(d.len());
        if id == b"fmt " && len >= 16 {
            let mut tag = u16_at(body)?;
            let ch = u16_at(body + 2)?;
            let rate = u32_at(body + 4)?;
            let bits = u16_at(body + 14)?;
            // WAVE_FORMAT_EXTENSIBLE: the real format is in the sub-format
            if tag == 0xFFFE && len >= 26 {
                tag = u16_at(body + 24)?;
            }
            fmt = Some((tag, ch, rate, bits));
        } else if id == b"data" {
            data = Some(&d[body..end]);
        }
        i = body + len + (len & 1);
    }
    let (tag, ch, rate, bits) = fmt?;
    let data = data?;
    if ch == 0 || ch > 8 || !(4_000..=192_000).contains(&rate) {
        return None;
    }
    let bps = (bits as usize).div_ceil(8);
    let frame = bps * ch as usize;
    if frame == 0 {
        return None;
    }
    let sample = |s: &[u8]| -> Option<f32> {
        Some(match (tag, bits) {
            (1, 8) => (s[0] as f32 - 128.0) / 128.0,
            (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
            (1, 24) => (((s[0] as i32) << 8 | (s[1] as i32) << 16 | (s[2] as i32) << 24) >> 8) as f32 / 8_388_608.0,
            (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]).clamp(-1.0, 1.0),
            _ => return None,
        })
    };
    let n = (data.len() / frame).min(MAX_FRAMES * rate as usize / RATE as usize + 1);
    let mut stereo: Vec<f32> = Vec::with_capacity(n * 2);
    for f in 0..n {
        let base = f * frame;
        let l = sample(&data[base..base + bps])?;
        let r = if ch >= 2 { sample(&data[base + bps..base + 2 * bps])? } else { l };
        stereo.push(l);
        stereo.push(r);
    }
    Some(resample_stereo(&stereo, rate))
}

/// Interleaved stereo at any rate to 44.1 kHz i16 (linear interpolation; at most ten
/// minutes).
pub fn resample_stereo(src: &[f32], rate: u32) -> Vec<i16> {
    let frames = src.len() / 2;
    if frames == 0 {
        return Vec::new();
    }
    let out_frames = ((frames as u64 * RATE as u64 / rate.max(1) as u64) as usize).min(MAX_FRAMES);
    let mut out = Vec::with_capacity(out_frames * 2);
    let step = rate as f64 / RATE as f64;
    for i in 0..out_frames {
        let p = i as f64 * step;
        let j = p as usize;
        let k = (p - j as f64) as f32;
        for c in 0..2 {
            let a = src.get(j * 2 + c).copied().unwrap_or(0.0);
            let b = src.get((j + 1) * 2 + c).copied().unwrap_or(a);
            out.push(((a + (b - a) * k) * 32767.0).clamp(-32768.0, 32767.0) as i16);
        }
    }
    out
}

/// How the bass moves through a song: a low pass at about 150 Hz, its loudness per
/// block, shaped so the beats stand out (0..1).
pub fn bass_envelope(pcm: &[i16]) -> Vec<f32> {
    let frames = pcm.len() / 2;
    let blocks = frames.div_ceil(ENV_BLOCK);
    let mut out = Vec::with_capacity(blocks);
    let k = 1.0 - (-2.0 * std::f32::consts::PI * 150.0 / RATE as f32).exp();
    let mut lp = 0.0f32;
    for b in 0..blocks {
        let mut sum = 0.0f32;
        let start = b * ENV_BLOCK;
        let end = (start + ENV_BLOCK).min(frames);
        for f in start..end {
            let m = (pcm[f * 2] as f32 + pcm[f * 2 + 1] as f32) / 65536.0;
            lp += (m - lp) * k;
            sum += lp * lp;
        }
        out.push((sum / (end - start).max(1) as f32).sqrt());
    }
    // relative to the song's own loud parts, the quiet floor taken away
    let mut sorted = out.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let hi = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(1.0).max(1e-4);
    let lo = sorted.get(sorted.len() * 20 / 100).copied().unwrap_or(0.0);
    for v in out.iter_mut() {
        *v = ((*v - lo) / (hi - lo).max(1e-4)).clamp(0.0, 1.0).powf(1.6);
    }
    out
}

/// The studio's record: eight bars of a slow, soft loop (a round kick, a warm bass
/// walking A minor, F, C, G, a pad, a hush of hats), made here so the demo needs no
/// file. About 21 seconds; it loops.
pub fn demo_track() -> Vec<i16> {
    let bpm = 92.0f32;
    let beat = 60.0 / bpm;
    let bars = 8;
    let frames = (bars as f32 * 4.0 * beat * RATE as f32) as usize;
    let mut out = vec![0i16; frames * 2];
    let roots = [57.0f32, 53.0, 48.0, 55.0];
    let midi = |n: f32| 440.0 * 2f32.powf((n - 69.0) / 12.0);
    let tau = std::f32::consts::TAU;
    let mut noise = 0x2545_F491u32;
    let mut hp = 0.0f32;
    let mut last_n = 0.0f32;
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        let b = t / beat;
        let bar = (b / 4.0) as usize % 4;
        let in_beat = b.fract() * beat;
        let root = roots[bar];
        // the kick on 1 and 3, and a soft one before 3
        let kb = b % 4.0;
        let kt = if kb < 2.0 { (kb % 2.0) * beat } else { (kb - 2.0) * beat };
        let kick = {
            let f = 45.0 + 80.0 * (-kt * 28.0).exp();
            (tau * f * kt).sin() * (-kt * 7.0).exp() * 0.55
        };
        let ghost = if (kb - 1.5).abs() < 0.5 && kb >= 1.5 {
            let gt = (kb - 1.5) * beat;
            (tau * 50.0 * gt).sin() * (-gt * 12.0).exp() * 0.2
        } else {
            0.0
        };
        // the bass: the root each beat, an octave jump on the off beat, round and warm
        let note = if b.fract() < 0.5 { root - 12.0 } else { root };
        let bf = midi(note);
        let env = (in_beat * 40.0).min(1.0) * (-in_beat * 2.2).exp();
        let bass = ((tau * bf * t).sin() + 0.3 * (tau * bf * 2.0 * t).sin()) * env * 0.33;
        // the pad: the chord, slow and wide, a little apart in each ear
        let chord = [root, root + if bar == 0 { 3.0 } else { 4.0 }, root + 7.0];
        let mut pl = 0.0;
        let mut pr = 0.0;
        for (k, n) in chord.iter().enumerate() {
            let f = midi(*n + 12.0);
            pl += (tau * f * 1.002 * t + k as f32).sin();
            pr += (tau * f * 0.998 * t + k as f32 * 1.7).sin();
        }
        let bar_t = (b % 4.0) * beat;
        let swell = (bar_t * 1.2).min(1.0) * (0.7 + 0.3 * (t * 0.5).sin());
        // the hats: a little filtered noise on the off beats
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        let n = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
        hp = 0.85 * (hp + n - last_n);
        last_n = n;
        let ht = ((b + 0.5).fract()) * beat;
        let hat = hp * (-ht * 60.0).exp() * 0.06;
        let l = kick + ghost + bass + pl * 0.035 * swell + hat * 0.8;
        let r = kick + ghost + bass + pr * 0.035 * swell + hat * 1.2;
        out[i * 2] = (l.clamp(-1.0, 1.0) * 26_000.0) as i16;
        out[i * 2 + 1] = (r.clamp(-1.0, 1.0) * 26_000.0) as i16;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, ch: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&ch.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * ch as u32 * bits as u32 / 8).to_le_bytes());
        v.extend_from_slice(&(ch * bits / 8).to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn wav_files_read_and_bad_ones_are_refused() {
        // a second of mono 22050 Hz becomes a second of stereo 44100 Hz
        let data: Vec<u8> = (0..22050).flat_map(|i| (((i as f32 * 0.05).sin() * 8000.0) as i16).to_le_bytes()).collect();
        let pcm = decode_wav(&wav(22050, 1, 16, &data)).expect("reads");
        assert_eq!(pcm.len(), 44100 * 2);
        assert_eq!(pcm[0], pcm[1]);
        assert!(decode_wav(b"RIFF....WAVE").is_none());
        assert!(decode_wav(&wav(1, 1, 16, &data)).is_none());
        assert!(decode_wav(&wav(44100, 1, 12, &data)).is_none());
        let mut cut = wav(44100, 2, 16, &data);
        cut.truncate(60);
        let _ = decode_wav(&cut);
    }

    #[test]
    fn the_demo_track_has_a_beat() {
        let song = Song::new(demo_track());
        assert!(song.frames() > RATE as usize * 15);
        // the kick lands on the first beat: louder bass than half a beat later
        let beat = 60.0 / 92.0;
        assert!(song.bass_at(0.02) > song.bass_at(beat * 0.55));
    }
}
