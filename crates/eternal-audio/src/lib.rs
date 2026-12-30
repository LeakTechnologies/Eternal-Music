//! Platform audio output for Eternal.
//!
//! Implements the core [`AudioOutput`] contract on top of CPAL, so the domain
//! and application layers never learn which platform backend is in use.
//!
//! Sample-rate handling: the decoder emits f32 at the *stream's* rate, while
//! devices are usually fixed at one rate (commonly 48 kHz). We first try to open
//! the device at the stream rate so the common case needs no conversion at all;
//! only when the device cannot do it do we resample, with a phase-continuous
//! cubic interpolator that carries filter state across block boundaries.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eternal_core::playback::AudioOutput;
use eternal_core::probe::AudioFormat;

/// How much decoded audio may sit ahead of the device, in frames.
///
/// This is the buffer that absorbs scheduler jitter and short decode stalls. It
/// is also what paces decoding: the writer blocks once the buffer is full, so
/// the decoder runs at playback speed instead of free-running.
const BUFFER_FRAMES: usize = 8_192; // ~186 ms at 44.1 kHz

/// CPAL sink backed by the default output device.
pub struct CpalOutput {
    host: Option<cpal::Host>,
    stream: Option<cpal::Stream>,
    ring: Arc<Mutex<VecDeque<f32>>>,
    /// Signalled by the device callback when it frees buffer space.
    ring_space: Arc<Condvar>,
    /// Frames the device callback has consumed, shared with the audio thread.
    played: Arc<AtomicU64>,
    device_channels: u16,
    stream_rate: u32,
    stream_channels: u16,
    resampler: Option<Resampler>,
    format: Option<AudioFormat>,
}

impl CpalOutput {
    /// Create a sink. The device is not opened until the first [`AudioOutput::open`].
    pub fn new() -> Result<Self> {
        Ok(Self {
            host: None,
            stream: None,
            ring: Arc::new(Mutex::new(VecDeque::with_capacity(BUFFER_FRAMES * 4))),
            ring_space: Arc::new(Condvar::new()),
            played: Arc::new(AtomicU64::new(0)),
            device_channels: 2,
            stream_rate: 0,
            stream_channels: 0,
            resampler: None,
            format: None,
        })
    }

    /// List output devices, for a settings UI and for diagnosing "no sound".
    pub fn devices() -> Vec<String> {
        let mut names = Vec::new();
        if let Ok(devices) = cpal::default_host().output_devices() {
            for d in devices {
                let cfg = d
                    .default_output_config()
                    .map(|c| format!("{} Hz / {} ch", c.sample_rate(), c.channels()))
                    .unwrap_or_else(|_| "unsupported".into());
                names.push(cfg.to_string());
            }
        }
        names
    }

    /// Prefer a device configuration at `rate` so no resampling is needed.
    ///
    /// `supported_output_configs` can fail transiently while Windows is
    /// switching endpoints. That must not discard a usable default config: the
    /// default config is the endpoint's own negotiated shared-mode format.
    fn choose_config(device: &cpal::Device, rate: u32) -> Option<cpal::StreamConfig> {
        let preferred = device.supported_output_configs().ok().and_then(|ranges| {
            ranges
                .filter(|r| {
                    r.sample_format() == cpal::SampleFormat::F32
                        && r.channels() >= 2
                        && r.contains_rate(rate)
                })
                .max_by(|a, b| a.cmp_default_heuristics(b))
                .and_then(|r| r.try_with_sample_rate(rate))
        });
        let chosen = preferred.or_else(|| device.default_output_config().ok())?;

        Some(cpal::StreamConfig {
            channels: chosen.channels(),
            sample_rate: chosen.sample_rate(),
            // Moderate latency; large enough to survive scheduling jitter.
            buffer_size: cpal::BufferSize::Fixed(4096),
        })
    }
}

impl AudioOutput for CpalOutput {
    fn open(&mut self, format: AudioFormat) -> Result<()> {
        if self.format == Some(format) && self.stream.is_some() {
            return Ok(()); // already open for this stream
        }

        let host = match self.host.take() {
            Some(h) => h,
            None => cpal::default_host(),
        };

        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow!("no default output device"))?;
        let device_name = device
            .description()
            .map(|description| description.name().to_owned())
            .unwrap_or_else(|_| "default output device".to_owned());

        let config = Self::choose_config(&device, format.sample_rate_hz).ok_or_else(|| {
            anyhow!("device {device_name} exposes no usable f32 output configuration")
        })?;

        let device_channels = config.channels;
        let device_rate = config.sample_rate;
        if device_channels == 0 {
            return Err(anyhow!("device {device_name} reported zero channels"));
        }

