//! Playing voice messages and music, recording voice messages, and the ringing of calls.

use anyhow::{Context as _, Result, anyhow};
use ogg::{PacketReader, PacketWriteEndInfo, PacketWriter};
use opusic_c::{Application, Bitrate, Channels, Decoder, Encoder, SampleRate};
use rodio::source::SeekError;
use rodio::{MixerDeviceSink, Source};
use std::fs::File;
use std::io::BufReader;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use telelink_core::Outgoing;

const RATE: usize = 48_000;
/// 20 milliseconds, what every Opus player expects.
const FRAME: usize = RATE / 50;
/// Samples an Opus decoder throws away at the start.
const SKIP: u16 = 312;

/// A voice message. Unpacked while it plays, so an hour long one needs no memory.
struct Voice {
    packets: Arc<Vec<Vec<u8>>>,
    next: usize,
    /// Samples in one packet.
    step: usize,
    buffer: Vec<f32>,
    at: usize,
    decoder: Decoder,
    long: Duration,
}

impl Voice {
    fn open(path: &Path) -> Result<Self> {
        let mut from = PacketReader::new(BufReader::new(File::open(path)?));
        let head = from.read_packet()?.context("empty")?;
        if !head.data.starts_with(b"OpusHead") {
            return Err(anyhow!("not a voice message"));
        }
        from.read_packet()?;
        let (mut packets, mut end) = (Vec::new(), 0);
        while let Ok(Some(p)) = from.read_packet() {
            end = end.max(p.absgp_page());
            packets.push(p.data);
        }
        let mut v = Self {
            packets: Arc::new(packets),
            next: 0,
            step: FRAME,
            buffer: Vec::new(),
            at: 0,
            // Stereo is mixed down by the decoder.
            decoder: Decoder::new(Channels::Mono, SampleRate::Hz48000).map_err(|e| anyhow!("{e:?}"))?,
            long: Duration::ZERO,
        };
        v.fill();
        v.step = v.buffer.len().max(1);
        let all = if end > 0 { end as usize } else { v.packets.len() * v.step };
        v.long = Duration::from_secs_f64(all as f64 / RATE as f64);
        Ok(v)
    }

    fn fill(&mut self) -> bool {
        self.at = 0;
        while let Some(p) = self.packets.get(self.next) {
            self.next += 1;
            // A packet never holds more than 120 milliseconds.
            self.buffer.resize(RATE * 12 / 100, 0.);
            if let Ok(n) = self.decoder.decode_float_to_slice(p, &mut self.buffer, false)
                && n > 0
            {
                self.buffer.truncate(n);
                return true;
            }
        }
        self.buffer.clear();
        false
    }
}

impl Iterator for Voice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at >= self.buffer.len() && !self.fill() {
            return None;
        }
        self.at += 1;
        Some(self.buffer[self.at - 1])
    }
}

impl Source for Voice {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(1).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(RATE as u32).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(self.long)
    }
    fn try_seek(&mut self, to: Duration) -> Result<(), SeekError> {
        self.next = ((to.as_secs_f64() * RATE as f64) as usize / self.step).min(self.packets.len());
        self.fill();
        Ok(())
    }
}

fn open(path: &Path) -> Result<Box<dyn Source + Send>> {
    if let Ok(v) = Voice::open(path) {
        return Ok(Box::new(v));
    }
    Ok(Box::new(rodio::Decoder::try_from(File::open(path)?)?))
}

pub fn length(path: &Path) -> Option<u32> {
    open(path).ok()?.total_duration().map(|d| d.as_secs() as u32)
}

/// One thing plays at a time, across all chats.
#[derive(Default)]
pub struct Player {
    out: Option<MixerDeviceSink>,
    now: Option<rodio::Player>,
    pub path: Option<String>,
    long: f32,
    pub speed: f32,
}

impl Player {
    pub fn toggle(&mut self, path: &str, speed: f32) -> Result<()> {
        if self.path.as_deref() == Some(path)
            && let Some(p) = &self.now
            && !p.empty()
        {
            if p.is_paused() { p.play() } else { p.pause() }
            return Ok(());
        }
        let what = open(Path::new(path))?;
        self.long = what.total_duration().map_or(0., |d| d.as_secs_f32());
        // Opened every time, so it follows the loudspeaker chosen in the system.
        let mut out = rodio::DeviceSinkBuilder::open_default_sink()?;
        out.log_on_drop(false);
        let p = rodio::Player::connect_new(out.mixer());
        self.speed = speed;
        p.set_speed(speed);
        p.append(what);
        self.now = Some(p);
        self.out = Some(out);
        self.path = Some(path.into());
        Ok(())
    }

