use std::rc::Rc;

use super::args::{flag, handle, int, num, size, text};
use super::raw::Raw;
use super::state::Slab;
use crate::types::HKind;
use crate::value::Value;

type R = Result<Value, String>;

pub struct Sound {
    channels: usize,
    rate: u32,
    data: Vec<f32>,
}

impl Sound {
    fn frames(&self) -> usize {
        self.data.len() / self.channels
    }
}

struct Voice {
    id: u64,
    sound: Rc<Sound>,
    position: f64,
    volume: f32,
    pan: f32,
    pitch: f64,
    looping: bool,
    paused: bool,
    spatial: Option<Spatial>,
}

#[derive(Clone, Copy)]
struct Spatial {
    at: [f64; 3],
    reference: f64,
    rolloff: f64,
}

pub struct Mixer {
    rate: u32,
    voices: Vec<Voice>,
    next: u64,
    master: f32,
    listener: [f64; 3],
}

pub enum Output {
    Null { frames: u64 },
    #[cfg(all(feature = "ffi", target_os = "linux"))]
    Alsa(alsa::Pcm),
}

#[cfg(all(feature = "ffi", target_os = "linux"))]
mod alsa {
    use std::ffi::{c_char, c_int, c_long, c_uint, c_void, CString};

    use libloading::Library;

    type Open = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
    type Params = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
    type Write = unsafe extern "C" fn(*mut c_void, *const c_void, std::ffi::c_ulong) -> c_long;
    type Recover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
    type Close = unsafe extern "C" fn(*mut c_void) -> c_int;

    pub struct Pcm {
        _library: Library,
        pcm: *mut c_void,
        write: Write,
        recover: Recover,
        close: Close,
        channels: usize,
    }

    impl Pcm {
        pub fn open(device: &str, rate: u32, channels: u32, latency_us: u32) -> Result<Pcm, String> {
            unsafe {
                let library = ["libasound.so.2", "libasound.so"]
                    .iter()
                    .find_map(|name| Library::new(name).ok())
                    .ok_or("track::output: libasound (ALSA) is not installed")?;
                let open: Open = *library.get::<Open>(b"snd_pcm_open\0").map_err(|e| e.to_string())?;
                let params: Params = *library.get::<Params>(b"snd_pcm_set_params\0").map_err(|e| e.to_string())?;
                let write: Write = *library.get::<Write>(b"snd_pcm_writei\0").map_err(|e| e.to_string())?;
                let recover: Recover = *library.get::<Recover>(b"snd_pcm_recover\0").map_err(|e| e.to_string())?;
                let close: Close = *library.get::<Close>(b"snd_pcm_close\0").map_err(|e| e.to_string())?;
                let name = CString::new(device).map_err(|_| "track::output: the device name contains a NUL byte".to_string())?;
                let mut pcm: *mut c_void = std::ptr::null_mut();
                let status = open(&mut pcm, name.as_ptr(), 0, 0);
                if status < 0 {
                    return Err(format!("track::output: ALSA could not open `{device}` (error {status})"));
                }
                let status = params(pcm, 14, 3, channels, rate, 1, latency_us);
                if status < 0 {
                    close(pcm);
                    return Err(format!("track::output: ALSA rejected {rate} Hz x {channels} float output (error {status})"));
                }
                Ok(Pcm { _library: library, pcm, write, recover, close, channels: channels as usize })
            }
        }

        pub fn submit(&mut self, samples: &[f32]) -> Result<(), String> {
            let total = samples.len() / self.channels;
            let mut done = 0usize;
            while done < total {
                let written = unsafe { (self.write)(self.pcm, samples[done * self.channels..].as_ptr() as *const c_void, (total - done) as std::ffi::c_ulong) };
                if written < 0 {
                    let status = unsafe { (self.recover)(self.pcm, written as c_int, 1) };
                    if status < 0 {
                        return Err(format!("track::submit: ALSA failed with error {status}"));
                    }
                } else {
                    done += written as usize;
                }
            }
            Ok(())
        }
    }

    impl Drop for Pcm {
        fn drop(&mut self) {
            unsafe { (self.close)(self.pcm) };
        }
    }
}