        self.ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.played.store(0, Ordering::Relaxed);

        let ring = Arc::clone(&self.ring);
        let ring_space = Arc::clone(&self.ring_space);
        let played = Arc::clone(&self.played);

        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    // Real-time context: lock briefly, copy, unlock. No
                    // allocation and no other blocking work in here.
                    let channels = device_channels.max(1) as usize;
                    let mut ring = match ring.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    let mut underrun = false;
                    for out in data.chunks_exact_mut(channels) {
                        let mut ok = true;
                        for s in out.iter_mut() {
                            match ring.pop_front() {
                                Some(v) => *s = v,
                                None => {
                                    *s = 0.0;
                                    ok = false;
                                }
                            }
                        }
                        if !ok {
                            underrun = true;
                        }
                    }
                    if underrun {
                        // Drop the backlog so we resync rather than replay
                        // stale audio after the gap.
                        ring.clear();
                    }
                    let frames = (data.len() / channels) as u64;
                    played.fetch_add(frames, Ordering::Relaxed);
                    // Wake the writer now that buffer space exists.
                    ring_space.notify_all();
                },
                |err| eprintln!("[audio] stream error: {err}"),
                None,
            )
            .with_context(|| format!("building output stream for {device_name}"))?;

        stream
            .play()
            .with_context(|| format!("starting output stream for {device_name}"))?;

        // Prefer a straight conversion; only resample when the device rate differs.
        self.resampler = if device_rate == format.sample_rate_hz {
            None
        } else {
            Some(Resampler::new(
                format.sample_rate_hz,
                device_rate,
                format.channels,
                device_channels,
            ))
        };

        eprintln!(
            "[audio] {device_name}: stream {} Hz / {} ch -> device {} Hz / {} ch ({})",
            format.sample_rate_hz,
            format.channels,
            device_rate,
            device_channels,
            if self.resampler.is_some() {
                "resampling"
            } else {
                "native"
            }
        );

        self.device_channels = device_channels;
        self.stream_rate = format.sample_rate_hz;
        self.stream_channels = format.channels;
        self.format = Some(format);
        self.stream = Some(stream);
        self.host = Some(host);
        Ok(())
    }

    fn write(&mut self, samples: &[f32]) -> Result<usize> {
        if self.stream.is_none() {
            return Err(anyhow!("output not opened"));
        }
        let dev_ch = self.device_channels.max(1) as usize;
        if samples.is_empty() {
            return Ok(0);
        }

        let prepared: Vec<f32> = match self.resampler.as_mut() {
            Some(r) => r.process(samples),
            None => {
                if self.stream_channels != self.device_channels {
                    remap_channels(samples, self.stream_channels, self.device_channels)
                } else {
                    samples.to_vec()
                }
            }
        };

        let frames = prepared.len() / dev_ch;
        if frames == 0 {
            return Ok(0);
        }

        // Backpressure: block until the device has drained enough of the buffer.
        // This is what keeps the decoder running at playback speed. Without it the
        // decoder free-runs far ahead of the device, and the ring is repeatedly
        // cleared, which audibly truncates the stream.
        let capacity = BUFFER_FRAMES * dev_ch;
        let mut ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        while ring.len() + prepared.len() > capacity && self.stream.is_some() {
            let (guard, _timeout) = self
                .ring_space
                .wait_timeout(ring, std::time::Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner());
            ring = guard;
        }
        ring.extend(prepared.iter().copied());
        drop(ring);

        Ok(samples.len())
    }

    fn played_frames(&self) -> u64 {
        self.played.load(Ordering::Relaxed)
    }

    fn queued_frames(&self) -> u64 {
        let dev_ch = self.device_channels.max(1) as usize;
        let ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        (ring.len() / dev_ch) as u64
    }

    fn close(&mut self) {
        if let Some(s) = self.stream.take() {
            let _ = s.pause();
        }
        self.ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
        // Release any writer blocked on buffer space.
        self.ring_space.notify_all();
        self.resampler = None;
        self.format = None;
    }
}

/// Phase-continuous cubic-Hermite resampler for interleaved f32.
///
/// State carried across calls: trailing input samples plus a fractional read
/// position expressed relative to those samples, so concatenating the output of
/// successive calls is continuous.
struct Resampler {
    in_channels: usize,
    out_channels: usize,
    /// Input samples consumed per output sample.
    step: f64,
    pos: f64,
    tail: Vec<f32>,
}

