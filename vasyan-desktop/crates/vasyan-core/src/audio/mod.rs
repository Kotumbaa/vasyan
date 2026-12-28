mod decoder;
#[cfg(feature = "desktop-audio")]
mod engine;
mod loudness;
#[cfg(feature = "desktop-audio")]
mod output;
#[cfg(feature = "desktop-audio")]
mod streaming;

#[cfg(feature = "desktop-audio")]
pub use decoder::{ProgressiveBuffer, SymphoniaSource};
#[cfg(feature = "desktop-audio")]
pub use engine::AudioEngine;
pub use loudness::{cached_track_level, effective_audio_volume, measure_bytes_loudness_db, normalization_gain};
#[cfg(feature = "desktop-audio")]
pub use streaming::{
    download_progressive_bytes as download_bytes_for_recovery, play_cached_bytes,
    play_cached_bytes_fade, play_from_source, play_from_source_with_autoplay,
    prefetch_progressive_bytes, prepare_and_play, prepare_and_play_fade,
    prepare_and_play_fade_stream, ActiveStreamSource, HlsSegment, LiveBytesReceiver,
};
#[cfg(all(test, feature = "desktop-audio"))]
#[allow(unused_imports)]
pub(crate) use streaming::download_progressive_bytes;

#[cfg(all(test, feature = "desktop-audio"))]
use crate::logger;
#[cfg(all(test, feature = "desktop-audio"))]
use loudness::measure_samples_loudness_db;
#[cfg(all(test, feature = "desktop-audio"))]
use output::{
    choose_buffer_size, format_boost_flags, AudioOutput, BOOST_DONE, BOOST_TIME_CRITICAL_OK,
};
#[cfg(all(test, feature = "desktop-audio"))]
use rodio::cpal;
#[cfg(all(test, feature = "desktop-audio"))]
use rodio::cpal::traits::HostTrait;
#[cfg(all(test, feature = "desktop-audio"))]
use rodio::Source;
#[cfg(all(test, feature = "desktop-audio"))]
use std::sync::atomic::Ordering;
#[cfg(all(test, feature = "desktop-audio"))]
use std::sync::Arc;
#[cfg(all(test, feature = "desktop-audio"))]
use std::thread;
#[cfg(all(test, feature = "desktop-audio"))]
use std::time::Duration;
#[cfg(all(test, feature = "desktop-audio"))]
mod tests {
    use super::*;

    #[test]
    fn test_choose_buffer_size() {
        let wide_range = cpal::SupportedBufferSize::Range {
            min: 0,
            max: u32::MAX,
        };
        assert!(matches!(
            choose_buffer_size(48_000, &wide_range),
            cpal::BufferSize::Fixed(7200)
        ));
        assert!(matches!(
            choose_buffer_size(44_100, &wide_range),
            cpal::BufferSize::Fixed(6615)
        ));

        let clamped_range = cpal::SupportedBufferSize::Range {
            min: 480,
            max: 4800,
        };
        assert!(matches!(
            choose_buffer_size(48_000, &clamped_range),
            cpal::BufferSize::Fixed(4800)
        ));

        assert!(matches!(
            choose_buffer_size(48_000, &cpal::SupportedBufferSize::Unknown),
            cpal::BufferSize::Fixed(7200)
        ));

        let bad_range = cpal::SupportedBufferSize::Range { min: 100, max: 50 };
        assert!(matches!(
            choose_buffer_size(48_000, &bad_range),
            cpal::BufferSize::Default
        ));
        assert!(matches!(
            choose_buffer_size(0, &wide_range),
            cpal::BufferSize::Default
        ));
    }

