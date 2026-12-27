use super::decoder::probe_audio_bytes;
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::errors::Error as SymphoniaError;
// BS.1770 K-weighting. The RLB numerator is deliberately unscaled.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}
impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
#[derive(Clone)]
struct Channel {
    shelf: Biquad,
    high: Biquad,
    history: [f32; 12],
    peak: f32,
}
impl Channel {
    fn new(rate: f64) -> Self {
        let k = (std::f64::consts::PI * 1681.97445 / rate).tan();
        let q = 0.70717524;
        let h = 10f64.powf(3.99984385 / 20.);
        let b = h.powf(0.49966677);
        let d = 1. + k/q + k*k;
        let shelf = Biquad {
            b: [(h+b*k/q+k*k)/d, 2.*(k*k-h)/d, (h-b*k/q+k*k)/d],
            a: [2.*(k*k-1.)/d, (1.-k/q+k*k)/d], z: [0.;2]
        };
        let j = (std::f64::consts::PI * 38.13547 / rate).tan();
        let t = j/0.50032704;
        let e = 1.+t+j*j;
        let high = Biquad { b: [1.,-2.,1.], a: [2.*(j*j-1.)/e,(1.-t+j*j)/e], z: [0.;2] };
        Self { shelf, high, history: [0.;12], peak: 0. }
    }

    // ITU-R BS.1770 Annex 2, four phases, coefficients in units of 1/8192.
    fn push_peak(&mut self, x: f32) {
        const A: [i16;12] = [14,90,-161,272,-487,1125,7964,-838,390,-218,122,-68];
        const B: [i16;12] = [-239,240,-424,730,-1364,3810,6388,-1641,832,-477,271,-155];
        self.history.copy_within(1..,0);
        self.history[11] = x;
        let mut y = [0f32;4];
        for (i,&sample) in self.history.iter().enumerate() {
            y[0] += sample * A[i] as f32;
            y[1] += sample * B[i] as f32;
            y[2] += sample * B[11-i] as f32;
            y[3] += sample * A[11-i] as f32;
        }
        self.peak = self.peak.max(x.abs());
        for v in y { self.peak = self.peak.max(v.abs()/8192.); }
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct TrackLevel {
    pub db: f32,
    peak: f32,
}
impl TrackLevel {
    pub fn gain(self) -> f32 {
        10f32.powf(-self.db / 20.).min(10f32.powf(6./20.)).min(10f32.powf(-1./20.) / self.peak.max(1e-8))
    }
}

struct LoudnessAccumulator {
    channels: usize,
    filters: Vec<Channel>,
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
            filters: vec![Channel::new(sr as f64);ch],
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
            for (&s, filter) in frame.iter().zip(&mut self.filters) {
                filter.push_peak(s);
                let v = filter.high.run(filter.shelf.run(s as f64));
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

    fn finish(mut self) -> Option<TrackLevel> {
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

        let mut peak = 0f32;
        for filter in &mut self.filters {
            for _ in 0..11 { filter.push_peak(0.); }
            peak = peak.max(filter.peak);
        }
        Some(TrackLevel { db: ((integrated_lufs + 14.) as f32).clamp(-24.,18.), peak })
    }
}

#[cfg(test)]
pub(super) fn measure_samples_loudness_db(samples: &[f32], sample_rate: u32, channels: u16) -> Option<f32> {
    let mut acc = LoudnessAccumulator::new(sample_rate, channels);
    acc.push_samples(samples);
    acc.finish().map(|m| m.db)
}

pub fn measure_bytes_loudness_db(bytes: Arc<Vec<u8>>) -> Option<f32> {
    measure_track_level(bytes).map(|m| m.db)
}

// Bind the peak to the exact encoded recording. A different master may share a track ID.
pub fn cached_track_level(bytes: &[u8], analyze: bool) -> Option<TrackLevel> {
    use sha2::{Digest, Sha256};
    let dir = crate::storage::app_data_dir().join("levels-v1");
    let path = dir.join(format!("{:x}", Sha256::digest(bytes)));
    if let Ok(data) = std::fs::read(&path) {
        if let Ok(level) = serde_json::from_slice::<TrackLevel>(&data) {
            if level.peak > 0. && level.db.is_finite() { return Some(level); }
        }
    }
    if !analyze { return None; }
    let level = measure_track_level(Arc::new(bytes.to_vec()))?;
    if let Ok(data) = serde_json::to_vec(&level) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(path, data);
    }
    Some(level)
}

fn measure_track_level(bytes: Arc<Vec<u8>>) -> Option<TrackLevel> {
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
                Err(_) => return None,
            };

            if packet.track_id() != track_id {
                continue;
            }

            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    if spec.channels.count() > 2 || spec.rate < 8000 { return None; }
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
                Err(SymphoniaError::DecodeError(_)) => return None,
                Err(SymphoniaError::ResetRequired) => {
                    decoder.reset();
                    continue;
                }
                Err(_) => return None,
            }
        }

        acc.and_then(LoudnessAccumulator::finish)
    })
    .ok()
    .flatten()
}

pub fn normalization_gain(loudness_db: Option<f32>) -> f32 {
    match loudness_db {
        Some(db) if db.is_finite() => 10_f32.powf(-db / 20.0).clamp(0.125, 1.0),
        _ => 0.90,
    }
}

pub fn effective_audio_volume(slider_value: f32, norm_gain: f32) -> f32 {
    let v = slider_value.clamp(0.0, 1.0);
    if v <= 0.001 {
        return 0.0;
    }
    (v.powf(2.2) * norm_gain).clamp(0.0, 2.0)
}

#[test]
fn track_normalization_and_peak_headroom() {
    for amplitude in [0.5, 0.1] {
        let mut acc = LoudnessAccumulator::new(48000, 2);
        for i in 0..48000 {
            let x = amplitude * (std::f32::consts::PI * i as f32 / 24.).sin();
            acc.push_samples(&[x, x]);
        }
        let m = acc.finish().unwrap();
        assert!((m.db - 20. * amplitude.log10() - 14.).abs() < 0.3);
        assert!((20. * (amplitude * m.gain()).log10() + 14.).abs() < 0.3);
        assert!((m.peak - amplitude).abs() < 0.03);
    }
    assert!(TrackLevel {db: -12., peak: 0.96}.gain() * 0.96 <= 0.892);
    assert!(TrackLevel {db: -12., peak: 0.01}.gain() <= 2.);
    assert_eq!(effective_audio_volume(0., 2.), 0.);
}