impl Resampler {
    fn new(in_rate: u32, out_rate: u32, in_channels: u16, out_channels: u16) -> Self {
        Self {
            in_channels: in_channels.max(1) as usize,
            out_channels: out_channels.max(1) as usize,
            step: in_rate as f64 / out_rate as f64,
            pos: 0.0,
            tail: Vec::new(),
        }
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        let ic = self.in_channels;

        let mut src = std::mem::take(&mut self.tail);
        src.extend_from_slice(input);

        // `pos` is a frame index into `src`, so the bound must be in frames too.
        let total_frames = src.len() / ic;
        if total_frames < 4 {
            self.tail = src;
            return Vec::new();
        }

        let mut out: Vec<f32> =
            Vec::with_capacity((total_frames as f64 / self.step) as usize * self.out_channels + 8);

        while self.pos + 3.0 <= total_frames as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;

            for oc in 0..self.out_channels {
                let c = oc.min(ic - 1);
                let y0 = sample(&src, i, c, ic);
                let y1 = sample(&src, i + 1, c, ic);
                let y2 = sample(&src, i + 2, c, ic);
                let y3 = sample(&src, i + 3, c, ic);

                let a = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
                let b = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
                let cc = -0.5 * y0 + 0.5 * y2;
                let v = a * f * f * f + b * f * f + cc * f + y1;
                out.push(v.clamp(-1.0, 1.0));
            }

            self.pos += self.step;
        }

        // Re-anchor: keep from three frames before the cursor so the next call
        // still has a full interpolation window, and keep `pos` in step.
        let base = self.pos.floor() as usize;
        let keep_from = base.saturating_sub(3);
        self.tail = src[keep_from * ic..].to_vec();
        self.pos -= keep_from as f64;

        out
    }
}

#[inline]
fn sample(buf: &[f32], frame: usize, channel: usize, channels: usize) -> f32 {
    buf.get(frame * channels + channel).copied().unwrap_or(0.0)
}

/// Convert interleaved audio between channel counts (mono <-> stereo, up/downmix).
fn remap_channels(input: &[f32], in_ch: u16, out_ch: u16) -> Vec<f32> {
    let ic = in_ch.max(1) as usize;
    let oc = out_ch.max(1) as usize;
    let frames = input.len() / ic;
    let mut out = Vec::with_capacity(frames * oc);
    for f in 0..frames {
        let base = f * ic;
        match (ic, oc) {
            (1, 2) => {
                let v = input[base];
                out.push(v);
                out.push(v);
            }
            (2, 1) => out.push((input[base] + input[base + 1]) * 0.5),
            (2, 4) => {
                let l = input[base];
                let r = input[base + 1];
                out.extend_from_slice(&[l, r, 0.0, 0.0]);
            }
            (4, 2) => {
                out.push(input[base]);
                out.push(input[base + 1]);
            }
            _ => {
                for c in 0..oc {
                    out.push(if c < ic { input[base + c] } else { 0.0 });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_is_continuous_across_calls() {
        let mut r = Resampler::new(44_100, 48_000, 1, 1);
        let input: Vec<f32> = (0..44_100)
            .map(|i| ((i as f64 / 44_100.0) * 440.0 * std::f64::consts::TAU).sin() as f32)
            .collect();
        let mut all = Vec::new();
        // Feed in 1024-sample blocks, as the decoder does.
        for block in input.chunks(1024) {
            all.extend(r.process(block));
        }
        // 48 kHz for one second, give or take filter delay.
        assert!(
            all.len() > 47_000 && all.len() < 49_000,
            "expected ~48000 samples, got {}",
            all.len()
        );
        assert!(all.iter().all(|s| s.is_finite()));
        assert!(all.iter().all(|&s| (-1.0..=1.0).contains(&s)));
        // No discontinuity spikes between blocks.
        let max_jump = all
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(max_jump < 0.25, "discontinuity detected: {max_jump}");
    }

    #[test]
    fn resampler_ratio_is_preserved() {
        let mut r = Resampler::new(48_000, 44_100, 2, 2);
        let input = vec![0.1f32; 48_000 * 2];
        let out = r.process(&input);
        let ratio = (out.len() / 2) as f64 / 48_000.0;
        assert!((ratio - 0.91875).abs() < 0.01, "unexpected ratio {ratio}");
    }

    #[test]
    fn mono_to_stereo_duplicates() {
        let out = remap_channels(&[0.5, -0.5], 1, 2);
        assert_eq!(out, vec![0.5, 0.5, -0.5, -0.5]);
    }

    #[test]
    fn stereo_to_mono_averages() {
        let out = remap_channels(&[1.0, 0.0], 2, 1);
        assert_eq!(out, vec![0.5]);
    }

    #[test]
    fn stereo_passthrough_is_untouched() {
        let input = vec![0.1f32, 0.2, 0.3, 0.4];
        assert_eq!(remap_channels(&input, 2, 2), input);
    }
}