fn wav_decode(bytes: &[u8]) -> Result<Sound, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("track::decode_wav: this is not a RIFF/WAVE file".into());
    }
    let (mut format, mut data): (Option<(u16, usize, u32, usize)>, Option<&[u8]>) = (None, None);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let length = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &bytes[at + 8..(at + 8 + length).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            let tag = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]) as usize;
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            let bits = u16::from_le_bytes([body[14], body[15]]) as usize;
            let tag = if tag == 0xFFFE && body.len() >= 26 { u16::from_le_bytes([body[24], body[25]]) } else { tag };
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            data = Some(body);
        }
        at += 8 + length + (length & 1);
    }
    let (tag, channels, rate, bits) = format.ok_or("track::decode_wav: the file has no fmt chunk")?;
    let data = data.ok_or("track::decode_wav: the file has no data chunk")?;
    if channels == 0 || channels > 2 {
        return Err(format!("track::decode_wav: {channels} channels are not supported (use mono or stereo)"));
    }
    let samples: Vec<f32> = match (tag, bits) {
        (1, 8) => data.iter().map(|byte| (f32::from(*byte) - 128.0) / 128.0).collect(),
        (1, 16) => data.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect(),
        (1, 24) => data.chunks_exact(3).map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0).collect(),
        (1, 32) => data.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0).collect(),
        (3, 32) => data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        _ => return Err(format!("track::decode_wav: format {tag} with {bits} bits is not supported")),
    };
    let usable = samples.len() / channels * channels;
    let mut samples = samples;
    samples.truncate(usable);
    Ok(Sound { channels, rate, data: samples })
}

fn wav_encode(samples: &[f32], channels: usize, rate: u32) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&((channels * 2) as u16).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    out
}

fn mix(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; frames * 2];
    let listener = mixer.listener;
    let rate = f64::from(mixer.rate);
    for voice in mixer.voices.iter_mut().filter(|voice| !voice.paused) {
        let sound = voice.sound.clone();
        let total = sound.frames();
        if total == 0 {
            continue;
        }
        let step = voice.pitch * f64::from(sound.rate) / rate;
        let (mut pan, mut gain) = (voice.pan, voice.volume);
        if let Some(spatial) = voice.spatial {
            let delta = [spatial.at[0] - listener[0], spatial.at[1] - listener[1], spatial.at[2] - listener[2]];
            let distance = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
            let clamped = distance.max(spatial.reference);
            gain *= (spatial.reference / (spatial.reference + spatial.rolloff * (clamped - spatial.reference))) as f32;
            pan = if distance > 1e-9 { (delta[0] / distance) as f32 } else { 0.0 };
        }
        let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let (left_gain, right_gain) = (gain * angle.cos(), gain * angle.sin());
        let stereo = sound.channels == 2;
        let mut finished = false;
        for frame in 0..frames {
            let mut index = voice.position.floor() as usize;
            if index >= total {
                if voice.looping {
                    voice.position -= total as f64;
                    index = voice.position.floor() as usize;
                } else {
                    finished = true;
                    break;
                }
            }
            let fraction = (voice.position - index as f64) as f32;
            let mut next = index + 1;
            if next >= total {
                next = if voice.looping { 0 } else { index };
            }
            let (l, r) = if stereo {
                (
                    sound.data[index * 2] + (sound.data[next * 2] - sound.data[index * 2]) * fraction,
                    sound.data[index * 2 + 1] + (sound.data[next * 2 + 1] - sound.data[index * 2 + 1]) * fraction,
                )
            } else {
                let sample = sound.data[index] + (sound.data[next] - sound.data[index]) * fraction;
                (sample, sample)
            };
            out[frame * 2] += l * left_gain;
            out[frame * 2 + 1] += r * right_gain;
            voice.position += step;
        }
        if !finished && !voice.looping && voice.position >= total as f64 {
            finished = true;
        }
        if finished {
            voice.id = u64::MAX;
        }
    }
    mixer.voices.retain(|voice| voice.id != u64::MAX);
    let master = mixer.master;
    out.iter_mut().for_each(|sample| *sample = (*sample * master).clamp(-1.0, 1.0));
    out
}

fn tone(wave: &str, frequency: f64, seconds: f64, rate: u32) -> Result<Sound, String> {
    if frequency <= 0.0 || seconds <= 0.0 || rate < 8000 || seconds * f64::from(rate) > 3.6e7 {
        return Err("track::tone: the frequency and length must be positive and the rate at least 8000".into());
    }
    let frames = (seconds * f64::from(rate)) as usize;
    let mut noise: u64 = 0x2545_F491_4F6C_DD1D;
    let mut data = Vec::with_capacity(frames);
    for frame in 0..frames {
        let phase = (frame as f64 * frequency / f64::from(rate)).fract();
        data.push(match wave {
            "sine" => (phase * std::f64::consts::TAU).sin() as f32,
            "square" => if phase < 0.5 { 1.0 } else { -1.0 },
            "saw" => (phase * 2.0 - 1.0) as f32,
            "triangle" => (1.0 - 4.0 * (phase - 0.5).abs()) as f32,
            "noise" => {
                noise ^= noise << 13;
                noise ^= noise >> 7;
                noise ^= noise << 17;
                ((noise >> 40) as f32 / 8_388_608.0) - 1.0
            }
            other => return Err(format!("track::tone: the wave must be sine, square, saw, triangle or noise, got `{other}`")),
        });
    }
    Ok(Sound { channels: 1, rate, data })
}

