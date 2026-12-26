use super::*;
use std::fs;
use violet::{Canvas, faceplate::{look, themes::THEMES}};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("telegraph-{}-{id}",std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {let _=fs::remove_dir_all(&self.0);}
}

fn event(kind:u16,code:u16,x:i32,y:i32,t_us:u64)->Event {
    Event {kind,code,x,y,t_us,value:0}
}
fn touch(a:&mut App,x:i32,y:i32,now:u64) {
    for kind in [TOUCH_DOWN, TOUCH_UP] {a.handle(event(kind,0,x*2,y*2,now),now);}
}

#[test]
fn five_question_challenge_is_silent_until_requested_and_counts_once() {
    let dir=Scratch::new();
    let mut a=App::new(&dir.0,44);
    assert_eq!(a.tab,Tab::Practice);
    assert!(a.playing.is_none() && a.drill.target.is_none());
    for i in 0..5 {
        let t=i*2_000_000;
        touch(&mut a,220,590,t);
        assert!(a.playing.is_some());
        let right=a.drill.target.unwrap();
        let x=if right==0 {93} else {264};
        touch(&mut a,x,480,t+50);
        assert!(a.drill.guess.is_none(),"wait until the prompt ends");
        a.advance(t+1_000_000);
        touch(&mut a,x,480,t+1_000_001);
        touch(&mut a,x,480,t+1_000_002);
        assert_eq!(a.drill.guess,Some(right));
    }
    assert_eq!(a.drill.correct,5);
    let fresh=App::new(&dir.0,47);
    assert_eq!(fresh.drill.scores,a.drill.scores);
    assert_eq!(fresh.drill.scores.iter().map(|s| s.tries).sum::<u32>(),5);
    touch(&mut a,180,680,11_000_000);
    assert_eq!(a.scores,Some(0));
}

#[test]
fn straight_key_uses_sample_times_and_respects_character_and_word_gaps() {
    let dir=Scratch::new();
    let mut a=App::new(&dir.0,11);
    touch(&mut a,180,101,0);
    let u=a.dit();
    a.handle(event(TOUCH_DOWN,0,360,1200,500),0);
    a.handle(event(TOUCH_UP,0,360,1200,500+u),2*u+500);
    assert_eq!(a.decoder.marks,".");
    a.advance(10*u);
    assert_eq!(a.decoder.text,"E");
    a.handle(event(TOUCH_DOWN,0,360,1200,10*u),10*u);
    a.handle(event(TOUCH_UP,0,360,1200,13*u),13*u);
    a.advance(16*u);
    assert_eq!(a.decoder.text,"E T");
    a.handle(event(TOUCH_DOWN,0,360,1200,17*u),17*u);
    a.cancel();
    a.advance(50*u);
    assert!(a.held.is_none() && a.decoder.marks.is_empty());
}

#[test]
fn primary_duplicates_do_not_double_key_a_two_slot_squeeze() {
    let dir=Scratch::new();
    let mut a=App::new(&dir.0,10);
    touch(&mut a,180,101,0);
    touch(&mut a,274,220,0);
    let u=a.dit();
    a.handle(event(TOUCH_DOWN,0,144,1200,0),0);
    a.handle(event(MT_DOWN,2,144,1200,0),0);
    a.handle(event(MT_DOWN,7,555,1200,1),1);
    a.advance(u);
    a.advance(2*u);
    a.handle(event(TOUCH_UP,0,144,1200,3*u),3*u);
    a.handle(event(MT_UP,2,144,1200,3*u),3*u);
    assert_eq!(a.keyer.held,morse::DAH);
    a.handle(event(MT_UP,7,555,1200,4*u),4*u);
    a.advance(5*u);
    assert_eq!(a.decoder.marks,".-");
    a.advance(9*u);
    assert_eq!(a.decoder.text,"A");
    a.handle(event(TOUCH_DOWN,0,360,1210,10*u),10*u);
    assert_eq!(a.keyer.held,morse::BOTH);
    a.cancel();
    assert!(a.keyer.deadline().is_none());
}