    pub fn stop(&mut self) {
        (self.now, self.out, self.path) = (None, None, None);
    }

    pub fn playing(&self) -> bool {
        self.now.as_ref().is_some_and(|p| !p.is_paused() && !p.empty())
    }

    pub fn ended(&self) -> bool {
        self.now.as_ref().is_some_and(|p| p.empty())
    }

    /// From 0 to 1.
    pub fn place(&self) -> f32 {
        let at = self.now.as_ref().map_or(0., |p| p.get_pos().as_secs_f32());
        if self.long > 0. { (at / self.long).clamp(0., 1.) } else { 0. }
    }

    pub fn seek(&self, part: f32) {
        if let Some(p) = &self.now {
            let _ = p.try_seek(Duration::from_secs_f32(part.clamp(0., 1.) * self.long));
        }
    }

    pub fn faster(&mut self) {
        self.speed = if self.speed < 1.25 { 1.5 } else if self.speed < 1.75 { 2. } else { 1. };
        if let Some(p) = &self.now {
            p.set_speed(self.speed);
        }
    }
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    keep: Arc<AtomicBool>,
    /// How loud it was, 0 to 31, ten times a second.
    pub bars: Arc<Mutex<Vec<u8>>>,
    work: Option<std::thread::JoinHandle<Result<u32>>>,
    path: PathBuf,
    pub since: Instant,
}