fn voice_mut<'a>(mixer: &'a mut Mixer, id: u64) -> Result<&'a mut Voice, String> {
    mixer.voices.iter_mut().find(|voice| voice.id == id).ok_or_else(|| format!("track: voice {id} has finished or never existed"))
}

pub fn call(sounds: &mut Slab<Rc<Sound>>, mixers: &mut Slab<Mixer>, outputs: &mut Slab<Output>, raw: &mut Raw, item: &str, a: &[Value]) -> R {
    match item {
        "decode_wav" => {
            let block = handle(a, 0, HKind::Block)?;
            let sound = wav_decode(raw.region(block)?)?;
            return Ok(sounds.add(HKind::Sound, Rc::new(sound)));
        }
        "sound_from_block" => {
            let (block, channels, rate, format) = (handle(a, 0, HKind::Block)?, size(a, 1)?, int(a, 2)?, text(a, 3)?);
            if !(1..=2).contains(&channels) || !(8000..=384_000).contains(&rate) {
                return Err("track::sound_from_block: use 1 or 2 channels and a rate from 8000 to 384000".into());
            }
            let bytes = raw.region(block)?;
            let data: Vec<f32> = match format {
                "f32" => bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
                "i16" => bytes.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect(),
                "u8" => bytes.iter().map(|b| (f32::from(*b) - 128.0) / 128.0).collect(),
                other => return Err(format!("track::sound_from_block: the format must be f32, i16 or u8, got `{other}`")),
            };
            let usable = data.len() / channels * channels;
            let mut data = data;
            data.truncate(usable);
            return Ok(sounds.add(HKind::Sound, Rc::new(Sound { channels, rate: rate as u32, data })));
        }
        "tone" => return Ok(sounds.add(HKind::Sound, Rc::new(tone(text(a, 0)?, num(a, 1)?, num(a, 2)?, int(a, 3)? as u32)?))),
        "mixer" => {
            let rate = int(a, 0)?;
            if !(8000..=384_000).contains(&rate) {
                return Err("track::mixer: the rate must be between 8000 and 384000".into());
            }
            return Ok(mixers.add(HKind::Mixer, Mixer { rate: rate as u32, voices: Vec::new(), next: 1, master: 1.0, listener: [0.0; 3] }));
        }
        "output" => {
            let (backend, rate, latency) = (text(a, 0)?, int(a, 1)? as u32, int(a, 2)? as u32);
            let output = match backend {
                "null" => Output::Null { frames: 0 },
                #[cfg(all(feature = "ffi", target_os = "linux"))]
                "auto" | "alsa" => Output::Alsa(alsa::Pcm::open(text(a, 3)?, rate, 2, latency * 1000)?),
                #[cfg(not(all(feature = "ffi", target_os = "linux")))]
                "auto" | "alsa" => {
                    let _ = (rate, latency);
                    return Err("track::output: this build has no audio device backend; use `null` or render to a WAV file".into());
                }
                other => return Err(format!("track::output: the backend must be auto, alsa or null, got `{other}`")),
            };
            return Ok(outputs.add(HKind::Output, output));
        }
        _ => {}
    }
    if let Some(kind) = match item {
        "sound_free" | "sound_frames" | "sound_rate" | "sound_channels" => Some(HKind::Sound),
        _ => None,
    } {
        let id = handle(a, 0, kind)?;
        if item == "sound_free" {
            sounds.take(id, kind)?;
            return Ok(Value::Nil);
        }
        let sound = sounds.get(id, kind)?;
        return Ok(Value::Num(match item {
            "sound_frames" => sound.frames() as f64,
            "sound_rate" => f64::from(sound.rate),
            _ => sound.channels as f64,
        }));
    }
    if matches!(item, "output_free" | "submit" | "output_frames") {
        let id = handle(a, 0, HKind::Output)?;
        if item == "output_free" {
            outputs.take(id, HKind::Output)?;
            return Ok(Value::Nil);
        }
        let output = outputs.get(id, HKind::Output)?;
        return match item {
            "output_frames" => Ok(Value::Num(match output {
                Output::Null { frames } => *frames as f64,
                #[cfg(all(feature = "ffi", target_os = "linux"))]
                Output::Alsa(_) => f64::NAN,
            })),
            _ => {
                let (block, offset, frames) = (handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?);
                let bytes = raw.range(block, offset, frames * 8)?;
                let samples: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                match output {
                    Output::Null { frames: seen } => *seen += frames as u64,
                    #[cfg(all(feature = "ffi", target_os = "linux"))]
                    Output::Alsa(pcm) => pcm.submit(&samples)?,
                }
                let _ = samples;
                Ok(Value::Nil)
            }
        };
    }
    if item == "wav" {
        let (block, offset, frames, rate, channels) = (handle(a, 0, HKind::Block)?, size(a, 1)?, size(a, 2)?, int(a, 3)? as u32, size(a, 4)?);
        if !(1..=2).contains(&channels) {
            return Err("track::wav: use 1 or 2 channels".into());
        }
        let bytes = raw.range(block, offset, frames * channels * 4)?;
        let samples: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let file = wav_encode(&samples, channels, rate);
        let id = raw.create(file.len(), 16)?;
        raw.region(id)?.copy_from_slice(&file);
        return Ok(Value::Handle(HKind::Block, id));
    }
    let id = handle(a, 0, HKind::Mixer)?;
    if item == "mixer_free" {
        mixers.take(id, HKind::Mixer)?;
        return Ok(Value::Nil);
    }
    let mixer = mixers.get(id, HKind::Mixer)?;
    Ok(match item {
        "play" => {
            let sound_id = handle(a, 1, HKind::Sound)?;
            let sound = sounds.get(sound_id, HKind::Sound)?.clone();
            let voice = mixer.next;
            mixer.next += 1;
            if mixer.voices.len() >= 256 {
                return Err("track::play: a mixer plays at most 256 voices at once".into());
            }
            mixer.voices.push(Voice {
                id: voice,
                sound,
                position: 0.0,
                volume: num(a, 2)? as f32,
                pan: num(a, 3)? as f32,
                pitch: num(a, 4)?.max(0.01),
                looping: flag(a, 5)?,
                paused: false,
                spatial: None,
            });
            Value::Num(voice as f64)
        }
        "stop" => {
            let voice = size(a, 1)? as u64;
            mixer.voices.retain(|existing| existing.id != voice);
            Value::Nil
        }
        "stop_all" => {
            mixer.voices.clear();
            Value::Nil
        }
        "pause" | "resume" => {
            voice_mut(mixer, size(a, 1)? as u64)?.paused = item == "pause";
            Value::Nil
        }
        "playing" => Value::Bool(mixer.voices.iter().any(|voice| voice.id == size(a, 1).unwrap_or(0) as u64)),
        "voices" => Value::Num(mixer.voices.len() as f64),
        "set_volume" => {
            voice_mut(mixer, size(a, 1)? as u64)?.volume = num(a, 2)? as f32;
            Value::Nil
        }
        "set_pan" => {
            voice_mut(mixer, size(a, 1)? as u64)?.pan = num(a, 2)? as f32;
            Value::Nil
        }
        "set_pitch" => {
            voice_mut(mixer, size(a, 1)? as u64)?.pitch = num(a, 2)?.max(0.01);
            Value::Nil
        }
        "master" => {
            mixer.master = num(a, 1)? as f32;
            Value::Nil
        }
        "listener" => {
            mixer.listener = [num(a, 1)?, num(a, 2)?, num(a, 3)?];
            Value::Nil
        }
        "spatial" => {
            let (x, y, z, reference, rolloff) = (num(a, 2)?, num(a, 3)?, num(a, 4)?, num(a, 5)?, num(a, 6)?);
            if reference <= 0.0 || rolloff < 0.0 {
                return Err("track::spatial: the reference distance must be positive and the rolloff non-negative".into());
            }
            voice_mut(mixer, size(a, 1)? as u64)?.spatial = Some(Spatial { at: [x, y, z], reference, rolloff });
            Value::Nil
        }
        "mix" => {
            let (block, offset, frames) = (handle(a, 1, HKind::Block)?, size(a, 2)?, size(a, 3)?);
            let out = mix(mixer, frames);
            let region = raw.range(block, offset, frames * 8)?;
            for (cell, sample) in region.chunks_exact_mut(4).zip(&out) {
                cell.copy_from_slice(&sample.to_le_bytes());
            }
            Value::Num(frames as f64)
        }
        "rate" => Value::Num(f64::from(mixer.rate)),
        other => return Err(format!("unknown native function 'track::{other}'")),
    })
}
