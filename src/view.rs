use crate::{drill::{letter, ROUND}, morse::{self, DIT, DAH, BOTH}, Action, App, Tab};
use violet::{Canvas, Color, Fonts, faceplate::{self as fp, Roles, Typography, studio::rect}};
use Action::*;

struct Button {
    action: Action,
    area: [f32; 4],
    label: String,
    strong: bool,
    enabled: bool,
}

// The same layout drives rendering and touch targets.
fn buttons(a: &App) -> Vec<Button> {
    let mut v = Vec::new();
    let mut add = |action,area,label:&str,strong,enabled| {
        v.push(Button { action, area, label: label.to_owned(), strong, enabled });
    };
    for (i,(tab,name)) in [(Tab::Practice,"Practice"),(Tab::Send,"Key"),(Tab::Type,"Type")].into_iter().enumerate() {
        add(Page(tab),[12.+i as f32*113.,81.,110.,46.],name,tab == a.tab,true);
    }
    add(Speed(-1),[12.,137.,67.,44.],"−",false,a.speed>5);
    add(Speed(1),[281.,137.,67.,44.],"+",false,a.speed<30);
    match a.tab {
        Tab::Practice => {
            let d = &a.drill;
            if let Some(page) = a.scores {
                for i in 0..6.min(d.level - page*6) {
                    let n = page*6+i;
                    add(Listen(n),[12.,244.+i as f32*55.,336.,51.],"",false,true);
                }
                if page>0 { add(Scroll(-1),[12.,583.,99.,47.],"Previous",false,true); }
                if (page+1)*6<d.level { add(Scroll(1),[249.,583.,99.,47.],"More",false,true); }
                add(Scores,[12.,648.,336.,55.],"Back to practice",true,true);
            } else {
                let playing = a.playing.is_some();
                if d.target.is_none() {
                    for (j,i) in [d.level-2,d.level-1].into_iter().enumerate() {
                        add(Listen(i),[12.+170.*j as f32,449.,166.,80.],"",false,true);
                    }
                    add(Next,[12.,563.,336.,61.],"Start challenge",true,!playing);
                } else {
                    let answered = d.guess.is_some();
                    let count = d.choices.len();
                    let cols = if count == 2 || count == 4 { 2 } else { 3 };
                    let w = 340./cols as f32;
                    for (i,&n) in d.choices.iter().enumerate() {
                        let x = 12.+(i%cols) as f32*w;
                        let y = if count<=3 {454.} else {413.+(i/cols) as f32*64.};
                        add(Answer(n),[x,y,w-4.,60.],&letter(n).to_string(),
                            answered && d.target==Some(n), !answered && !playing && !a.audio.failed());
                    }
                    add(Replay,[12.,563.,if answered{146.}else{336.},61.],
                        if playing{"Listening…"}else{"Hear again"},false,!playing);
                    if answered {
                        add(Next,[162.,563.,186.,61.], if d.answered == ROUND { "New challenge" } else { "Next signal" },true,!playing);
                    }
                }
                add(Scores,[12.,653.,336.,51.],"My scores",false,true);
            }
        }
        Tab::Send => {
            add(Mode(false),[12.,197.,166.,46.],"Straight key",!a.paddle,true);
            add(Mode(true),[182.,197.,166.,46.],"Iambic paddles",a.paddle,true);
            add(Clear,[252.,254.,96.,49.],"Clear",false,true);
            if a.paddle {
                add(Pad(DIT),[12.,529.,132.,160.],"Dit",a.keyer.held & DIT != 0,true);
                add(Pad(BOTH),[148.,529.,64.,160.],"Both",a.keyer.held == BOTH,true);
                add(Pad(DAH),[216.,529.,132.,160.],"Dah",a.keyer.held & DAH != 0,true);
            } else { add(Pad(0),[12.,529.,336.,160.],"Hold to key",true,true); }
        }
        Tab::Type => {
            add(Clear,[12.,358.,98.,57.],"Clear",false,true);
            add(Play,[114.,358.,234.,57.],if a.playing.is_some(){"Stop"}else{"Play message"},true,true);
        }
    }
    v
}

