use super::decoder::probe_audio_bytes;
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::errors::Error as SymphoniaError;
struct LoudnessAccumulator {
    channels: usize,
    sample_rate: usize,
    block_frames: usize,
    step_frames: usize,
    block_energies: Vec<f64>,
    ring: [f64; 4],
    ring_pos: usize,
    cur_energy: f64,
    frames_in_step: usize,
    frames_done: usize,
}

impl LoudnessAccumulator {
    fn new(sample_rate: u32, channels: u16) -> Self {
        let ch = channels.max(1) as usize;
        let sr = sample_rate.max(1) as usize;
        let block_frames = ((sr as f64 * 0.4).round() as usize).max(1);
        let step_frames = (block_frames / 4).max(1);
        Self {
            channels: ch,
            sample_rate: sr,
            block_frames,
            step_frames,
            block_energies: Vec::new(),
            ring: [0.0; 4],
            ring_pos: 0,
            cur_energy: 0.0,
            frames_in_step: 0,
            frames_done: 0,
        }
    }

    fn push_samples(&mut self, samples: &[f32]) {
        for frame in samples.chunks_exact(self.channels) {
            let mut frame_power = 0.0_f64;
            for &s in frame {
                let v = s as f64;
                frame_power += v * v;
            }
            self.cur_energy += frame_power;
            self.frames_in_step += 1;
            self.frames_done += 1;

            if self.frames_in_step >= self.step_frames {
                self.ring[self.ring_pos] = self.cur_energy / (self.step_frames as f64);
                self.ring_pos = (self.ring_pos + 1) % 4;
                self.cur_energy = 0.0;
                self.frames_in_step = 0;
                if self.frames_done >= self.block_frames {
                    let mean_block =
                        (self.ring[0] + self.ring[1] + self.ring[2] + self.ring[3]) * 0.25;
                    self.block_energies.push(mean_block);
                }
            }
        }
    }

    fn finish(self) -> Option<f32> {
        if self.frames_done < (self.sample_rate / 2).max(1)
            || self.frames_done < self.block_frames
            || self.block_energies.is_empty()
        {
            return None;
        }

        let abs_gate = 10_f64.powf((-70.0 + 0.691) / 10.0);
        let mut abs_sum = 0.0_f64;
        let mut abs_count = 0usize;
        for &e in &self.block_energies {
            if e > abs_gate {
                abs_sum += e;
                abs_count += 1;
            }
        }
        if abs_count == 0 {
            return None;
        }

        let ungated_mean = abs_sum / (abs_count as f64);
        let ungated_lufs = -0.691 + 10.0 * ungated_mean.log10();
        let rel_gate = 10_f64.powf(((ungated_lufs - 10.0) + 0.691) / 10.0);

        let mut rel_sum = 0.0_f64;
        let mut rel_count = 0usize;
        for &e in &self.block_energies {
            if e > abs_gate && e > rel_gate {
                rel_sum += e;
                rel_count += 1;
            }
        }
        if rel_count == 0 {
            return None;
        }

        let rel_mean = rel_sum / (rel_count as f64);
        let integrated_lufs = -0.691 + 10.0 * rel_mean.log10();
        if !integrated_lufs.is_finite() {
            return None;
        }

        Some(((integrated_lufs - (-14.0)) as f32).clamp(-24.0, 18.0))
    }
}

#[cfg(test)]
pub(super) fn measure_samples_loudness_db(samples: &[f32], sample_rate: u32, channels: u16) -> Option<f32> {
    let mut acc = LoudnessAccumulator::new(sample_rate, channels);
    acc.push_samples(samples);
    acc.finish()
}

pub fn measure_bytes_loudness_db(bytes: Arc<Vec<u8>>) -> Option<f32> {
    std::panic::catch_unwind(move || {
        let (mut format, track_id, mut decoder, _) = probe_audio_bytes(bytes).ok()?;

        let mut acc: Option<LoudnessAccumulator> = None;
        let mut sample_buf: Option<SampleBuffer<f32>> = None;

        loop {
            let packet = match format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            };

            if packet.track_id() != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let needed_samples = decoded.frames().saturating_mul(spec.channels.count());
                    if needed_samples == 0 {
                        continue;
                    }
                    let need_alloc = sample_buf
                        .as_ref()
                        .map_or(true, |b| b.capacity() < needed_samples);
                    if need_alloc {
                        sample_buf = Some(SampleBuffer::<f32>::new(
                            decoded.capacity().max(decoded.frames()) as u64,
                            spec,
                        ));
                    }
                    let buf = sample_buf.as_mut().expect("allocated");
                    buf.copy_interleaved_ref(decoded);
                    let a = acc.get_or_insert_with(|| {
                        LoudnessAccumulator::new(spec.rate, spec.channels.count() as u16)
                    });
                    a.push_samples(buf.samples());
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => break,
            }
        }

        acc.and_then(LoudnessAccumulator::finish)
    })
    .ok()
    .flatten()
}

pub fn normalization_gain(loudness_db: Option<f32>) -> f32 {
    match loudness_db {
        Some(db) if db.is_finite() => 10_f32.powf(-db / 20.0).clamp(0.25, 1.0),
        _ => 0.90,
    }
}

pub fn effective_audio_volume(slider_value: f32, norm_gain: f32) -> f32 {
    let v = slider_value.clamp(0.0, 1.0);
    if v <= 0.001 {
        return 0.0;
    }
    (v.powf(2.2) * norm_gain).clamp(0.0, 1.0)
}
