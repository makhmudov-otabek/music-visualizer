//! Finds an audio output and listens to what it plays.

use std::sync::mpsc::Sender;

use cpal::{
    Device, Error, ErrorKind, FromSample, Host, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

/// Receives sound on the audio thread.
type OnSound = Box<dyn FnMut(&[f32]) + Send>;

/// An audio output, together with the device that hears what it plays.
pub struct Output {
    pub name: String,
    pub is_default: bool,
    loopback: Device,
    config: cpal::SupportedStreamConfig,
}

/// The audio outputs of this computer.
pub fn outputs() -> Result<Vec<Output>, String> {
    let host = host()?;
    let default = host.default_output_device().and_then(|d| d.id().ok());
    let devices = host
        .output_devices()
        .map_err(|error| format!("Can't list the audio outputs: {error}"))?;

    let mut outputs = Vec::new();
    for device in devices {
        let (Ok(id), Ok(description)) = (device.id(), device.description()) else {
            continue;
        };
        // An output that can't be listened to is no use here.
        let Some((loopback, config)) = loopback_of(&host, device) else {
            continue;
        };
        outputs.push(Output {
            name: description.name().to_string(),
            is_default: Some(&id) == default.as_ref(),
            loopback,
            config,
        });
    }
    Ok(outputs)
}

/// PipeWire and PulseAudio give every output a "monitor" to listen to. Plain ALSA
/// has nothing like it.
#[cfg(target_os = "linux")]
fn host() -> Result<Host, String> {
    cpal::host_from_id(cpal::HostId::PulseAudio)
        .map_err(|_| "No sound server found. PipeWire or PulseAudio must be running.".to_string())
}

#[cfg(not(target_os = "linux"))]
fn host() -> Result<Host, String> {
    Ok(cpal::default_host())
}

#[cfg(target_os = "linux")]
fn loopback_of(host: &Host, output: Device) -> Option<(Device, cpal::SupportedStreamConfig)> {
    let id = output.id().ok()?;
    let monitor = format!("{}.monitor", id.id());
    let device = host
        .input_devices()
        .ok()?
        .find(|device| device.id().is_ok_and(|id| id.id() == monitor))?;
    let config = device.default_input_config().ok()?;
    Some((device, config))
}

/// Windows and macOS listen to an output when it is opened for input.
#[cfg(not(target_os = "linux"))]
fn loopback_of(_: &Host, output: Device) -> Option<(Device, cpal::SupportedStreamConfig)> {
    let config = output.default_output_config().ok()?;
    Some((output, config))
}

impl Output {
    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate()
    }

    /// Starts listening. `on_sound` gets samples from -1 to 1, with all channels
    /// mixed into one. It runs on the audio thread, so it must never wait for
    /// anything. Listening stops when the returned stream is dropped.
    pub fn listen(
        &self,
        on_sound: impl FnMut(&[f32]) + Send + 'static,
        problems: Sender<String>,
    ) -> Result<Stream, String> {
        let format = self.config.sample_format();
        let build = match format {
            SampleFormat::F32 => Self::build::<f32>,
            SampleFormat::I16 => Self::build::<i16>,
            SampleFormat::I24 => Self::build::<cpal::I24>,
            SampleFormat::I32 => Self::build::<i32>,
            SampleFormat::U8 => Self::build::<u8>,
            _ => return Err(format!("{} uses an unknown format: {format}", self.name)),
        };
        build(self, Box::new(on_sound), problems)
            .and_then(|stream| stream.play().map(|()| stream))
            .map_err(|error| format!("Can't listen to {}: {error}", self.name))
    }

    fn build<T>(&self, mut on_sound: OnSound, problems: Sender<String>) -> Result<Stream, Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let mut config: StreamConfig = self.config.into();
        if cfg!(target_os = "linux") {
            // Sound servers may otherwise collect seconds of sound before passing it
            // on. This is about 20 milliseconds.
            config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate / 50);
        }
        // Converted in pieces on the stack: the audio thread shouldn't allocate.
        let mut piece = [0.0; 512];
        let channels = usize::from(config.channels).max(1);
        self.loopback.build_input_stream(
            config,
            move |samples: &[T], _| {
                for part in samples.chunks(piece.len() * channels) {
                    let frames = part.chunks_exact(channels);
                    let count = frames.len();
                    for (mixed, frame) in piece.iter_mut().zip(frames) {
                        let sum: f32 = frame.iter().map(|s| f32::from_sample_(*s)).sum();
                        *mixed = sum / channels as f32;
                    }
                    on_sound(&piece[..count]);
                }
            },
            move |error| {
                if ends_listening(error.kind()) {
                    let _ = problems.send(error.to_string());
                }
            },
            None,
        )
    }
}

/// Some errors only mean a short glitch, and listening goes on.
fn ends_listening(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
    )
}

/// Finds an output by its number in the list, starting at 1, or by a part of its name.
pub fn choose<'a>(outputs: &'a [Output], wanted: Option<&str>) -> Result<&'a Output, String> {
    let names: Vec<_> = outputs.iter().map(|o| o.name.as_str()).collect();
    let index = match wanted {
        Some(wanted) => find_name(&names, wanted)
            .ok_or_else(|| format!("No audio output matches \"{wanted}\". Try --list."))?,
        None => outputs
            .iter()
            .position(|output| output.is_default)
            .or((!outputs.is_empty()).then_some(0))
            .ok_or("No audio output found. Try --test-tone to run without one.")?,
    };
    Ok(&outputs[index])
}

fn find_name(names: &[&str], wanted: &str) -> Option<usize> {
    if let Ok(number) = wanted.parse::<usize>() {
        return number.checked_sub(1).filter(|index| *index < names.len());
    }
    let wanted = wanted.to_lowercase();
    names
        .iter()
        .position(|name| name.to_lowercase().contains(&wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_are_found_by_number_or_part_of_the_name() {
        let names = ["USB Headset", "HDMI Monitor"];
        assert_eq!(find_name(&names, "2"), Some(1));
        assert_eq!(find_name(&names, "headset"), Some(0));
        for wrong in ["0", "3", "speaker"] {
            assert_eq!(find_name(&names, wrong), None);
        }
    }

    #[test]
    fn no_outputs_gives_a_helpful_message() {
        let error = choose(&[], None).err().unwrap();
        assert!(error.contains("--test-tone"));
    }

    #[test]
    fn glitches_do_not_end_listening() {
        assert!(!ends_listening(ErrorKind::Xrun));
        assert!(ends_listening(ErrorKind::DeviceNotAvailable));
    }
}
