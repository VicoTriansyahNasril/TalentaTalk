//! Upload validation for practice recordings: RIFF/WAVE, PCM 16-bit, mono, bounded rate and
//! duration. Runs before anything is stored or forwarded to the AI service.

pub const MAX_AUDIO_BYTES: usize = 1_536_000;
pub const MIN_DURATION_MS: u32 = 300;
pub const MAX_DURATION_MS: u32 = 15_000;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 48_000;
pub const WAV_MIME: &str = "audio/wav";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavInfo {
    pub sample_rate: u32,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    NotWav,
    Unsupported,
    SampleRate,
    TooShort,
    TooLong,
    Truncated,
}

impl AudioError {
    /// User-facing message (Indonesian).
    pub fn message(self) -> &'static str {
        match self {
            Self::NotWav => "Audio harus berformat WAV",
            Self::Unsupported => "Audio harus PCM 16-bit mono",
            Self::SampleRate => "Sample rate audio harus 8–48 kHz",
            Self::TooShort => "Rekaman terlalu pendek",
            Self::TooLong => "Rekaman maksimal 15 detik",
            Self::Truncated => "File audio rusak",
        }
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Parses the RIFF chunk list (skipping unknown chunks such as `LIST`) and checks the format.
pub fn inspect_wav(bytes: &[u8]) -> Result<WavInfo, AudioError> {
    inspect_wav_max(bytes, MAX_DURATION_MS)
}

/// [`inspect_wav`] with another maximum duration (conversation turns allow longer answers).
pub fn inspect_wav_max(bytes: &[u8], max_duration_ms: u32) -> Result<WavInfo, AudioError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudioError::NotWav);
    }
    let mut pos = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32_at(bytes, pos + 4).ok_or(AudioError::Truncated)? as usize;
        let body = pos + 8;
        match id {
            b"fmt " => {
                let chunk = bytes.get(body..body + 16).ok_or(AudioError::Truncated)?;
                format = Some((
                    u16_at(chunk, 0).unwrap_or_default(),
                    u16_at(chunk, 2).unwrap_or_default(),
                    u32_at(chunk, 4).unwrap_or_default(),
                    u16_at(chunk, 14).unwrap_or_default(),
                ));
            }
            b"data" => {
                let (audio_format, channels, rate, bits) = format.ok_or(AudioError::NotWav)?;
                if audio_format != 1 || channels != 1 || bits != 16 {
                    return Err(AudioError::Unsupported);
                }
                if !(MIN_SAMPLE_RATE..=MAX_SAMPLE_RATE).contains(&rate) {
                    return Err(AudioError::SampleRate);
                }
                if body + size > bytes.len() {
                    return Err(AudioError::Truncated);
                }
                let samples = (size / 2) as u64;
                let duration_ms = u32::try_from(samples * 1000 / u64::from(rate)).unwrap_or(u32::MAX);
                if duration_ms < MIN_DURATION_MS {
                    return Err(AudioError::TooShort);
                }
                if duration_ms > max_duration_ms {
                    return Err(AudioError::TooLong);
                }
                return Ok(WavInfo {
                    sample_rate: rate,
                    duration_ms,
                });
            }
            _ => {}
        }
        // Chunks are word aligned.
        pos = body.saturating_add(size).saturating_add(size % 2);
    }
    Err(if format.is_some() {
        AudioError::Truncated
    } else {
        AudioError::NotWav
    })
}

/// Builds a PCM WAV (tests, fixtures and the E2E smoke). `samples` are interleaved.
pub fn encode_wav(samples: &[i16], sample_rate: u32, channels: u16, bits: u16) -> Vec<u8> {
    let bytes_per_sample = u32::from(bits / 8);
    let data: Vec<u8> = if bits == 16 {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    } else {
        samples.iter().map(|s| ((s >> 8) + 128) as u8).collect()
    };
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(channels) * bytes_per_sample).to_le_bytes());
    out.extend_from_slice(&(u32::from(channels) * bytes_per_sample).to_le_bytes()[..2]);
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// A mono 16-bit sine tone of `ms` milliseconds (audible "speech" for the heuristic scorer).
pub fn tone_wav(ms: u32, sample_rate: u32) -> Vec<u8> {
    let n = (u64::from(sample_rate) * u64::from(ms) / 1000) as usize;
    let samples: Vec<i16> = (0..n)
        .map(|i| {
            let t = i as f32 / sample_rate as f32;
            ((t * 220.0 * std::f32::consts::TAU).sin() * 8000.0) as i16
        })
        .collect();
    encode_wav(&samples, sample_rate, 1, 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_pcm16_mono_wav() {
        let info = inspect_wav(&tone_wav(1200, 16_000)).unwrap();
        assert_eq!(
            info,
            WavInfo {
                sample_rate: 16_000,
                duration_ms: 1200
            }
        );
    }

    #[test]
    fn skips_unknown_chunks() {
        let wav = tone_wav(500, 16_000);
        // Insert an odd-sized LIST chunk (padded to even) between fmt and data.
        let mut with_list = wav[..36].to_vec();
        with_list.extend_from_slice(b"LIST");
        with_list.extend_from_slice(&3u32.to_le_bytes());
        with_list.extend_from_slice(b"abc\0");
        with_list.extend_from_slice(&wav[36..]);
        assert_eq!(inspect_wav(&with_list).unwrap().duration_ms, 500);
    }

    #[test]
    fn rejects_non_riff() {
        assert_eq!(inspect_wav(b"OggS\0\0\0\0\0\0\0\0\0\0"), Err(AudioError::NotWav));
        assert_eq!(inspect_wav(b""), Err(AudioError::NotWav));
    }

    #[test]
    fn rejects_stereo_and_8_bit() {
        let stereo = encode_wav(&vec![0; 32_000], 16_000, 2, 16);
        assert_eq!(inspect_wav(&stereo), Err(AudioError::Unsupported));
        let eight_bit = encode_wav(&vec![0; 16_000], 16_000, 1, 8);
        assert_eq!(inspect_wav(&eight_bit), Err(AudioError::Unsupported));
    }

    #[test]
    fn rejects_out_of_range_sample_rate() {
        assert_eq!(inspect_wav(&tone_wav(500, 4_000)), Err(AudioError::SampleRate));
        assert_eq!(inspect_wav(&tone_wav(500, 96_000)), Err(AudioError::SampleRate));
    }

    #[test]
    fn rejects_too_short_and_too_long() {
        assert_eq!(inspect_wav(&tone_wav(200, 16_000)), Err(AudioError::TooShort));
        assert_eq!(inspect_wav(&tone_wav(15_100, 8_000)), Err(AudioError::TooLong));
    }

    #[test]
    fn rejects_truncated_data() {
        let wav = tone_wav(1000, 16_000);
        assert_eq!(inspect_wav(&wav[..wav.len() - 10]), Err(AudioError::Truncated));
        assert_eq!(inspect_wav(&wav[..30]), Err(AudioError::Truncated));
    }
}
