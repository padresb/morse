mod drill;
mod morse;
mod sound;
mod view;
mod help;

pub const SUBTITLE: &str = "Learn, send and decode Morse code";
pub const GUIDE: &[(&str, &str)] = &[
    ("Listen for the rhythm", "Morse code uses short tones called dits and long tones called dahs. A dah lasts three dits. K goes dah dit dah. M goes dah dah."),
    ("Try a challenge", "In Practice, listen to the two sample letters. Tap Start challenge, then pick the character you hear. Hear again replays the signal without affecting your score."),
    ("Build your vocabulary", "Get nine of ten signals right to unlock a new character. My scores lets you review each sound and track your accuracy."),
    ("Send with the key", "In Key, tap for a dit or hold for a dah. Pause to finish each letter. Try a single dit for E."),
    ("Use both paddles", "Iambic paddles repeat the side you hold. Hold Both to alternate short and long tones."),
    ("Hear a message", "Type a word and tap Play message. Adjust words per minute (WPM) with minus and plus."),
];

use std::{io, path::{Path, PathBuf}, sync::mpsc::RecvTimeoutError, time::{Duration, Instant}};
use violet::{device::*, faceplate as fp, keyboard::{self, Key, Keyboard}, Fonts};
use drill::{letter, Drill};
use morse::{Decoder, Keyer, Pulse};

const ROOT: &str = "/data/morse";
const LIMIT: usize = 80;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab { Practice, Send, Type }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Page(Tab), Speed(i8), Listen(usize), Next, Replay, Answer(usize), Scores, Scroll(i8),
    Mode(bool), Pad(u8), Clear, Play,
}

struct Playback {
    plan: Vec<Pulse>,
    start: u64,
    wpm: u8,
}

impl Playback {
    fn unit(&self, now: u64) -> u32 {
        (now.saturating_sub(self.start) * self.wpm as u64 / 1_200_000) as u32
    }

    fn current(&self, now: u64) -> Option<Pulse> {
        let unit = self.unit(now);
        self.plan.iter().copied().find(|p| p.start <= unit && unit < p.end)
    }
}

struct App {
    guide: help::Guide,
    dir: PathBuf,
    drill: Drill,
    scores: Option<usize>,
    locked: bool,
    unsaved: bool,
    tab: Tab,
    speed: u8,
    audio: sound::Audio,
    playing: Option<Playback>,
    keyboard: Keyboard,
    typing: bool,
    message: String,
    hint: &'static str,
    paddle: bool,
    keyer: Keyer,
    down: Option<Action>,
    held: Option<(u64, u64)>, // Local onset and sample timestamp
    slots: [u8; 16],
    decoder: Decoder,
}

impl App {
    fn new(dir: &Path, seed: u64) -> Self {
        let saved = Drill::load(dir, seed);
        Self {
            guide: help::Guide::default(),
            dir: dir.to_owned(), locked: saved.is_err(), unsaved: false,
            drill: saved.unwrap_or_else(|_| Drill::new(seed)), scores: None,
            tab: Tab::Practice, speed: 15, audio: sound::Audio::new(), playing: None,
            keyboard: Keyboard::with_action("Play"), typing: false, message: String::new(),
            hint: "", paddle: false, keyer: Keyer::default(), down: None,
            held: None, slots: [0;16], decoder: Decoder::default(),
        }
    }

    fn dit(&self) -> u64 { morse::dit_us(self.speed) }

    fn stop(&mut self) {
        self.playing = None;
        self.audio.stop();
    }

    fn cancel(&mut self) {
        self.stop();
        self.held = None;
        self.keyer = Keyer::default();
        self.slots.fill(0);
        self.typing = false;
        self.keyboard = Keyboard::with_action("Play");
        self.down = None;
    }

    fn play(&mut self, text: &str, now: u64) {
        let plan = self.audio.send(text, self.speed);
        if !plan.is_empty() {
            self.playing = Some(Playback { plan, start: now, wpm: self.speed });
        }
    }

