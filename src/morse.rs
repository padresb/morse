//! International Morse. One dit is one unit, a dah is three.
//! The spacing between marks, characters and words is 1, 3 and 7 units.
pub const TABLE: &[(char, &str)] = &[
    ('A', ".-"), ('B', "-..."), ('C', "-.-."), ('D', "-.."), ('E', "."),
    ('F', "..-."), ('G', "--."), ('H', "...."), ('I', ".."), ('J', ".---"),
    ('K', "-.-"), ('L', ".-.."), ('M', "--"), ('N', "-."), ('O', "---"),
    ('P', ".--."), ('Q', "--.-"), ('R', ".-."), ('S', "..."), ('T', "-"),
    ('U', "..-"), ('V', "...-"), ('W', ".--"), ('X', "-..-"), ('Y', "-.--"),
    ('Z', "--.."), ('0', "-----"), ('1', ".----"), ('2', "..---"), ('3', "...--"),
    ('4', "....-"), ('5', "....."), ('6', "-...."), ('7', "--..."), ('8', "---.."),
    ('9', "----."), ('.', ".-.-.-"), (',', "--..--"), ('?', "..--.."),
    ('\'', ".----."), ('!', "-.-.--"), ('/', "-..-."), ('(', "-.--."), (')', "-.--.-"),
    ('&', ".-..."), (':', "---..."), (';', "-.-.-."), ('=', "-...-"), ('+', ".-.-."),
    ('-', "-....-"), ('_', "..--.-"), ('"', ".-..-."), ('$', "...-..-"), ('@', ".--.-."),
];

pub fn encode(ch: char) -> Option<&'static str> {
    TABLE.iter().find(|(c, _)| *c == ch.to_ascii_uppercase()).map(|&(_, v)| v)
}

pub fn decode(marks: &str) -> Option<char> {
    TABLE.iter().find(|(_, v)| *v == marks).map(|&(c, _)| c)
}

pub fn units(mark: char) -> u32 { if mark == '-' { 3 } else { 1 } }

// PARIS with its trailing word gap occupies exactly 50 units.
pub fn dit_us(wpm: u8) -> u64 { 1_200_000 / u64::from(wpm.clamp(5, 30)) }

pub fn classify(held_us: u64, dit: u64) -> char {
    if held_us < dit * 2 { '.' } else { '-' }
}

#[derive(Clone, Copy, Debug)]
pub struct Pulse {
    pub start: u32,
    pub end: u32,
    pub letter: char,
    pub mark: char,
}

/// Absolute unit offsets avoid adding an extra dit of silence between letters.
pub fn message(text: &str) -> Vec<Pulse> {
    let mut out = Vec::new();
    let mut end = 0;
    let mut gap = 0;
    for letter in text.chars() {
        if letter.is_whitespace() {
            if end > 0 { gap = 7; }
            continue;
        }
        let Some(code) = encode(letter) else { continue };
        for mark in code.chars() {
            let start = end + gap;
            end = start + units(mark);
            out.push(Pulse { start, end, letter, mark });
            gap = 1;
        }
        gap = 3;
    }
    out
}

#[derive(Default)]
pub struct Decoder {
    pub text: String,
    pub marks: String,
    pub previous: String,
    pub last_us: Option<u64>,
    up: Option<u64>,
    word_boundary: bool,
}

impl Decoder {
    pub fn push(&mut self, mark: char, duration: u64, up: u64) {
        if self.word_boundary && !self.text.is_empty() { self.text.push(' '); }
        self.word_boundary = false;
        if self.marks.len() < 8 { self.marks.push(mark); }
        self.last_us = Some(duration);
        self.up = Some(up);
    }

    pub fn deadline(&self, dit: u64) -> Option<u64> {
        Some(self.up? + if self.marks.is_empty() { dit * 7 } else { dit * 3 })
    }

    pub fn idle(&mut self, now: u64, dit: u64) -> bool {
        let Some(up) = self.up else { return false };
        let gap = now.saturating_sub(up);
        if gap < 3 * dit { return false; }
        let changed = !self.marks.is_empty();
        if changed {
            self.text.push(decode(&self.marks).unwrap_or('?'));
            if self.text.len() > 128 { self.text.drain(..self.text.len()-128); }
            self.previous = std::mem::take(&mut self.marks);
        }
        if gap >= 7 * dit {
            self.word_boundary = true;
            self.up = None;
        }
        changed
    }
}