pub fn hit(a: &App, px: i32, py: i32) -> Option<Action> {
    let (u,v) = (px as f32/2.,py as f32/2.);
    for key in buttons(a) {
        let [x,y,w,h] = key.area;
        if key.enabled && (x..x+w).contains(&u) && (y..y+h).contains(&v) { return Some(key.action); }
    }
    None
}

fn style(size: f32) -> fp::Style { fp::Style{ size, line: 20., weight:500, ..fp::t().body } }

fn label(c: &mut Canvas, f: &Typography, value: &str, x:f32, y:f32, size:f32, ink:Color) {
    f.label_mid(c,style(size),value,x-100.,x+100.,y-10.,ink);
}

// Dots and rounded dashes retain the 1:3 duration ratio.
fn marks(c:&mut Canvas, code:&str, x:f32, y:f32, size:f32, ink:Color) {
    let width = code.chars().map(|s| morse::units(s)+1).sum::<u32>().saturating_sub(1);
    let mut at = x-width as f32*size/2.;
    for s in code.chars() {
        let w = morse::units(s) as f32*size;
        c.round_rect(rect(at,y-size/2.,w,size),size,ink);
        at += w+size;
    }
}

fn wave(c:&mut Canvas,x:f32,y:f32,ink:Color) {
    for (i,h) in [6.,12.,26.,14.,37.,53.,29.,14.,41.,25.,11.,23.,6.].into_iter().enumerate() {
        c.round_rect(rect(x-56.+9.*i as f32,y-h/2.,5.,h),5.,ink);
    }
}

fn key_face(c:&mut Canvas,f:&Typography,a:&App,b:&Roles,key:&Button) {
    let [x,y,w,h] = key.area;
    let (cx,cy)=(x+w/2.,y+h/2.);
    let pressed = a.down==Some(key.action) || matches!(key.action,Listen(i)
        if a.playing.as_ref().is_some_and(|p| p.plan[0].letter == letter(i)));
    let fill = match (key.strong,pressed) {
        (true,true) => b.strong_pressed, (true,false) => b.strong,
        (false,true) => b.key_pressed, _ => b.key,
    };
    c.round_rect(rect(x,y,w,h),if h>54.{39.}else{29.},fill);
    let ink = if key.strong {b.on_strong} else if key.enabled {b.ink_1} else {b.ink_3};
    match key.action {
        Listen(i) => {
            let ch = letter(i);
            let code = morse::encode(ch).unwrap();
            if a.scores.is_some() {
                let score=a.drill.scores[i];
                label(c,f,&ch.to_string(),x+25.,cy,20.,ink);
                marks(c,code,x+98.,cy,5.5,ink);
                let text = format!("{} / {}",score.hits,score.tries);
                f.label_end(c,style(13.),&f.fit(style(13.),&text,79.),x+w-79.,cy-10.,b.ink_2);
                f.label_end(c,style(14.),&score.label(),x+w-17.,cy-10.,ink);
            } else {
                label(c,f,&format!("Hear {ch}"),cx,cy-12.,16.,ink);
                marks(c,code,cx,cy+13.,6.,ink);
            }
        }
        Pad(side) => {
            if side==0 {
                let held = a.held.is_some();
                c.circle(cx*2.,(cy-20.)*2.,if held{16.}else{26.},ink);
                label(c,f,if held {"Release to send"} else {&key.label},cx,cy+22.,18.,ink);
            } else {
                let code=match side {DIT=>".",DAH=>"-",_=>".-"};
                marks(c,code,cx,cy-15.,if side==BOTH{6.}else{12.},ink);
                label(c,f,&key.label,cx,cy+19.,if side==BOTH{14.}else{18.},ink);
            }
        }
        Answer(i) => {
            let col=if a.drill.guess==Some(i) && !key.strong {b.fault} else {ink};
            label(c,f,&key.label,cx,cy,23.,col);
        }
        _ => label(c,f,&key.label,cx,cy,if h>54.{16.}else{15.},ink),
    }
}