    fn key(&mut self, key: Key, now: u64) {
        if key == Key::Go { self.activate(Action::Play, now); return; }
        self.hint = "";
        if let Key::Typed(ch) | Key::Char(ch) = key {
            if ch != ' ' && morse::encode(ch).is_none() {
                self.hint = "That symbol has no supported Morse code.";
                return;
            }
        }
        if self.playing.is_some() { self.stop(); }
        if self.keyboard.press(key, &mut self.message, LIMIT) {
            self.message.make_ascii_uppercase();
        } else if self.message.len() >= LIMIT {
            self.hint = "Message limit reached.";
        }
    }

    fn activate(&mut self, action: Action, now: u64) {
        use Action::*;
        self.hint = "";
        match action {
            Page(tab) => { self.cancel(); self.scores = None; self.tab = tab; }
            Speed(change) => {
                self.cancel();
                self.speed = (i16::from(self.speed) + i16::from(change)).clamp(5,30) as u8;
            }
            Listen(i) => self.play(&letter(i).to_string(), now),
            Next => {
                let ch = self.drill.next();
                self.play(&ch.to_string(), now);
            }
            Replay => {
                if let Some(i) = self.drill.target { self.play(&letter(i).to_string(), now); }
            }
            Answer(i) if self.playing.is_none() && !self.audio.failed() => {
                if self.drill.answer(i) && !self.locked {
                    self.unsaved = self.drill.save(&self.dir).is_err();
                }
            }
            Answer(_) => {}
            Scores => {
                self.stop();
                self.scores = if self.scores.is_some() { None } else { Some(0) };
            }
            Scroll(by) => {
                if let Some(page) = self.scores.as_mut() {
                    *page = page.saturating_add_signed(by as isize).min((self.drill.level-1)/6);
                }
            }
            Mode(paddle) => { self.cancel(); self.paddle = paddle; }
            Clear => {
                self.cancel();
                if self.tab == Tab::Type { self.message.clear(); }
                else { self.decoder = Decoder::default(); }
            }
            Play => {
                if self.playing.is_some() { self.stop(); }
                else if self.message.trim().is_empty() { self.hint = "Type a message first."; }
                else { self.play(&self.message.clone(), now); }
            }
            Pad(_) => {}
        }
    }

    fn apply_paddles(&mut self, mask: u8, now: u64) {
        self.keyer.set(mask);
        self.advance(now);
    }

