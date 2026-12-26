//! Five prompts per challenge. Advance the Koch set after two challenges at 90%.
use std::{fs, io::{self, Write}, path::Path};

pub const ORDER: &[u8] = b"KMURESNAPTLWIJZFOYVG5Q9H38B427C1D60X";
pub const ROUND: u8 = 5;
pub fn letter(i: usize) -> char { ORDER[i] as char }

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Score {
    pub hits: u32,
    pub tries: u32,
    pub missed: u8,
}

impl Score {
    pub fn label(self) -> String {
        if self.tries == 0 { "New".into() }
        else { format!("{}%", u64::from(self.hits)*100 / u64::from(self.tries)) }
    }
}

pub struct Drill {
    pub scores: [Score; ORDER.len()],
    pub level: usize,
    pub answered: u8,
    pub correct: u8,
    pub target: Option<usize>,
    pub choices: Vec<usize>,
    pub guess: Option<usize>,
    pub unlocked: Option<char>,
    window: u8,
    passed: u8,
    random: u64,
}

impl Drill {
    pub fn new(seed: u64) -> Self {
        Self {
            scores: [Score::default(); ORDER.len()], level: 2,
            answered: 0, correct: 0, target: None, guess: None,
            choices: Vec::new(), unlocked: None, window: 0, passed: 0, random: seed,
        }
    }

    fn sample(&mut self, n: usize) -> usize {
        self.random = self.random.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((self.random >> 32) as usize) % n
    }

    fn weight(&self, i: usize) -> usize {
        let score = self.scores[i];
        let new = if score.tries < 2 { 3 } else { 0 };
        // Recently missed characters earn several more tickets. Correct
        // answers remove the boost gradually, even across app restarts.
        let weight = 2 + new + 4 * score.missed as usize;
        if self.target == Some(i) { weight.div_ceil(2) } else { weight }
    }

    pub fn next(&mut self) -> char {
        if self.answered == ROUND {
            self.answered = 0;
            self.correct = 0;
            self.unlocked = None;
        }
        let total = (0..self.level).map(|i| self.weight(i)).sum();
        let mut ticket = self.sample(total);
        let mut i = 0;
        while ticket >= self.weight(i) { ticket -= self.weight(i); i += 1; }
        self.guess = None;
        self.target = Some(i);
        self.choices = (0..self.level).filter(|&n| n != i).collect();
        while self.choices.len() > 5 {
            let j = self.sample(self.choices.len());
            self.choices.swap_remove(j);
        }
        self.choices.push(i);
        self.choices.sort_unstable();
        letter(i)
    }

    pub fn answer(&mut self, pick: usize) -> bool {
        let Some(target) = self.target else { return false };
        if self.guess.is_some() || !self.choices.contains(&pick) { return false; }
        self.guess = Some(pick);
        let hit = u8::from(target == pick);
        let score = &mut self.scores[target];
        score.tries = score.tries.saturating_add(1);
        score.hits = score.hits.saturating_add(hit as u32);
        score.missed = if hit == 1 { score.missed.saturating_sub(1) }
            else { (score.missed + 2).min(4) };
        self.answered += 1;
        self.correct += hit;
        self.window += 1;
        self.passed += hit;
        if self.window == 10 {
            if self.passed >= 9 && self.level < ORDER.len() {
                self.unlocked = Some(letter(self.level));
                self.level += 1;
            }
            self.window = 0;
            self.passed = 0;
        }
        true
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut bytes = b"KOCH1".to_vec();
        bytes.extend_from_slice(&[self.level as u8, self.window, self.passed]);
        for s in self.scores {
            bytes.extend_from_slice(&s.hits.to_le_bytes());
            bytes.extend_from_slice(&s.tries.to_le_bytes());
            bytes.push(s.missed);
        }
        let temp = dir.join("scores.tmp");
        let mut out = fs::File::create(&temp)?;
        out.write_all(&bytes)?;
        out.sync_all()?;
        drop(out);
        fs::rename(temp, dir.join("scores"))
    }

    pub fn load(dir: &Path, seed: u64) -> io::Result<Self> {
        let mut drill = Self::new(seed);
        let bytes = match fs::read(dir.join("scores")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(drill),
            other => other?,
        };
        let corrupt = || io::Error::other("invalid scores");
        if bytes.len() != 8+ORDER.len()*9 || &bytes[..5] != b"KOCH1" { return Err(corrupt()); }
        drill.level = bytes[5] as usize;
        drill.window = bytes[6];
        drill.passed = bytes[7];
        if !(2..=ORDER.len()).contains(&drill.level) || drill.window >= 10 || drill.passed > drill.window {
            return Err(corrupt());
        }
        for (s, row) in drill.scores.iter_mut().zip(bytes[8..].chunks_exact(9)) {
            s.hits = u32::from_le_bytes(row[..4].try_into().unwrap());
            s.tries = u32::from_le_bytes(row[4..8].try_into().unwrap());
            s.missed = row[8];
            if s.hits > s.tries || s.missed > 4 { return Err(corrupt()); }
        }
        Ok(drill)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_misses_raise_the_odds_and_survive_reopening() {
        let dir = std::env::temp_dir().join(format!("morse-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut d = Drill::new(41);
        d.next();
        let i = d.target.unwrap();
        let before = d.weight(i);
        assert!(d.answer(1-i));
        assert!(!d.answer(i));
        assert!(d.weight(i) > before);
        d.save(&dir).unwrap();
        let mut opened = Drill::load(&dir, 42).unwrap();
        assert_eq!(opened.scores, d.scores);
        let n = (0..1000).filter(|_| opened.next() == letter(i)).count();
        assert!(n > 600, "{n}");
        fs::write(dir.join("scores"), b"bad").unwrap();
        assert!(Drill::load(&dir, 0).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nine_of_ten_unlocks_another_character_and_answers_are_unique() {
        let mut d = Drill::new(3);
        for i in 0..20 {
            d.next();
            assert!(d.choices.windows(2).all(|w| w[0] < w[1]));
            let target = d.target.unwrap();
            d.answer(if i == 2 || i == 12 || i == 16 { (target+1)%d.level } else { target });
            if i == 9 { assert_eq!(d.unlocked,Some('U')); }
        }
        assert_eq!(d.level, 3);
        assert_eq!(d.scores.iter().map(|s| s.tries).sum::<u32>(), 20);
        assert!(ORDER.iter().all(|&v| crate::morse::encode(v as char).is_some()));
    }
}