    #[test]
    #[ignore = "requires physical Windows WASAPI audio device"]
    fn test_audio_output_init_and_boost() {
        let host = cpal::default_host();
        if host.default_output_device().is_none() {
            println!("No default output device available; skipping hardware WASAPI check");
            return;
        }

        let output = AudioOutput::try_default().expect("AudioOutput::try_default should succeed");
        let mut flags = 0u8;
        for _ in 0..25 {
            flags = output.boost_flags.load(Ordering::Acquire);
            if (flags & BOOST_DONE) != 0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        for line in logger::snapshot() {
            println!("{line}");
        }
        println!("Boost status: {}", format_boost_flags(flags));

        #[cfg(windows)]
        {
            assert_ne!(
                flags & BOOST_DONE,
                0,
                "WASAPI audio callback should fire within 500ms"
            );
            assert_ne!(
                flags & BOOST_TIME_CRITICAL_OK,
                0,
                "SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) failed"
            );
        }
    }

    #[tokio::test]
    async fn test_streaming_symphonia_wav_and_loudness() {
        let sample_rate = 44_100_u32;
        let channels = 2_u16;
        let frames = sample_rate as usize * 2;
        let total_samples = frames * channels as usize;
        let mut pcm_i16 = Vec::with_capacity(total_samples);
        let mut pcm_f32 = Vec::with_capacity(total_samples);

        for i in 0..frames {
            let t = (i as f32) / (sample_rate as f32);
            let s = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.4;
            let q = (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
            let sf = (q as f32) / 32768.0;
            for _ in 0..channels {
                pcm_i16.push(q);
                pcm_f32.push(sf);
            }
        }

        let data_bytes_len = (pcm_i16.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_bytes_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes_len).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * channels as u32 * 2;
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * 2;
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes_len.to_le_bytes());
        for s in pcm_i16 {
            wav.extend_from_slice(&s.to_le_bytes());
        }

        let wav_arc = Arc::new(wav);
        let src = SymphoniaSource::open(Arc::clone(&wav_arc), 0).expect("open WAV at 0ms");
        assert_eq!(src.sample_rate(), sample_rate);
        assert_eq!(src.channels(), channels);
        assert_eq!(src.duration_ms(), 2000);
        let engine = AudioEngine::new();
        let rejected = play_cached_bytes(
            engine.clone(),
            wav_arc.as_ref().clone(),
            engine.next_epoch(),
            0.0,
            57_000,
            false,
        )
        .await;
        assert!(rejected.unwrap_err().starts_with(crate::recording::DURATION_MISMATCH));
        let streamed_count = src.count();
        assert_eq!(streamed_count, total_samples);

        let seek_src =
            SymphoniaSource::open(Arc::clone(&wav_arc), 1000).expect("open WAV at 1000ms");
        let seek_count = seek_src.count();
        let expected_half = sample_rate as usize * channels as usize;
        let diff = seek_count.abs_diff(expected_half);
        assert!(
            diff <= expected_half / 10,
            "seek_count={seek_count} expected ~{expected_half} (diff={diff})"
        );

        let expected_db = measure_samples_loudness_db(&pcm_f32, sample_rate, channels)
            .expect("samples loudness");
        let streamed_db = measure_bytes_loudness_db(wav_arc).expect("bytes loudness");
        assert!(
            (expected_db - streamed_db).abs() < 0.05,
            "loudness mismatch: expected={expected_db}, streamed={streamed_db}"
        );
    }

    #[test]
    fn test_fade_in_source_ramps_smoothly() {
        let samples = vec![1.0_f32; 400];
        let buf = rodio::buffer::SamplesBuffer::new(2, 2000, samples);
        let faded: Vec<f32> = engine::FadeInSource::new(buf, 100).collect();
        assert_eq!(faded.len(), 400);
        assert!(faded[0].abs() < 0.01, "first sample should start near zero: {}", faded[0]);
        assert!(faded[200] > 0.5 && faded[200] < 0.9, "midpoint should ramp smoothly: {}", faded[200]);
        assert!((faded[399] - 1.0).abs() < 0.01, "end sample should reach 1.0: {}", faded[399]);
    }
}
