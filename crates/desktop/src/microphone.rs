//! The default microphone, on systems where it does not come with the screen.

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use lookhere::video::AUDIO_RATE;

use crate::recorder::Recorder;

/// It listens for as long as the result is kept.
pub fn listen(recorder: Recorder) -> Result<Stream> {
    let microphone =
        cpal::default_host().default_input_device().context("There is no microphone.")?;
    let config = microphone.default_input_config()?;
    let format = config.sample_format();
    let config = config.into();
    let stream = match format {
        SampleFormat::F32 => open::<f32>(&microphone, config, recorder)?,
        SampleFormat::I16 => open::<i16>(&microphone, config, recorder)?,
        SampleFormat::I32 => open::<i32>(&microphone, config, recorder)?,
        other => bail!("The microphone sends {other}, which Lookhere cannot read."),
    };
    stream.play()?;
    Ok(stream)
}

fn open<T: SizedSample>(
    microphone: &cpal::Device,
    config: StreamConfig,
    recorder: Recorder,
) -> Result<Stream>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let mut converter = Converter::new(config.sample_rate as usize);
    Ok(microphone.build_input_stream(
        config,
        move |sound: &[T], _| {
            let mono = sound.chunks_exact(channels).map(|moment| {
                moment.iter().map(|sample| f32::from_sample(*sample)).sum::<f32>() / channels as f32
            });
            recorder.hear(converter.convert(mono).into_iter());
        },
        |error| eprintln!("Microphone: {error}"),
        None,
    )?)
}

/// Turns any rate into `AUDIO_RATE`, averaging the samples that fall within each new one.
struct Converter {
    from: usize,
    /// How much of the next sample is done, in parts of `from`.
    done: usize,
    sum: f32,
}

impl Converter {
    fn new(from: usize) -> Self {
        Self { from, done: 0, sum: 0.0 }
    }

    fn convert(&mut self, sound: impl Iterator<Item = f32>) -> Vec<f32> {
        let mut converted = Vec::new();
        for sample in sound {
            let mut left = AUDIO_RATE;
            while self.done + left >= self.from {
                let part = self.from - self.done;
                converted.push((self.sum + sample * part as f32) / self.from as f32);
                left -= part;
                (self.done, self.sum) = (0, 0.0);
            }
            self.done += left;
            self.sum += sample * left as f32;
        }
        converted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_rate_keeps_its_length_and_pitch() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let tone = (0..rate).map(|at| (at as f32 / rate as f32 * 440.0 * 6.283_185_5).sin());
            let tone: Vec<f32> = tone.collect();
            let mut converter = Converter::new(rate);
            // Microphones send a little at a time.
            let sound: Vec<f32> = tone
                .chunks(441)
                .flat_map(|chunk| converter.convert(chunk.iter().copied()))
                .collect();
            assert!(sound.len().abs_diff(AUDIO_RATE) <= 1, "{rate}: {}", sound.len());
            let rises = sound.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
            assert!((438..=441).contains(&rises), "{rate}: {rises} waves");
            let loudest = sound.iter().copied().fold(0.0, f32::max);
            assert!((0.95..=1.0).contains(&loudest), "{rate}: {loudest}");
        }
    }
}