#[test]
fn typed_ascii_uses_native_keyboard_and_bounds_playback() {
    let dir=Scratch::new();
    let mut a=App::new(&dir.0,4);
    touch(&mut a,289,101,5);
    assert_eq!(a.tab,Tab::Type);
    for c in "cq 7".chars() {
        a.handle(Event {value:c as i32,..event(TEXT,0,0,0,10)},10);
    }
    a.key(Key::Typed('*'),15);
    assert_eq!(a.message,"CQ 7");
    a.handle(event(KEY_DOWN,KEY_ENTER,0,0,20),20);
    let p=a.playing.as_ref().unwrap();
    assert_eq!(p.current(20).unwrap().letter,'C');
    let end=p.plan.last().unwrap().end as u64*a.dit();
    a.advance(20+end);
    assert!(a.playing.is_none());
    a.key(Key::Back,30+end);
    for _ in 0..100 {a.key(Key::Typed('X'),40+end);}
    assert_eq!(a.message.len(),LIMIT);
    touch(&mut a,50,390,60+end);
    assert!(a.message.is_empty());
    // Find an actual touch-key by its SDK label rather than a guessed position.
    let (x,y)=(keyboard::TOP..1490).step_by(10).find_map(|y| {
        (0..720).step_by(8).find(|&x| matches!(a.keyboard.key_at(x,y),Some(Key::Char('k')))).map(|x|(x,y))
    }).unwrap();
    for kind in [TOUCH_DOWN,TOUCH_UP] {a.handle(event(kind,0,x+12,y+12,0),70+end);}
    assert_eq!(a.message,"K");
}
fn save_render(c: &Canvas, name: &str) {
    let Some(dir) = std::env::var_os("MORSE_RENDER") else { return };
    let mut bytes = vec![0u8; 54];
    bytes[..2].copy_from_slice(b"BM");
    for (offset, n) in [(2,54+720*1600*3u32),(10,54),(14,40),(18,720),(22,1600)] {
        bytes[offset..offset+4].copy_from_slice(&n.to_le_bytes());
    }
    bytes[26] = 1;
    bytes[28] = 24;
    for row in c.px.chunks_exact(720).rev() {
        for p in row { bytes.extend_from_slice(&p.to_le_bytes()[..3]); }
    }
    fs::write(Path::new(&dir).join(format!("{name}.bmp")),bytes).unwrap();
}

#[test]
fn inspect_sdk_renderings() {
    let dir=Scratch::new();
    let mut a=App::new(&dir.0,90);
    let f=fp::Typography::load();
    let fonts=Fonts::faceplate();
    let mut c=Canvas::new(720,1600);
    let ivory=look::elfenbein();
    let theme=&THEMES[ivory.theme.unwrap()];
    let (g,b,_)=look::colours(theme,false,false,ivory.ground,ivory.boxes);
    let night=look::night();
    let (dg,db,_)=look::colours(theme,true,false,night.ground,night.boxes);
    let mut capture=|a:&App,name:&str,dark:bool| {
        let (g,b)=if dark{(&dg,&db)}else{(&g,&b)};
        view::draw(a,&mut c,&f,&fonts,g,b,0);
        assert!(c.px.contains(&b.strong));
        save_render(&c,name);
    };
    capture(&a,"practice",false);
    a.activate(Action::Next,0);
    a.advance(2_000_000);
    capture(&a,"challenge",true);
    a.activate(Action::Answer(1-a.drill.target.unwrap()),3_000_000);
    capture(&a,"feedback",false);
    a.activate(Action::Scores,4_000_000);
    capture(&a,"scores",false);
    a.activate(Action::Page(Tab::Send),5_000_000);
    a.decoder.text="CQ CQ DE VIOLET".into();
    a.decoder.marks=".-.".into();
    capture(&a,"straight",false);
    a.activate(Action::Mode(true),0);
    capture(&a,"paddles",true);
    a.activate(Action::Page(Tab::Type),0);
    a.message="HELLO FROM VIOLET".into();
    assert!(keyboard::TOP>1070);
    capture(&a,"type",false);
}

#[test]
fn guide_keeps_practice_and_blocks_keyboard_input() {
    let dir = Scratch::new();
    let mut a = App::new(&dir.0, 42);
    touch(&mut a, 180, 590, 0);
    let prompt = a.drill.target;
    assert!(prompt.is_some() && a.playing.is_some());
    touch(&mut a, 334, 50, 20);
    assert!(a.guide.open() && a.playing.is_none());
    touch(&mut a, 93, 480, 1_000_000);
    touch(&mut a, 28, 60, 1_100_000);
    assert!(!a.guide.open());
    assert_eq!(a.drill.target, prompt);
    assert_eq!(a.drill.answered, 0);

    touch(&mut a, 289, 101, 1_200_000);
    a.key(Key::Typed('S'), 1_300_000);
    touch(&mut a, 334, 50, 1_400_000);
    assert!(a.guide.open());
    a.handle(Event {value: 'a' as i32, ..event(TEXT,0,0,0,1_500_000)},1_500_000);
    touch(&mut a, 28, 60, 1_600_000);
    assert_eq!(a.message,"S");
    assert_eq!(a.tab,Tab::Type);
}