fn practice(c:&mut Canvas,f:&Typography,a:&App,g:&Roles,b:&Roles) {
    let d=&a.drill;
    if let Some(page)=a.scores {
        label(c,f,"Tap a character to hear it",180.,216.,16.,g.ink_1);
        label(c,f,&format!("{} / {}",page+1,d.level.div_ceil(6)),180.,607.,14.,g.ink_2);
        return;
    }
    if let Some(i)=d.target {
        let n = d.answered+u8::from(d.guess.is_none());
        c.round_rect(rect(12.,199.,336.,198.),44.,b.key);
        for j in 0..ROUND {
            c.round_rect(rect(58.+50.*j as f32,221.,44.,4.),4.,
                if j<n {b.ink_1} else {b.ink_4});
        }
        if let Some(choice)=d.guess {
            let ch=letter(i);
            let result = if choice==i {format!("Correct · {ch}")} else {format!("That was {ch}")};
            label(c,f,&result,180.,266.,25.,b.ink_1);
            marks(c,morse::encode(ch).unwrap(),180.,308.,8.,b.ink_1);
            let status = if let Some(new) = d.unlocked {
                format!("{} of 5 correct · Added {new}",d.correct)
            } else if n == ROUND { format!("{} of 5 correct",d.correct) }
            else if choice!=i {format!("You chose {} · More {} practice ahead",letter(choice),ch)}
            else {format!("{} of {} correct",d.correct,d.answered)};
            label(c,f,&status,180.,362.,14.,b.ink_2);
        } else {
            wave(c,180.,284.,b.ink_1);
            label(c,f,"What did you hear?",180.,339.,21.,b.ink_1);
            label(c,f,&format!("Signal {n} of 5"),180.,371.,14.,b.ink_2);
        }
    } else {
        c.round_rect(rect(12.,199.,336.,235.),44.,b.key);
        if d.scores.iter().all(|score| score.tries == 0) {
            wave(c,180.,246.,b.ink_1);
            label(c,f,"Learn Morse by ear",180.,302.,22.,b.ink_1);
            label(c,f,"Letters are patterns of short and long tones.",180.,337.,14.,b.ink_2);
            label(c,f,"Tap Hear K and Hear M to compare them.",180.,360.,14.,b.ink_2);
            label(c,f,"Then try a five-signal challenge.",180.,393.,15.,b.ink_1);
        } else {
            wave(c,180.,260.,b.ink_1);
            label(c,f,"Listen for five signals",180.,322.,23.,b.ink_1);
            label(c,f,"Pick the character you hear each time.",180.,362.,14.,b.ink_2);
            label(c,f,"Missed ones come back more often.",180.,385.,14.,b.ink_2);
        }
    }
}

fn text_block(c:&mut Canvas,f:&Typography,s:&str,y:f32,rows:usize,ink:Color) {
    let ty = fp::Style { mono:true,..style(18.) };
    // Messages are ASCII. Wrap at spaces when possible, showing the tail of
    // a long transcript while leaving all of it available to the keyer.
    let width = (298. / f.width(ty, "M")).floor() as usize;
    let mut data = s;
    let mut lines = Vec::new();
    while data.len() > width {
        let at = data[..width].rfind(' ').filter(|&i| i >= width/2).map_or(width,|i| i+1);
        lines.push(&data[..at]);
        data=&data[at..];
    }
    lines.push(data);
    for (i,row) in lines.iter().skip(lines.len().saturating_sub(rows)).enumerate() {
        f.label(c,ty,row,29.,y+i as f32*21.,ink);
    }
}

fn sending(c:&mut Canvas,f:&Typography,a:&App,g:&Roles,b:&Roles,now:u64) {
    f.label(c,style(14.),"Decoded text",18.,268.,g.ink_2);
    c.round_rect(rect(12.,311.,336.,154.),42.,b.key);
    if a.decoder.text.is_empty() {
        label(c,f,"Try a single dot for E",180.,348.,17.,b.ink_1);
        label(c,f,if a.paddle {"Tap Dit, then pause."} else {"Tap the key briefly, then pause."},180.,379.,14.,b.ink_2);
    } else { text_block(c,f,&a.decoder.text,329.,3,b.ink_1); }
    let mut live = a.decoder.marks.clone();
    if let Some(p)=a.keyer.active {live.push(p.mark);}
    if let Some(t)=a.held {live.push(morse::classify(now.saturating_sub(t.0),a.dit()));}
    if live.is_empty() { live.clone_from(&a.decoder.previous); }
    marks(c,&live,180.,431.,7.,b.ink_1);
    let elapsed = a.held.map(|(t,_)| now.saturating_sub(t))
        .or(a.keyer.active.map(|p| p.end-p.start)).or(a.decoder.last_us);
    let detail = match elapsed {
        Some(dt) => format!("{} ms · {}",dt/1000,if dt<2*a.dit(){"dit"}else{"dah"}),
        None => format!("Dit {} ms    Dah {} ms",a.dit()/1000,a.dit()*3/1000),
    };
    label(c,f,&detail,180.,497.,15.,g.ink_2);
}

