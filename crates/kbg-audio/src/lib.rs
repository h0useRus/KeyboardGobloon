//! The default microphone through cpal, as 16 kHz mono samples, whatever the device records, louder
//! or quieter by the user's volume. It is open only while a [`Capture`] is held. From Joystick Gobloon's gob-voice.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

/// The sample rate the recognizer gets.
pub const SAMPLE_RATE: u32 = 16_000;

/// The highest volume in percent: enough for a quiet microphone that Windows does not boost.
pub const MAX_VOLUME: u32 = 400;

/// No audio for this long from an open microphone: it is gone. A device that disappears (a
/// headset switched off or out of range) may just stop delivering, without an error.
const STALL: Duration = Duration::from_secs(2);

/// How long a freshly opened microphone may take to deliver its first audio (a Bluetooth headset
/// switching to its hands-free profile takes seconds) before it counts as stalled.
const STARTUP: Duration = Duration::from_secs(10);

/// The open microphone. Dropping it closes the device.
pub struct Capture {
    _stream: cpal::Stream,
    health: Arc<Health>,
    controls: Arc<Controls>,
    name: String,
}

/// Between the owner and the audio thread.
struct Controls {
    /// The volume in percent.
    volume: AtomicU32,
    /// Peak of the last block after the volume, as `f32` bits.
    level: AtomicU32,
}

impl Controls {
    fn new(volume: u32) -> Arc<Self> {
        Arc::new(Self {
            volume: AtomicU32::new(volume.min(MAX_VOLUME)),
            level: AtomicU32::new(0),
        })
    }
}

/// Whether the stream still delivers, written on the audio thread.
struct Health {
    opened: Instant,
    /// When audio last came in, in milliseconds since `opened` plus one; 0 = not yet.
    last: AtomicU64,
    /// The stream reported an error it does not recover from.
    failed: AtomicBool,
}

impl Health {
    fn now(&self) -> u64 {
        u64::try_from(self.opened.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

impl Capture {
    /// Opens the default microphone with `volume` in percent (100 = as recorded) and calls `sink`
    /// with 16 kHz mono samples on the audio thread; `sink` must not block.
    pub fn open(volume: u32, sink: impl FnMut(&[f32]) + Send + 'static) -> Result<Self, String> {
        let text = |e: cpal::Error| e.to_string();
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone found")?;
        let supported = device.default_input_config().map_err(text)?;
        let config = supported.config();
        let controls = Controls::new(volume);
        let mixer = Mixer::new(
            config.channels.into(),
            config.sample_rate,
            controls.clone(),
            sink,
        );
        let health = Arc::new(Health {
            opened: Instant::now(),
            last: AtomicU64::new(0),
            failed: AtomicBool::new(false),
        });
        let h = health.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, mixer, h),
            SampleFormat::I16 => build::<i16>(&device, config, mixer, h),
            SampleFormat::I32 => build::<i32>(&device, config, mixer, h),
            SampleFormat::U16 => build::<u16>(&device, config, mixer, h),
            SampleFormat::U8 => build::<u8>(&device, config, mixer, h),
            SampleFormat::F64 => build::<f64>(&device, config, mixer, h),
            other => return Err(format!("sample format {other}")),
        }
        .map_err(text)?;
        stream.play().map_err(text)?;
        Ok(Self {
            _stream: stream,
            health,
            controls,
            name: device.to_string(),
        })
    }

    /// The microphone's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Peak of the last block after the volume, 0.0..=1.0 (1.0 = cut off).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.controls.level.load(Ordering::Relaxed))
    }

    /// Changes the volume while the microphone is open; louder samples are cut off.
    pub fn set_volume(&self, volume: u32) {
        let volume = volume.min(MAX_VOLUME);
        self.controls.volume.store(volume, Ordering::Relaxed);
    }

    /// Audio has come in: what is said now is recorded.
    pub fn listening(&self) -> bool {
        self.health.last.load(Ordering::Relaxed) != 0
    }

    /// The microphone stopped working (disconnected, or the system switched it off).
    pub fn lost(&self) -> bool {
        let h = &self.health;
        h.failed.load(Ordering::Relaxed) || stalled(h.now(), h.last.load(Ordering::Relaxed))
    }
}