impl Recorder {
    pub fn start() -> Result<Self> {
        let path = crate::store::outbox().join(format!("voice-{}.ogg", chrono::Local::now().timestamp_millis()));
        let (stop, keep, bars) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::new())));
        let (tell, told) = std::sync::mpsc::channel();
        let work = std::thread::spawn({
            let (stop, bars, path) = (stop.clone(), bars.clone(), path.clone());
            move || {
                let open = || Ok::<_, anyhow::Error>(rodio::microphone::MicrophoneBuilder::new().default_device()?.default_config()?.open_stream()?);
                let mic = match open() {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = tell.send(Err(e));
                        return Ok(0);
                    }
                };
                let _ = tell.send(Ok(()));
                let (channels, rate) = (mic.channels().get() as usize, mic.sample_rate().get());
                write(&path, mic.take_while(move |_| !stop.load(Ordering::Relaxed)), channels, rate, &bars)
            }
        });
        told.recv().map_err(|_| anyhow!("the microphone did not start"))??;
        Ok(Self { stop, keep, bars, work: Some(work), path, since: Instant::now() })
    }

    /// The finished message, or nothing when it was shorter than half a second.
    pub fn finish(mut self) -> Option<Outgoing> {
        self.stop.store(true, Ordering::Relaxed);
        let samples = self.work.take()?.join().ok()?.ok()? as usize;
        if samples < RATE / 2 {
            return None;
        }
        self.keep.store(true, Ordering::Relaxed);
        let bars = self.bars.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Some(Outgoing::Voice { path: self.path.to_string_lossy().into(), seconds: (samples / RATE).max(1) as u32, waveform: squeeze(&bars, 100) })
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if !self.keep.load(Ordering::Relaxed) {
            if let Some(w) = self.work.take() {
                let _ = w.join();
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn squeeze(all: &[u8], to: usize) -> Vec<u8> {
    if all.len() <= to {
        return all.to_vec();
    }
    (0..to).map(|i| all[i * all.len() / to..((i + 1) * all.len() / to).max(i * all.len() / to + 1)].iter().copied().max().unwrap_or(0)).collect()
}

/// Packs sound the way Telegram's voice messages are: Opus in Ogg, one channel. Returns the number of samples.
fn write(path: &Path, sound: impl Iterator<Item = f32>, channels: usize, rate: u32, bars: &Mutex<Vec<u8>>) -> Result<u32> {
    let bad = |e| anyhow!("{e:?}");
    let mut to = PacketWriter::new(std::io::BufWriter::new(File::create(path)?));
    let serial = 7;
    let mut head = b"OpusHead\x01\x01".to_vec();
    head.extend(SKIP.to_le_bytes());
    head.extend((RATE as u32).to_le_bytes());
    head.extend([0, 0, 0]);
    to.write_packet(head, serial, PacketWriteEndInfo::EndPage, 0)?;
    let mut tags = b"OpusTags".to_vec();
    tags.extend(8u32.to_le_bytes());
    tags.extend(b"TeleLink");
    tags.extend(0u32.to_le_bytes());
    to.write_packet(tags, serial, PacketWriteEndInfo::EndPage, 0)?;
    let mut encoder = Encoder::new(Channels::Mono, SampleRate::Hz48000, Application::Voip).map_err(bad)?;
    encoder.set_bitrate(Bitrate::Value(32_000)).map_err(bad)?;

    let (mut frame, mut packed) = (Vec::with_capacity(FRAME), vec![0; 4000]);
    let (mut total, mut loud, mut heard) = (0u32, 0f32, 0);
    let mut waiting: Option<Vec<u8>> = None;
    let mut mixed = Vec::with_capacity(channels);
    // Straight lines between samples are good enough for speech.
    let step = rate as f64 / RATE as f64;
    let (mut before, mut place) = (0f32, 0f64);
    for s in sound {
        mixed.push(s);
        if mixed.len() < channels {
            continue;
        }
        let now = mixed.iter().sum::<f32>() / channels as f32;
        mixed.clear();
        while place < 1. {
            frame.push(before + (now - before) * place as f32);
            place += step;
            if frame.len() == FRAME {
                loud = frame.iter().fold(loud, |a, v| a.max(v.abs()));
                heard += 1;
                if heard == 5 {
                    bars.lock().unwrap_or_else(|e| e.into_inner()).push((loud.sqrt() * 31.).min(31.) as u8);
                    (loud, heard) = (0., 0);
                }
                let n = encoder.encode_float_to_slice(&frame, &mut packed).map_err(bad)?;
                // The last packet carries the mark for the end, so one is always held back.
                if let Some(p) = waiting.replace(packed[..n].to_vec()) {
                    to.write_packet(p, serial, if (total as usize).is_multiple_of(RATE) { PacketWriteEndInfo::EndPage } else { PacketWriteEndInfo::NormalPacket }, total as u64 + SKIP as u64)?;
                }
                total += FRAME as u32;
                frame.clear();
            }
        }
        place -= 1.;
        before = now;
    }
    if let Some(p) = waiting {
        to.write_packet(p, serial, PacketWriteEndInfo::EndStream, total as u64 + SKIP as u64)?;
    }
    use std::io::Write;
    to.inner_mut().flush()?;
    Ok(total)
}

/// Rings until it is dropped. `mine` is the quiet tone the caller hears.
pub struct Ring {
    _out: MixerDeviceSink,
}

impl Ring {
    pub fn start(mine: bool) -> Option<Self> {
        let mut out = rodio::DeviceSinkBuilder::open_default_sink().ok()?;
        out.log_on_drop(false);
        out.mixer().add(Tone { mine, at: 0 });
        Some(Self { _out: out })
    }
}

struct Tone {
    mine: bool,
    at: usize,
}

impl Iterator for Tone {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let t = self.at as f32 / RATE as f32;
        self.at += 1;
        let note = |hz: f32, t: f32| (t * hz * std::f32::consts::TAU).sin();
        Some(if self.mine {
            // One second of tone, three of silence.
            let t = t % 4.;
            if t < 1. { note(425., t) * 0.06 * (t * 40.).min(1.).min((1. - t) * 40.) } else { 0. }
        } else {
            // Four soft bells, then a rest.
            let t = t % 2.6;
            let n = (t / 0.22) as usize;
            match [523.3, 659.3, 784., 1046.5].get(n) {
                Some(hz) => note(*hz, t) * 0.16 * (1. - (t - n as f32 * 0.22) / 0.22),
                None => 0.,
            }
        })
    }
}

impl Source for Tone {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(1).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(RATE as u32).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_plays_back() {
        let f = std::env::temp_dir().join(format!("telelink-voice-{}.ogg", std::process::id()));
        // Two seconds in stereo at another rate: loud first, then silence.
        let sound = (0..44_100 * 2 * 2).map(|i| if i < 44_100 * 2 { ((i / 2) as f32 * 440. * std::f32::consts::TAU / 44_100.).sin() * 0.5 } else { 0. });
        let bars = Mutex::new(Vec::new());
        let n = write(&f, sound, 2, 44_100, &bars).unwrap();
        assert!((n as i32 - 96_000).abs() <= FRAME as i32, "{n}");
        assert!(bars.lock().unwrap()[4] > 15 && bars.lock().unwrap()[15] < 3);
        assert_eq!(length(&f), Some(2));
        let all: Vec<f32> = Voice::open(&f).unwrap().collect();
        let power = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        assert!((power(&all[10_000..40_000]) - 0.354).abs() < 0.05, "{}", power(&all[10_000..40_000]));
        assert!(power(&all[60_000..90_000]) < 0.01);
        let mut v = Voice::open(&f).unwrap();
        v.try_seek(Duration::from_millis(1500)).unwrap();
        assert!((v.count() as i32 - 24_000).abs() <= 2 * FRAME as i32);
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn waveform_is_short() {
        assert_eq!(squeeze(&[1, 9, 2, 3], 2), [9, 3]);
        assert_eq!(squeeze(&[4, 5], 100), [4, 5]);
    }
}
