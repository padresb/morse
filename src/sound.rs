//! Fixed-frequency Morse sidetone. Violet's default audio format is stereo
//! signed little-endian 16-bit PCM at 48 kHz.
use crate::morse::{self, Pulse};
use std::{fs::OpenOptions, io::Write, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc},
          time::{Duration, Instant}};

const RATE: usize = 48_000;
const RAMP: usize = RATE / 200; // 5 ms
const PERIOD: usize = RATE / 600;
const PEAK: f32 = 6500.0;

fn gain(i: usize) -> f32 {
    if i >= RAMP { return 1.0; }
    0.5 - 0.5 * (std::f32::consts::PI * i as f32 / RAMP as f32).cos()
}

fn sample(i: usize, amplitude: f32) -> i16 {
    let phase = (i % PERIOD) as f32 * std::f32::consts::TAU / PERIOD as f32;
    (PEAK * phase.sin() * amplitude).round() as i16
}

fn at(unit: u32, wpm: u8) -> usize {
    // Round absolute boundaries. A message stays in time for fractional dit lengths.
    (unit as u64 * 57_600 / u64::from(wpm)) as usize
}

enum Command {
    Hold,
    Play(Vec<Pulse>, u8),
    Release,
}

#[derive(Default)]
struct Voice {
    plan: Vec<Pulse>,
    speed: u8,
    cursor: usize,
    frame: usize,
    release: Option<usize>,
}

impl Voice {
    fn new(command: Command) -> Option<Self> {
        match command {
            Command::Play(plan, speed) if !plan.is_empty() =>
                Some(Self { plan, speed, ..Self::default() }),
            Command::Hold => Some(Self::default()),
            _ => None,
        }
    }

    fn release(&mut self) { self.release.get_or_insert(self.frame); }

    fn next(&mut self) -> Option<i16> {
        let i = self.frame;
        let out = match self.release {
            Some(start) if i > start + RAMP => return None,
            Some(start) => gain(RAMP - (i-start)),
            None => 1.0,
        };
        self.frame += 1;
        if self.plan.is_empty() { return Some(sample(i, gain(i)*out)); }
        while self.cursor < self.plan.len() && i >= at(self.plan[self.cursor].end, self.speed) {
            self.cursor += 1;
        }
        let p = self.plan.get(self.cursor)?;
        let start = at(p.start, self.speed);
        if i < start { return Some(0); }
        let end = at(p.end, self.speed);
        Some(sample(i-start, gain((i-start).min(end-1-i))*out))
    }

    fn chunk(&mut self, bytes: &mut [u8]) -> usize {
        let mut size = 0;
        for frame in bytes.chunks_exact_mut(4) {
            let Some(s) = self.next() else { break };
            let pair = s.to_le_bytes();
            frame[..2].copy_from_slice(&pair);
            frame[2..].copy_from_slice(&pair);
            size += 4;
        }
        size
    }
}

pub struct Audio {
    tx: mpsc::Sender<Command>,
    error: Arc<AtomicBool>,
}

impl Audio {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let error = Arc::new(AtomicBool::new(false));
        // Tests exercise the actual PCM generator without opening any device.
        #[cfg(not(test))]
        {
            let failed = error.clone();
            std::thread::spawn(move || worker(rx, failed));
        }
        #[cfg(test)]
        drop(rx);
        Self { tx, error }
    }

    pub fn failed(&self) -> bool { self.error.load(Ordering::Relaxed) }
    fn request(&self, command: Command) {
        self.error.store(false, Ordering::Relaxed);
        let _ = self.tx.send(command);
    }
    pub fn hold(&self) { self.request(Command::Hold); }
    pub fn stop(&self) { let _ = self.tx.send(Command::Release); }
    pub fn send(&self, text: &str, wpm: u8) -> Vec<Pulse> {
        let plan = morse::message(text);
        self.request(Command::Play(plan.clone(), wpm));
        plan
    }
    pub fn mark(&self, mark: char, wpm: u8) {
        let p = Pulse { start: 0, end: morse::units(mark), mark, letter: ' ' };
        self.request(Command::Play(vec![p], wpm));
    }
}

/// A stopped or replaced signal fades out at the next five-millisecond block.
/// Nothing is written or kept open between transmissions.
#[cfg_attr(test, allow(dead_code))]
fn worker(rx: mpsc::Receiver<Command>, failed: Arc<AtomicBool>) {
    let mut pending = None;
    while let Some(command) = pending.take().or_else(|| rx.recv().ok()) {
        let Some(mut voice) = Voice::new(command) else { continue };
        let Ok(mut file) = OpenOptions::new().write(true).open("/dev/violet/audio") else {
            failed.store(true, Ordering::Relaxed);
            continue;
        };
        let mut buffer = [0u8; 4*RAMP];
        let mut due = Instant::now();
        loop {
            let len = voice.chunk(&mut buffer);
            if len == 0 { break; }
            if file.write_all(&buffer[..len]).is_err() {
                failed.store(true, Ordering::Relaxed);
                break;
            }
            failed.store(false, Ordering::Relaxed);
            due += Duration::from_secs_f64((len/4) as f64 / RATE as f64);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            while let Ok(next) = rx.try_recv() {
                voice.release();
                pending = Some(next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_has_exact_mark_boundaries_stereo_and_zero_endpoints() {
        for wpm in 5..=30 {
            let plan = morse::message("AE E");
            let mut voice = Voice::new(Command::Play(plan.clone(),wpm)).unwrap();
            let mut bytes = vec![0u8; 4*(at(17,wpm)+1)];
            assert_eq!(voice.chunk(&mut bytes),4*at(17,wpm));
            let samples: Vec<_> = bytes.chunks_exact(4).map(|f| {
                assert_eq!(f[..2],f[2..]);
                i16::from_le_bytes([f[0],f[1]])
            }).collect();
            let mut last = 0;
            for p in plan {
                let (lo,hi) = (at(p.start,wpm), at(p.end,wpm));
                assert!(samples[last..lo].iter().all(|&v| v==0));
                assert_eq!(samples[lo],0);
                assert_eq!(samples[hi-1],0);
                assert_eq!(samples[lo+260],PEAK as i16);
                last=hi;
            }
        }
    }

    #[test]
    fn raised_cosine_and_live_release_are_smooth() {
        assert_eq!(gain(0), 0.0);
        assert!((gain(RAMP/2)-0.5).abs() < 0.0001);
        assert_eq!(gain(RAMP),1.0);
        for held in [25, 260, 4000] {
            let mut v=Voice::new(Command::Hold).unwrap();
            let mut samples: Vec<_> = (0..held).map(|_| v.next().unwrap()).collect();
            v.release();
            while let Some(s)=v.next() { samples.push(s); }
            assert_eq!(samples.len(),held+RAMP+1);
            assert_eq!(samples.last().copied(),Some(0));
            assert!(samples.windows(2).all(|w| (w[1]-w[0]).abs() < 600));
        }
    }
}