fn typing(c:&mut Canvas,f:&Typography,a:&App,b:&Roles,now:u64) {
    c.round_rect(rect(12.,197.,336.,149.),40.,b.key);
    if a.message.is_empty() {
        label(c,f,"Try typing SOS",180.,252.,18.,b.ink_1);
        label(c,f,"Tap Play message to hear it in Morse.",180.,284.,14.,b.ink_2);
    }
    else { text_block(c,f,&a.message,211.,5,b.ink_1); }
    if let Some(p)=a.playing.as_ref() {
        let len=p.plan.last().unwrap().end;
        let progress = p.unit(now).min(len) as f32/len as f32;
        c.round_rect(rect(29.,328.,302.,3.),3.,b.ink_4);
        if progress>0.01 {c.round_rect(rect(29.,328.,302.*progress,3.),3.,b.ink_1);}
    } else {
        f.label_end(c,style(12.),&format!("{} / {}",a.message.len(),crate::LIMIT),330.,318.,b.ink_2);
    }
}

pub fn draw(a:&App,c:&mut Canvas,f:&Typography,fonts:&Fonts,g:&Roles,b:&Roles,now:u64) {
    c.fill(c.bounds(),g.chassis);
    crate::help::header_ink(c,f,"Tone Telegraph",crate::SUBTITLE,g.ink_1,g.ink_2);
    label(c,f,&format!("{} WPM",a.speed),180.,158.,17.,g.ink_1);
    match a.tab {
        Tab::Practice=>practice(c,f,a,g,b),
        Tab::Send=>sending(c,f,a,g,b,now),
        Tab::Type=>typing(c,f,a,b,now),
    }
    for key in buttons(a) { key_face(c,f,a,b,&key); }
    let y=if a.tab==Tab::Type {444.} else {726.};
    let warning=if a.audio.failed() {"Audio unavailable. Tap to retry."}
        else if a.tab==Tab::Practice && a.locked {"Scores unreadable. Original file kept."}
        else if a.tab==Tab::Practice && a.unsaved {"Couldn’t save scores."}
        else {a.hint};
    if !warning.is_empty() {label(c,f,warning,180.,y,13.,g.fault);}
    else {
        match a.tab {
            Tab::Practice => label(c,f,"Koch practice · 9 of 10 adds a character",180.,y,13.,g.ink_2),
            Tab::Send => label(c,f,if a.paddle {"Hold both to alternate dits and dahs"}
                else {"Tap for a dit. Hold for a dah."},180.,y,13.,g.ink_2),
            Tab::Type => {
                if let Some(p)=a.playing.as_ref().and_then(|p| p.current(now)) {
                    label(c,f,&p.letter.to_ascii_uppercase().to_string(),180.,480.,22.,g.ink_1);
                    marks(c,&p.mark.to_string(),180.,515.,12.,g.ink_1);
                } else if a.playing.is_none() {
                    if let Some(ch)=a.message.trim_end().chars().last() {
                        label(c,f,&ch.to_string(),180.,474.,24.,g.ink_1);
                        marks(c,morse::encode(ch).unwrap(),180.,515.,10.,g.ink_1);
                    } else {
                        label(c,f,"Letters, numbers and Morse punctuation",180.,478.,13.,g.ink_2);
                    }
                }
            }
        }
    }
    if a.tab==Tab::Type {a.keyboard.draw(c,fonts);} else {fp::home_indicator(c);}
}
