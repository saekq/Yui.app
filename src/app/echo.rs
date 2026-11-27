//! The Echo Chamber: music together, from your own files (no streaming service: a
//! song you have, played into the voice room like a small radio).
//!
//! - In a call, "play music" (or dropping a file on the room) picks a song: WAV here,
//!   and on Windows anything the system plays (MP3, AAC, WMA, FLAC). It is read on a
//!   worker thread and plays into the room for everyone in it.
//! - The music symbiote is a jellyfish of dots hovering by the voice grove's lanterns.
//!   While music plays a glowing vine grows out of it and winds round the lanterns as a
//!   sine wave, swelling and trembling with the bass; and a second, dimmer wave of dust
//!   flows up every lantern's thread on the beat. Click the jellyfish to rest it (the
//!   music paused, for you).
//! - Dragging the lantern of whoever plays the music changes only the music's volume
//!   for you, not their voice.
//! - The night garden's studio keeps a record going (made here, so the demo needs no
//!   file): join the room to hear it.

use super::App;
use crate::anim;
use crate::audio::{self, Song};
use crate::model::Id;
use crate::platform::{CursorIcon, Host};
use crate::ui::{self, Rect};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

pub struct Playing {
    pub ch: Id,
    pub host: Id,
    pub title: String,
    pub song: Arc<Song>,
    /// Seconds into it.
    pub t: f32,
    /// Frames sent to the speaker so far.
    pushed: usize,
    pub paused: bool,
    /// The studio's record goes round and round; a song of yours plays once.
    pub loops: bool,
    pub since: f32,
    mine: bool,
}

#[derive(Default)]
pub struct Echo {
    pub playing: Option<Playing>,
    /// A song being read: for which room, its name, the answer when it comes.
    loading: Option<(Id, String, Receiver<Option<Vec<i16>>>)>,
    /// Asked to pick a song for this room (the picker needs the host).
    pub want_pick: Option<Id>,
    /// Files dropped on a room while in a call.
    pub dropped: Vec<(Id, std::path::PathBuf)>,
    demo: Option<Arc<Song>>,
    hearing: bool,
    /// Where each grove's jellyfish was drawn (for drops and clicks).
    pub jelly_at: HashMap<Id, (f32, f32)>,
    /// The lanterns of the room playing, as drawn: (knot, lantern) pairs.
    pub lanterns: Vec<((f32, f32), (f32, f32))>,
}

impl App {
    /// The bass right now (0..1), and how far the music has come (for the visuals).
    pub(super) fn echo_bass(&self, ch: Id) -> Option<f32> {
        let p = self.echo.playing.as_ref().filter(|p| p.ch == ch)?;
        if p.paused || self.still_world() {
            return Some(0.0);
        }
        Some(p.song.bass_at(p.t))
    }