pub const DIT: u8 = 1;
pub const DAH: u8 = 2;
pub const BOTH: u8 = 3;

/// Repeat a held side, alternate a squeeze, remember a short tap during a mark.
/// On release a squeeze finishes the current mark without an extra trailing one.
#[derive(Default)]
pub struct Keyer {
    pub held: u8,
    memory: u8,
    last: u8,
    pub active: Option<PulseKey>,
    next: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct PulseKey {
    pub mark: char,
    pub start: u64,
    pub end: u64,
}

impl Keyer {
    pub fn set(&mut self, mask: u8) {
        if mask == BOTH { self.memory = 0; }
        else if mask != 0 && mask != self.held && self.held != BOTH { self.memory |= mask; }
        self.held = mask;
    }

    pub fn deadline(&self) -> Option<u64> {
        if let Some(p) = self.active { Some(p.end) }
        else { (self.held | self.memory != 0).then_some(self.next) }
    }

    /// The caller commits the just-finished mark before starting the next one.
    pub fn finish(&mut self, now: u64) -> Option<PulseKey> {
        if now < self.active?.end { return None; }
        self.active.take()
    }

    pub fn start(&mut self, now: u64, dit: u64) -> Option<PulseKey> {
        if self.active.is_some() || now < self.next { return None; }
        let mask = self.held | self.memory;
        let side = match mask {
            0 => return None,
            BOTH if self.last == DIT => DAH,
            BOTH => DIT,
            other => other,
        };
        self.memory &= !side;
        self.last = side;
        let mark = if side == DIT { '.' } else { '-' };
        let end = now + u64::from(units(mark)) * dit;
        self.next = end + dit;
        self.active = Some(PulseKey { mark, start: now, end });
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn international_round_trips_and_spacing() {
        assert_eq!(TABLE.len(), 54);
        for &(c, code) in TABLE {
            assert_eq!(encode(c.to_ascii_lowercase()), Some(code));
            assert_eq!(decode(code), Some(c));
        }
        assert_eq!(encode('☼'), None);
        assert_eq!(decode("........"), None);
        assert_eq!(message("PARIS").last().unwrap().end + 7, 50);
        let seq = message("  A B  E ");
        let gaps: Vec<_> = seq.iter().map(|p| (p.start, p.end)).collect();
        assert_eq!(gaps, [(0,1),(2,5),(12,15),(16,17),(18,19),(20,21),(28,29)]);
        let mut d = Decoder::default();
        for p in message("SOS 42?") {
            d.idle(p.start as u64, 1);
            d.push(p.mark, (p.end-p.start) as u64, p.end as u64);
        }
        d.idle(1000, 1);
        assert_eq!(d.text, "SOS 42?");
    }

    #[test]
    fn classification_and_gap_boundaries_at_all_speeds() {
        for speed in 5..=30 {
            let u = dit_us(speed);
            assert_eq!(classify(2*u-1,u), '.');
            assert_eq!(classify(2*u,u), '-');
            let mut d = Decoder::default();
            d.push('.', u, u);
            assert!(!d.idle(4*u-1,u));
            d.push('-', 3*u, 7*u);
            assert!(d.idle(10*u,u));
            d.idle(14*u-1,u);
            d.push('.',u,15*u);
            d.idle(22*u,u);
            d.push('-',3*u,25*u);
            d.idle(28*u,u);
            assert_eq!(d.text,"AE T");
        }
    }

    #[test]
    fn squeeze_alternates_repeats_and_releases_cleanly() {
        let mut k = Keyer::default();
        k.set(BOTH);
        assert_eq!(k.start(0, 10).unwrap().mark, '.');
        assert!(k.finish(9).is_none());
        assert_eq!(k.finish(10).unwrap().mark, '.');
        assert!(k.start(19,10).is_none());
        assert_eq!(k.start(20,10).unwrap().mark, '-');
        k.finish(50);
        assert_eq!(k.start(60,10).unwrap().mark, '.');
        k.set(0);
        k.finish(70);
        assert!(k.deadline().is_none());
        k.set(DAH);
        k.set(0);
        assert_eq!(k.start(80,10).unwrap().mark, '-');
        k.finish(110);
        k.set(DAH);
        assert_eq!(k.start(120,10).unwrap().mark, '-');
    }
}