/// No audio for too long: `now` and `last` as in [`Health`] (`last` 0 = none yet).
fn stalled(now: u64, last: u64) -> bool {
    let (since, limit) = match last {
        0 => (now, STARTUP),
        last => (now.saturating_sub(last - 1), STALL),
    };
    u128::from(since) > limit.as_millis()
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut mixer: Mixer<impl FnMut(&[f32]) + Send + 'static>,
    health: Arc<Health>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let errors = health.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            health.last.store(health.now() + 1, Ordering::Relaxed);
            mixer.push(data);
        },
        move |e| {
            if fatal(e.kind()) {
                errors.failed.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

/// A stream error after which no more audio comes. `DeviceChanged` means the stream was rerouted
/// and keeps running.
fn fatal(kind: cpal::ErrorKind) -> bool {
    use cpal::ErrorKind as K;
    !matches!(
        kind,
        K::Xrun | K::DeviceChanged | K::DeviceBusy | K::RealtimeDenied
    )
}

/// Mixes the channels down to mono and resamples to [`SAMPLE_RATE`] (linear: speech needs no
/// better).
struct Mixer<F> {
    channels: usize,
    /// Input samples per output sample.
    step: f64,
    /// Position of the next output sample after `last` (0.0), in input samples.
    pos: f64,
    last: f32,
    out: Vec<f32>,
    controls: Arc<Controls>,
    sink: F,
}

impl<F: FnMut(&[f32])> Mixer<F> {
    fn new(channels: usize, rate: u32, controls: Arc<Controls>, sink: F) -> Self {
        Self {
            channels: channels.max(1),
            step: f64::from(rate) / f64::from(SAMPLE_RATE),
            pos: 1.0,
            last: 0.0,
            out: Vec::new(),
            controls,
            sink,
        }
    }

    fn push<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        self.out.clear();
        let volume = self.controls.volume.load(Ordering::Relaxed) as f32 / 100.0;
        let gain = volume / self.channels as f32;
        let mut peak = 0.0f32;
        for frame in data.chunks_exact(self.channels) {
            let sum: f32 = frame.iter().map(|s| f32::from_sample(*s)).sum();
            let sample = (sum * gain).clamp(-1.0, 1.0);
            peak = peak.max(sample.abs());
            // Output samples that fall between the previous input sample and this one.
            while self.pos <= 1.0 {
                self.out
                    .push(self.last + (sample - self.last) * self.pos as f32);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.last = sample;
        }
        self.controls.level.store(peak.to_bits(), Ordering::Relaxed);
        if !self.out.is_empty() {
            (self.sink)(&self.out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_format_becomes_16_khz_mono() {
        for (rate, channels) in [(48_000, 2), (44_100, 1), (16_000, 1), (8_000, 2)] {
            let mut got = Vec::new();
            let mut mixer = Mixer::new(channels, rate, Controls::new(100), |s: &[f32]| {
                got.extend_from_slice(s)
            });
            // One second at half level, in blocks as a device gives them.
            let block = vec![i16::MAX / 2; 480 * channels];
            for _ in 0..rate / 480 {
                mixer.push(&block);
            }
            let seconds = f64::from(rate / 480 * 480) / f64::from(rate);
            let wanted = seconds * f64::from(SAMPLE_RATE);
            assert!((got.len() as f64 - wanted).abs() <= 2.0, "{rate}");
            assert!((got[got.len() - 1] - 0.5).abs() < 0.01);
        }
    }

    #[test]
    fn the_volume_changes_the_sound_and_the_level() {
        let controls = Controls::new(100);
        let mut got = Vec::new();
        let mut mixer = Mixer::new(1, 16_000, controls.clone(), |s: &[f32]| {
            got.extend_from_slice(s);
        });
        let mut level = |volume, sample: f32| {
            controls.volume.store(volume, Ordering::Relaxed);
            mixer.push(&[sample; 16]);
            f32::from_bits(controls.level.load(Ordering::Relaxed))
        };
        assert_eq!(level(100, 0.1), 0.1);
        assert_eq!(level(MAX_VOLUME, -0.1), 0.4);
        assert_eq!(level(MAX_VOLUME, 0.5), 1.0, "cut off, not wrapped");
        assert_eq!(level(0, 0.5), 0.0);
        assert_eq!((got[15], got[31], got[47], got[63]), (0.1, -0.4, 1.0, 0.0));
        assert_eq!(
            Controls::new(9999).volume.load(Ordering::Relaxed),
            MAX_VOLUME
        );
    }

    #[test]
    fn a_slow_start_is_not_a_stall() {
        let ms = |d: Duration| d.as_millis() as u64;
        assert!(!stalled(ms(STALL) * 2, 0), "first audio may take a while");
        assert!(stalled(ms(STARTUP) + 1, 0), "but not forever");
        assert!(!stalled(10_000, 9_000), "audio a second ago");
        assert!(stalled(10_000 + ms(STALL) + 1, 10_001));
    }
}