    /// Start reading a song for a room on a worker thread.
    pub(super) fn echo_start_file(&mut self, ch: Id, path: std::path::PathBuf) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "a song".into());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::platform::decode_audio(&path));
        });
        self.echo.loading = Some((ch, name.chars().take(60).collect(), rx));
        self.toast_note("reading the song...");
    }

    /// Every frame, where the host is at hand: songs read, the studio's record, and
    /// the music to the speaker while you are in the room.
    pub(super) fn tend_echo(&mut self, host: &mut dyn Host) {
        let t = self.time;
        let dt = self.ui.dt.min(0.1);
        if let Some(ch) = self.echo.want_pick.take() {
            if let Some(p) = host.pick_files().into_iter().next() {
                self.echo_start_file(ch, p);
            }
        }
        if let Some((ch, p)) = self.echo.dropped.pop() {
            self.echo_start_file(ch, p);
            self.echo.dropped.clear();
        }
        // a song finished reading
        let done = self.echo.loading.as_ref().and_then(|l| l.2.try_recv().ok());
        if let Some(res) = done {
            let (ch, title, _) = self.echo.loading.take().unwrap();
            match res {
                Some(pcm) if pcm.len() >= 2 * 4410 => {
                    host.music_stop();
                    let me = self.store.me;
                    self.echo.playing = Some(Playing { ch, host: me, title: title.clone(), song: Arc::new(Song::new(pcm)), t: 0.0, pushed: 0, paused: false, loops: false, since: t, mine: true });
                    self.toast_note(&format!("playing {title} to the room"));
                }
                _ => self.toast_note("that file could not be played (WAV works everywhere; MP3 and others on Windows)"),
            }
        }
        // the studio's record: a place with a jellyfish and people in its voice grove
        let ours = self.echo.playing.as_ref().map_or(false, |p| p.mine);
        if !ours {
            let mut found: Option<(Id, Id)> = None;
            for c in self.store.communities.iter() {
                let jelly = self.store.place(c.id).jelly || c.spirits & crate::model::SPIRIT_FIREFLY != 0;
                if !jelly {
                    continue;
                }
                for ch in self.store.community_channels(c.id) {
                    if self.store.channel(ch).map_or(false, |x| x.kind == crate::model::ChannelKind::Voice) {
                        let people = self.sim.voice_users(ch);
                        if let Some(&first) = people.first() {
                            found = Some((ch, first));
                            break;
                        }
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            match found {
                Some((ch, who)) => {
                    if self.echo.playing.as_ref().map_or(true, |p| p.ch != ch) {
                        let song = self.echo.demo.get_or_insert_with(|| Arc::new(Song::new(audio::demo_track()))).clone();
                        self.echo.playing = Some(Playing { ch, host: who, title: "a record in the studio".into(), song, t: 0.0, pushed: 0, paused: false, loops: true, since: t, mine: false });
                    }
                }
                None => self.echo.playing = None,
            }
        }
        // the music goes on; you hear it while you are in its room
        let in_room = self.echo.playing.as_ref().map_or(false, |p| self.voice.channel == Some(p.ch) && !p.paused && !self.voice.deafened);
        let on = if self.store.settings.sounds { 1.0 } else { 0.0 };
        let vol = (self.store.settings.music_volume * self.store.settings.volume * on).clamp(0.0, 2.0);
        if let Some(p) = self.echo.playing.as_mut() {
            let dur = p.song.frames() as f32 / audio::RATE as f32;
            if !p.paused {
                if in_room {
                    // keep about a fifth of a second queued, and follow what is heard
                    let block = 2048usize;
                    let mut guard = 0;
                    loop {
                        let queued = host.music_queued().unwrap_or(0);
                        if queued > audio::RATE as usize / 5 || guard > 8 {
                            break;
                        }
                        guard += 1;
                        let frames = p.song.frames();
                        if frames == 0 {
                            break;
                        }
                        let start = if p.loops { p.pushed % frames } else { p.pushed.min(frames) };
                        if start >= frames && !p.loops {
                            break;
                        }
                        let end = (start + block).min(frames);
                        let chunk: Vec<i16> = p.song.pcm[start * 2..end * 2].iter().map(|s| (*s as f32 * vol).clamp(-32768.0, 32767.0) as i16).collect();
                        if !host.music_push(&chunk) {
                            break;
                        }
                        p.pushed += end - start;
                    }
                    let queued = host.music_queued().unwrap_or(0);
                    let heard = p.pushed.saturating_sub(queued) as f32 / audio::RATE as f32;
                    p.t = if p.loops { heard % dur.max(0.01) } else { heard };
                    self.echo.hearing = true;
                } else {
                    p.t += dt;
                    if p.loops {
                        p.t %= dur.max(0.01);
                    }
                    p.pushed = (p.t * audio::RATE as f32) as usize;
                }
            }
            if !p.loops && p.t >= dur {
                self.echo.playing = None;
                host.music_stop();
                self.echo.hearing = false;
                return;
            }
        }
        if !in_room && self.echo.hearing {
            host.music_stop();
            self.echo.hearing = false;
        }
    }

    /// The jellyfish in each grove with one, and, while music plays, the resonance
    /// vine and the dust flowing up the threads.
    pub(super) fn echo_ui(&mut self) {
        if !self.tree_ready() || self.fell_dead() {
            return;
        }
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.still_world();
        let alpha = self.tree_alpha() * self.fell_tree_alpha();
        if alpha <= 0.02 {
            return;
        }
        let spots = self.grove_spots();
        let (mx, my) = self.ui.mouse();
        let mut jelly_at = HashMap::new();
        for (ch, (cx, cy), people, k, _) in spots {
            let Some(cid) = self.community_of(ch) else { continue };
            let jelly = self.store.place(cid).jelly || self.store.community(cid).map_or(false, |c| c.spirits & crate::model::SPIRIT_FIREFLY != 0);
            let playing_here = self.echo.playing.as_ref().map_or(false, |p| p.ch == ch);
            if !(jelly && !people.is_empty()) && !playing_here {
                continue;
            }
            // only the first voice grove of a place keeps the jellyfish
            let first_voice = self.store.community_channels(cid).into_iter().find(|x| self.store.channel(*x).map_or(false, |c| c.kind == crate::model::ChannelKind::Voice));
            if !playing_here && first_voice != Some(ch) {
                continue;
            }
            let zs = (k / 0.19).max(1.3);
            let bass = self.echo_bass(ch).unwrap_or(0.0);
            let paused = self.echo.playing.as_ref().map_or(true, |p| p.paused);
            // it hovers beside the grove, drifting
            let drift = if still { (0.0, 0.0) } else { ((t * 0.37 + ch as f32).sin() * 6.0, (t * 0.53).sin() * 4.0) };
            let (jx, jy) = (cx + 42.0 * zs + drift.0, cy + 14.0 * zs + drift.1);
            jelly_at.insert(ch, (jx, jy));
            let id = ui::id2(ui::id("jellyfish"), ch);
            let resp = self.ui.interact(id, Rect::new(jx - 12.0 * zs, jy - 10.0 * zs, 24.0 * zs, 30.0 * zs), CursorIcon::Hand);
            if resp.clicked {
                if let Some(p) = self.echo.playing.as_mut().filter(|p| p.ch == ch) {
                    p.paused = !p.paused;
                }
            }
            if resp.hover_t > 0.3 {
                let what = match self.echo.playing.as_ref().filter(|p| p.ch == ch) {
                    Some(p) if p.paused => format!("{}, resting: click to play", p.title),
                    Some(p) => format!("{}: click to rest it", p.title),
                    None => "the jellyfish plays music to the room".to_string(),
                };
                self.hints.extra.push((id, what));
            }
            self.draw_jellyfish(jx, jy, zs, bass, alpha * (0.85 + 0.15 * resp.hover_t), if paused { 0.0 } else { t });
            // the resonance vine and the wave up the threads
            if playing_here && !paused {
                let since = self.echo.playing.as_ref().map_or(t, |p| p.since);
                let grow = if still { 1.0 } else { anim::smoothstep(0.0, 1.4, t - since) };
                // through every lantern of this grove, in turn
                let mut pts: Vec<(f32, f32)> = vec![(jx, jy + 6.0 * zs)];
                let mut lanterns: Vec<((f32, f32), (f32, f32))> =
                    self.lanterns.iter().filter(|(kk, l)| kk.0 == ch && l.gone.is_none() && l.pos.2 > 0.0).map(|(_, l)| ((cx, cy + 4.0 * zs), (l.pos.0, l.pos.1 + 5.0 * l.pos.2))).collect();
                lanterns.sort_by(|a, b| b.1 .0.partial_cmp(&a.1 .0).unwrap_or(std::cmp::Ordering::Equal));
                if let Some(c) = self.choruses.get(&ch) {
                    lanterns = vec![((cx, cy), (c.last.0, c.last.1))];
                }
                for l in &lanterns {
                    pts.push(l.1);
                }
                self.echo.lanterns = lanterns.clone();
                let total: f32 = pts.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum::<f32>().max(1.0);
                let mut walked = 0.0;
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let len = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                    let (dx, dy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
                    let (nx, ny) = (-dy, dx);
                    let n = (len / 1.8) as usize + 1;
                    for j in 0..n {
                        let s = walked + j as f32 / n as f32 * len;
                        if s / total > grow {
                            break;
                        }
                        let u = j as f32 / n as f32;
                        // a sine wave, swelling with the bass, travelling along it
                        let amp = (2.0 + 6.0 * bass) * zs.min(2.0) * (u * PI).sin().max(0.25);
                        let wave = (s * 0.09 - t * 7.0).sin() * amp + if still { 0.0 } else { (t * 47.0 + s).sin() * 0.6 * bass };
                        let (x, y) = (a.0 + dx * len * u + nx * wave, a.1 + dy * len * u + ny * wave);
                        let lit = 0.35 + 0.6 * bass;
                        self.ui.circle(x, y, 0.55 + 0.35 * bass, ui::with_alpha(ui::mix(pal.soft, pal.ink, lit), alpha * (0.45 + 0.5 * bass)));
                    }
                    walked += len;
                }
                // the second wave: dimmer dust flowing up each thread on the beat
                for (knot, lan) in lanterns {
                    let (dx, dy) = (knot.0 - lan.0, knot.1 - lan.1);
                    for q in 0..5 {
                        let u = ((t * 0.9 + q as f32 * 0.2) % 1.0 + 1.0) % 1.0;
                        let (x, y) = (lan.0 + dx * u, lan.1 + dy * u);
                        self.ui.circle(x, y, 0.6 + 0.5 * bass, ui::with_alpha(pal.soft, alpha * (0.25 + 0.5 * bass) * (u * PI).sin()));
                    }
                }
                self.ui.wants_frame = true;
            }
            let _ = (mx, my);
        }
        self.echo.jelly_at = jelly_at;
        if !still && !self.echo.jelly_at.is_empty() {
            self.ui.wants_frame = true;
        }
    }

    /// A jellyfish of dots: a bell that breathes (and clenches on the beat) and long
    /// tentacles waving under it.
    fn draw_jellyfish(&mut self, x: f32, y: f32, zs: f32, bass: f32, alpha: f32, t: f32) {
        let pal = self.ui.pal;
        let s = zs.clamp(1.0, 2.4) * 1.15;
        let pulse = 1.0 - 0.12 * bass + if t > 0.0 { 0.04 * (t * 1.4).sin() } else { 0.0 };
        self.ui.glow(x, y, 14.0 * s, ui::with_alpha(pal.bg, 0.55 * alpha));
        self.ui.glow(x, y, 10.0 * s * (1.0 + 0.4 * bass), ui::with_alpha(pal.ink, alpha * (0.08 + 0.22 * bass)));
        // the bell
        for i in 0..46 {
            let a = PI * (i as f32 / 45.0);
            let r = 8.0 * s;
            let (bx, by) = (x - a.cos() * r * pulse, y - a.sin() * r * 0.75 / pulse.max(0.5));
            self.ui.circle(bx, by, 0.6, ui::with_alpha(ui::mix(pal.soft, pal.ink, 0.8), alpha));
            if i % 3 == 0 {
                // the bell's inside, faint
                let k = 0.55 + 0.3 * anim::hash01(i as u64 * 7);
                self.ui.circle(x - a.cos() * r * pulse * k, y - a.sin() * r * 0.75 * k, 0.5, ui::with_alpha(pal.soft, alpha * 0.5));
            }
        }
        // its rim, and the tentacles
        for k in 0..7 {
            let tx = x + (k as f32 / 6.0 - 0.5) * 14.0 * s * pulse;
            let ph = k as f32 * 0.9;
            for j in 0..12 {
                let u = j as f32 / 11.0;
                let sway = if t > 0.0 { (t * 2.2 + ph + u * 4.0).sin() * 3.0 * s * u } else { 0.0 };
                self.ui.circle(tx + sway, y + 1.0 + u * 20.0 * s * (1.0 + 0.2 * bass), 0.45 + 0.2 * (1.0 - u), ui::with_alpha(pal.soft, alpha * (0.75 - 0.55 * u)));
            }
        }
        let _ = TAU;
    }
}