    fn handle(&mut self, e: Event, now: u64) -> bool {
        let idle = self.down.is_none() && self.slots == [0; 16] && !self.typing;
        if self.guide.handle(&e, idle) {
            if self.guide.open() && self.playing.is_some() { self.stop(); }
            return true;
        }
        if self.tab == Tab::Type {
            if let Some(key) = keyboard::from_event(&e) {
                self.key(key,now);
                return true;
            }
            if e.kind == TOUCH_DOWN { self.typing = e.y >= keyboard::TOP; }
            if self.typing && matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                for key in self.keyboard.touch(e.kind,e.x,e.y,&self.message) { self.key(key,now); }
                if e.kind == TOUCH_UP { self.typing = false; }
                return true;
            }
        }
        let hit = view::hit(self, e.x, e.y);
        // Violet emits MT slot events alongside primary touches. A slot
        // supersedes the primary paddle when present, never counting it twice.
        if matches!(e.kind, MT_DOWN | MT_MOVE | MT_UP) {
            if self.tab != Tab::Send || !self.paddle { return false; }
            let Some(slot) = self.slots.get_mut(e.code as usize) else { return false };
            let before = *slot;
            *slot = match (e.kind,hit) {
                (MT_DOWN, Some(Action::Pad(side))) => side,
                (MT_MOVE, Some(Action::Pad(side))) if before != 0 => side,
                _ => 0,
            };
            if *slot == before { return false; }
            let mask = self.slots.iter().fold(0, |m,s| m|s);
            self.apply_paddles(mask,now);
            return true;
        }
        match e.kind {
            TOUCH_DOWN => {
                self.down = hit;
                if let Some(Action::Pad(side)) = hit {
                    if self.paddle {
                        if self.slots == [0;16] { self.apply_paddles(side,now); }
                    } else {
                        self.decoder.idle(now,self.dit());
                        self.held = Some((now,e.t_us));
                        self.audio.hold();
                    }
                }
            }
            TOUCH_MOVE if matches!(self.down, Some(Action::Pad(_))) && self.paddle => {
                if self.slots != [0;16] { return false; }
                let side = match hit { Some(Action::Pad(s)) => s, _ => 0 };
                self.apply_paddles(side,now);
            }
            TOUCH_UP => {
                if let Some((start, stamp)) = self.held.take() {
                    self.audio.stop();
                    let duration = if stamp > 0 && e.t_us > stamp { e.t_us - stamp }
                        else { now.saturating_sub(start) };
                    self.decoder.push(morse::classify(duration,self.dit()),duration,now);
                } else if matches!(self.down, Some(Action::Pad(_))) {
                    if self.slots == [0;16] { self.apply_paddles(0,now); }
                } else if let Some(action) = self.down.filter(|&a| Some(a) == hit) {
                    self.activate(action,now);
                }
                self.down = None;
            }
            _ => return false,
        }
        true
    }

    fn advance(&mut self, now: u64) -> bool {
        let mut redraw = false;
        if self.tab == Tab::Type {
            let (keys, dirty) = self.keyboard.tick();
            redraw |= dirty || !keys.is_empty();
            for key in keys { self.key(key,now); }
        }
        if let Some(play) = self.playing.as_ref() {
            if play.unit(now) >= play.plan.last().unwrap().end || self.audio.failed() {
                self.playing = None;
                redraw = true;
            } else if self.tab == Tab::Type {
                redraw = true;
            }
        }
        let dit = self.dit();
        if let Some(p) = self.keyer.finish(now) {
            self.decoder.push(p.mark,p.end-p.start,p.end);
            redraw = true;
        }
        if self.held.is_none() && self.keyer.active.is_none() {
            redraw |= self.decoder.idle(now,dit);
        }
        if let Some(p) = self.keyer.start(now,dit) {
            self.audio.mark(p.mark,self.speed);
            redraw = true;
        }
        redraw || self.held.is_some()
    }

    fn wait(&self, now: u64) -> Duration {
        let mut us = 3_600_000_000;
        if self.held.is_some() || self.playing.is_some() { us = 20_000; }
        if let Some(due) = self.keyer.deadline() { us = us.min(due.saturating_sub(now)); }
        if self.held.is_none() && self.keyer.active.is_none() {
            if let Some(due) = self.decoder.deadline(self.dit()) { us = us.min(due.saturating_sub(now)); }
        }
        let wait = Duration::from_micros(us);
        if self.tab == Tab::Type {
            if let Some(t) = self.keyboard.next_tick() { return wait.min(t.saturating_duration_since(Instant::now())); }
        }
        wait
    }
}

fn main() -> io::Result<()> {
    let mut screen = Screen::open()?;
    let events = events()?;
    let _ = violet::enable_multitouch();
    let mut canvas = screen.canvas();
    let f = fp::Typography::load();
    let fonts = Fonts::faceplate();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_nanos() as u64;
    let mut app = App::new(Path::new(ROOT),seed);
    let clock = Instant::now();
    let mut dirty = true;
    let mut focused = true;
    loop {
        let frame = Instant::now();
        let now = clock.elapsed().as_micros() as u64;
        dirty |= app.advance(now);
        let wait = app.wait(now);
        dirty |= app.guide.tick();
        if focused && dirty {
            view::draw(&app, &mut canvas, &f, &fonts, fp::g(), fp::b(), now);
            app.guide.draw(&mut canvas, &f);
            screen.show_all(&canvas);
            dirty = false;
        }
        match events.recv_timeout(app.guide.wait(wait.saturating_sub(frame.elapsed()))) {
            Ok(e) if e.kind == LIFECYCLE && e.value == QUIT => break,
            Ok(e) if e.kind == LIFECYCLE && e.value == FOCUS_LOST => {
                focused = false;
                app.guide.cancel_touch();
                app.cancel();
            }
            Ok(e) if e.focus_gained() => {
                focused = true;
                fp::refresh();
                dirty = true;
            }
            Ok(e) if focused => dirty |= app.handle(e,clock.elapsed().as_micros() as u64),
            Err(RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
    app.stop();
    Ok(())
}

#[cfg(test)]
mod tests;
