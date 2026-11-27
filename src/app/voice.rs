//! Voice rooms. In local mode the other participants are simulated; your own
//! microphone (Windows) drives your flower cluster in the landscape.

use super::{App, View};
use crate::anim::{self, Spring};
use crate::demo::{Sim, Speech};
use crate::font::Font;
use crate::model::*;
use crate::platform::{CursorIcon, Host};
use crate::text::Style;
use crate::ui::{self, Icon, Rect, TextFx};
use std::collections::HashMap;

pub struct Participant {
    pub user: Id,
    pub slot: usize,
    speech: Speech,
    pub amp: f32,
    pub grow: Spring,
    pub leaving: bool,
}

pub struct Voice {
    pub channel: Option<Id>,
    pub joined_at: f32,
    pub muted: bool,
    pub deafened: bool,
    pub ptt_down: bool,
    pub participants: Vec<Participant>,
    pub my_level: f32,
    pub mic_ok: bool,
    /// The call wants the microphone open (decided here, applied once per frame by the app).
    pub want_mic: bool,
    pulses: HashMap<&'static str, f32>,
    me: Id,
    /// End to end encryption for the call (None: not encrypted, and the room says so).
    pub crypto: Option<crate::e2ee::Call>,
    /// My level as a listener hears it, from the last block that was opened.
    mic_heard: f32,
    /// Who took part in the last key exchange.
    crypto_ids: Vec<u64>,
}

impl Voice {
    pub fn new() -> Voice {
        Voice {
            channel: None,
            joined_at: 0.0,
            muted: false,
            deafened: false,
            ptt_down: false,
            participants: Vec::new(),
            my_level: 0.0,
            mic_ok: false,
            want_mic: false,
            pulses: HashMap::new(),
            me: 0,
            crypto: None,
            mic_heard: 0.0,
            crypto_ids: Vec::new(),
        }
    }

    pub fn toggle_mute(&mut self, time: f32) {
        if self.deafened {
            self.deafened = false;
            self.muted = false;
        } else {
            self.muted = !self.muted;
        }
        self.pulses.insert("mic", time);
    }

    pub fn toggle_deafen(&mut self, time: f32) {
        self.deafened = !self.deafened;
        self.pulses.insert("deafen", time);
    }

    /// A short inward "press" impulse after toggling (0..1).
    pub fn pulse(&self, name: &str, time: f32) -> f32 {
        let Some(&t) = self.pulses.get(name) else { return 0.0 };
        let a = time - t;
        if a > 0.6 {
            return 0.0;
        }
        (1.0 - anim::spring_step(a, 22.0, 0.35)).abs().min(1.0) * (1.0 - a / 0.6)
    }

    pub fn loudest(&self) -> f32 {
        self.participants.iter().map(|p| p.amp).fold(0.0, f32::max)
    }

    pub fn activity(&self) -> f32 {
        if self.channel.is_none() {
            return 0.0;
        }
        (self.participants.iter().filter(|p| !p.leaving).count() as f32 / 4.0).min(1.0)
    }

    /// Per-slot amplitude and growth for the vegetation shader.
    pub fn landscape(&self) -> ([f32; 16], [f32; 16]) {
        let mut amp = [0.0; 16];
        let mut grow = [0.0; 16];
        for p in &self.participants {
            if p.slot < 16 {
                amp[p.slot] = p.amp * if self.deafened && p.user != self.me { 0.35 } else { 1.0 };
                grow[p.slot] = p.grow.pos.clamp(0.0, 1.3);
            }
        }
        (amp, grow)
    }

    pub fn transmitting(&self, st: &Settings) -> bool {
        self.channel.is_some() && !self.muted && !self.deafened && (!st.push_to_talk || self.ptt_down)
    }

    pub fn update(&mut self, sim: &Sim, store: &Store, time: f32, dt: f32, host: &mut dyn Host) {
        self.me = store.me;
        let Some(ch) = self.channel else {
            self.want_mic = false;
            for p in self.participants.iter_mut() {
                p.grow.set(0.0);
                p.grow.update(dt);
                p.amp *= (-6.0 * dt).exp();
            }
            self.participants.retain(|p| p.grow.pos > 0.01 || !p.grow.settled());
            return;
        };
        // Muted or deafened means the microphone is closed, not just ignored.
        self.want_mic = self.transmitting(&store.settings) || (store.settings.push_to_talk && !self.muted && !self.deafened);
        let mut present = vec![store.me];
        present.extend(sim.voice_users(ch));
        for &u in &present {
            if !self.participants.iter().any(|p| p.user == u && !p.leaving) {
                let used: Vec<usize> = self.participants.iter().map(|p| p.slot).collect();
                let slot = (0..16).find(|s| !used.contains(s)).unwrap_or(15);
                let mut grow = Spring::new(0.0, (9.0, 0.5));
                grow.set(1.0);
                self.participants.push(Participant { user: u, slot, speech: Speech::new(u.wrapping_mul(7919) ^ time.to_bits() as u64), amp: 0.0, grow, leaving: false });
            }
        }
        for p in self.participants.iter_mut() {
            if !present.contains(&p.user) {
                p.leaving = true;
                p.grow.set(0.0);
            }
        }
        // Everyone in the call takes part in the key exchange; a change starts a new epoch.
        if let Some(c) = self.crypto.as_mut() {
            let mut ids: Vec<u64> = self.participants.iter().filter(|p| !p.leaving).map(|p| p.user).collect();
            ids.sort_unstable();
            if ids != self.crypto_ids {
                if c.set_members(&ids, &mut |b: &mut [u8]| crate::platform::os_random(b)) {
                    self.crypto_ids = ids;
                } else {
                    // never claim encryption after a failed exchange
                    self.crypto = None;
                }
            }
        }
        let others_talking = self.participants.iter().filter(|p| p.user != store.me && p.speech.speaking()).count();
        let mic = if self.transmitting(&store.settings) {
            // each block is sealed, then opened as a listener opens it; the meter shows
            // what comes out the other end
            let crypto = &mut self.crypto;
            let mut heard = None;
            let raw = host.mic_blocks(&mut |block| {
                if let Some(c) = crypto.as_mut() {
                    let bytes: Vec<u8> = block.iter().flat_map(|v| v.to_le_bytes()).collect();
                    if let Some(out) = c.relay_mine(&bytes) {
                        let n = (out.len() / 2).max(1);
                        let sum: f64 = out.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f64).map(|v| v * v).sum();
                        heard = Some(((sum / n as f64).sqrt() / 32768.0) as f32);
                    }
                }
            });
            if let Some(h) = heard {
                self.mic_heard = h;
            }
            if self.crypto.is_some() {
                self.mic_heard
            } else {
                raw
            }
        } else {
            0.0
        };
        let gate = 0.004 + store.settings.mic_threshold * 0.04;
        let target_me = ((mic - gate) / 0.12).clamp(0.0, 1.0).powf(0.7);
        let k = if target_me > self.my_level { anim::approach(30.0, dt) } else { anim::approach(8.0, dt) };
        self.my_level += (target_me - self.my_level) * k;
        let me = store.me;
        let my_level = self.my_level;
        let crypto = &mut self.crypto;
        // in a crowd most people listen: only a few of them talk now and then
        let crowd = self.participants.len() > 8;
        for p in self.participants.iter_mut() {
            p.grow.update(dt);
            if p.user == me {
                p.amp = my_level;
            } else if !p.leaving {
                let busy = others_talking > 1;
                let listener = crowd && anim::hash01(p.user ^ 0xc405) >= 0.14;
                let a = if listener { 0.0 } else { p.speech.update(time, dt, busy) };
                // what they say reaches me sealed with their sender key
                p.amp = match crypto.as_mut() {
                    Some(c) => c.relay_from(p.user, &a.to_le_bytes()).and_then(|b| <[u8; 4]>::try_from(b.as_slice()).ok()).map(f32::from_le_bytes).unwrap_or(0.0),
                    None => a,
                };
            } else {
                p.amp *= (-6.0 * dt).exp();
            }
        }
        self.participants.retain(|p| !(p.leaving && p.grow.pos < 0.01 && p.grow.settled()));
    }
}

impl App {
    pub fn join_voice(&mut self, ch: Id) {
        if self.voice.channel == Some(ch) {
            return;
        }
        self.voice.channel = Some(ch);
        self.last_voice = Some(ch);
        self.voice.joined_at = self.time;
        let call = anim::hash64(ch ^ (self.time.to_bits() as u64) << 20);
        self.voice.crypto = crate::e2ee::Call::new(call, self.store.me, &mut |b: &mut [u8]| crate::platform::os_random(b));
        self.voice.crypto_ids.clear();
    }

    pub fn leave_voice(&mut self) {
        if self.voice.channel.is_none() {
            return;
        }
        let was = self.voice.channel.take();
        self.voice.crypto = None;
        if let (Some(c), View::Voice(v)) = (was, self.view) {
            if c == v {
                self.back();
            }
        }
    }

    pub fn voice_view(&mut self, ch: Id) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (x, w) = self.column();
        let (_, h) = self.logical();
        let age = self.time - self.view_changed_at;
        let title = self.store.channel_title(ch);
        let com = self.store.channel(ch).and_then(|c| c.community).and_then(|c| self.store.community(c)).map(|c| c.name.clone()).unwrap_or_default();
        self.ui.label(&title, x, 52.0, Style::new(Font::Light, 30.0 * ts, pal.ink), TextFx::Appear { t: age - 0.1, stagger: 0.02, rise: 8.0 });
        let com_style = Style::new(Font::Regular, 13.0 * ts, pal.dim);
        self.ui.label(&com, x, 96.0 * ts, com_style, TextFx::Appear { t: age - 0.25, stagger: 0.01, rise: 4.0 });
        // In a call: whether it is end to end encrypted, and the code everyone in it
        // should see alike (it changes, and reveals again, with every new epoch).
        if self.voice.channel == Some(ch) {
            let lx = x + self.ui.measure(&com, com_style) + if com.is_empty() { 0.0 } else { 22.0 };
            let ly = 96.0 * ts;
            let ws = Style::new(Font::Regular, 12.5 * ts, pal.soft);
            match self.voice.crypto.as_ref().map(|c| (c.code.clone(), c.epoch)) {
                Some((code, epoch)) => {
                    let ia = anim::smoothstep(0.2, 0.45, age);
                    self.ui.icon(Icon::Lock, lx + 5.0, ly + 8.5 * ts, 10.0, ui::with_alpha(pal.soft, ia));
                    let word = "encrypted";
                    self.ui.label(word, lx + 17.0, ly, ws, TextFx::Words { t: age - 0.3, stagger: 0.04 });
                    let tw = self.ui.measure(word, ws);
                    let ca = self.ui.age(ui::id2(ui::id("e2ee-code"), epoch as u64)).min(age - 0.4);
                    self.ui.label(&code, lx + 17.0 + tw + 12.0, ly, Style::new(Font::Regular, 12.5 * ts, pal.dim), TextFx::Words { t: ca, stagger: 0.05 });
                    if ca < 0.8 {
                        self.ui.wants_frame = true;
                    }
                }
                None => {
                    self.ui.label("not encrypted", lx, ly, ws, TextFx::Words { t: age - 0.3, stagger: 0.04 });
                }
            }
        }
        if self.voice.channel != Some(ch) {
            // Not connected: offer to join.
            if self.text_button("voice-join", "join this room", x, 150.0) {
                self.join_voice(ch);
            }
            let others = self.sim.voice_users(ch);
            // a crowd flows into columns (and says how many more there are)
            let per_col = (((h - 260.0) / 28.0).floor() as usize).max(4);
            let col_w = 150.0;
            let cols = ((w / col_w).floor() as usize).max(1);
            let fits = per_col * cols;
            let total = others.len();
            for (i, u) in others.into_iter().enumerate() {
                if i + 1 == fits && total > fits {
                    let more = format!("and {} more", total - i);
                    self.ui.label(&more, x + (i / per_col) as f32 * col_w + 26.0, 200.0 + (i % per_col) as f32 * 28.0, Style::new(Font::Italic, 13.0 * ts, pal.dim), TextFx::None);
                    break;
                }
                let (cx, yy) = (x + (i / per_col) as f32 * col_w, 200.0 + (i % per_col) as f32 * 28.0);
                let name = self.store.user(u).name.clone();
                self.avatar(u, cx + 9.0, yy + 8.0, 8.0, 0.9, false);
                self.ui.label(&name, cx + 26.0, yy, Style::new(Font::Regular, 13.0 * ts, pal.text), TextFx::None);
            }
            return;
        }
        // ---- the stage (screen sharing), above everyone
        let motion = self.motion();
        let stage_top = 128.0 * ts;
        let stage_h = self.stage_in_room(x, stage_top, w, (h - stage_top - 290.0).max(160.0));
        let staged = self.sharing();

        // ---- people: a roomy grid, or one quiet row under the stage
        let parts: Vec<(Id, f32, f32, bool)> = self.voice.participants.iter().map(|p| (p.user, p.amp, p.grow.pos, p.leaving)).collect();
        let n = parts.len().max(1);
        // a crowd: smaller circles, as many to a row as fit
        let crowd = n > 8;
        let (cols, row_h, big_r) = if crowd { (((w / 78.0).floor() as usize).clamp(4, 14).min(n), 78.0, 14.0) } else { (n.min(4), 150.0, 26.0) };
        let cell = (w / cols as f32).min(if crowd { 90.0 } else { 170.0 });
        let top = if crowd { 190.0 } else { (h * 0.33).max(170.0) };
        let row_y = stage_top + stage_h + 36.0;
        let mut row_x = x + 12.0;
        let dt = self.ui.dt;
        let mut spots: Vec<(f32, f32, f32)> = Vec::with_capacity(parts.len());
        for (i, &(u, _, _, _)) in parts.iter().enumerate() {
            let name_w = {
                let name = if u == self.store.me { self.store.me().name.clone() } else { self.store.user(u).name.clone() };
                self.ui.measure(&name, Style::new(Font::Regular, 12.5 * ts, pal.text))
            };
            let target = if staged {
                let t = (row_x, row_y, 12.0);
                row_x += 12.0 * 2.0 + 10.0 + name_w + 22.0;
                t
            } else {
                (x + cell * (i % cols) as f32 + cell * 0.5, top + (i / cols) as f32 * row_h, big_r)
            };
            let sp = self.voice_spots.entry(u).or_insert_with(|| [Spring::new(target.0, anim::BLOOM), Spring::new(target.1, anim::BLOOM), Spring::new(target.2, anim::BLOOM)]);
            for (s, v) in sp.iter_mut().zip([target.0, target.1, target.2]) {
                s.set(v);
                s.update(dt);
                if motion <= 0.0 {
                    s.snap(v);
                }
            }
            spots.push((sp[0].pos, sp[1].pos, sp[2].pos));
        }
        self.voice_spots.retain(|u, _| parts.iter().any(|p| p.0 == *u));
        let joined_age = self.time - self.voice.joined_at;
        for (i, (u, amp, grow, leaving)) in parts.into_iter().enumerate() {
            let (cx, cy, rr) = spots[i];
            // 0 in the roomy grid, 1 in the row under the stage
            let rowness = if crowd && !staged { 0.0 } else { ((26.0 - rr) / 14.0).clamp(0.0, 1.0) };
            let g = grow.clamp(0.0, 1.2);
            let a = if leaving { g } else { 1.0 };
            let me = u == self.store.me;
            let r = rr * (0.6 + 0.4 * g.min(1.0));
            // joining: one ripple out of my own circle
            if me && motion > 0.0 && joined_age < 0.9 {
                let k = anim::ease_out_cubic(joined_age / 0.9);
                self.ui.ring(cx, cy, r + 4.0 + 46.0 * k, 1.0, ui::with_alpha(pal.ink, 0.5 * (1.0 - k)));
            }
            // speaking: a dotted ring that breathes with the voice
            if amp > 0.05 {
                let ring = r + 4.0 + rr * 0.08 + amp * rr * 0.36;
                let dots = if rowness > 0.5 { 16 } else { 28 };
                for k in 0..dots {
                    let ang = k as f32 / dots as f32 * std::f32::consts::TAU + self.time * 0.6;
                    let wob = (self.time * 9.0 + k as f32).sin() * amp * 1.5;
                    self.ui.circle(cx + ang.cos() * (ring + wob), cy + ang.sin() * (ring + wob), 0.8 + amp * 0.6, ui::with_alpha(pal.particle, a * (0.35 + 0.65 * amp)));
                }
            }
            self.avatar(u, cx, cy, r, a * (0.75 + 0.25 * amp), false);
            let name = if me { self.store.me().name.clone() } else { self.store.user(u).name.clone() };
            // the name sits under the circle in the grid and beside it in the row
            let grid_a = a * (1.0 - rowness);
            if grid_a > 0.01 {
                let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, amp), grid_a));
                let tw = self.ui.measure(&name, st);
                self.ui.label(&name, cx - tw * 0.5, cy + r + 14.0, st, TextFx::Appear { t: age - 0.2 - i as f32 * 0.06, stagger: 0.02, rise: 5.0 });
            }
            if rowness > 0.01 {
                let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, amp), a * rowness));
                self.ui.label(&name, cx + r + 10.0, cy - 8.0 * ts, st, TextFx::None);
            }
            if me && grid_a > 0.01 {
                let state = if self.voice.deafened {
                    "deafened"
                } else if self.voice.muted {
                    "muted"
                } else if self.store.settings.push_to_talk && !self.voice.ptt_down {
                    "push to talk"
                } else if !self.voice.mic_ok {
                    "no microphone"
                } else {
                    "mic on"
                };
                let st2 = Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, grid_a));
                let sw = self.ui.measure(state, st2);
                let icon = if self.voice.muted || self.voice.deafened { Icon::MicOff } else { Icon::Mic };
                self.ui.icon(icon, cx - sw * 0.5 - 8.0, cy + r + 41.0 * ts, 10.0, ui::with_alpha(pal.dim, grid_a));
                self.ui.label(state, cx - sw * 0.5 + 2.0, cy + r + 34.0 * ts, st2, TextFx::None);
            }
        }

        // ---- controls: under the people, wherever they are
        let rows = (n + cols - 1) / cols;
        let ctl_target = if staged { row_y + 62.0 } else { top + rows as f32 * row_h + 10.0 };
        if self.voice_ctl_y.pos == 0.0 {
            self.voice_ctl_y.snap(ctl_target);
        }
        self.voice_ctl_y.set(ctl_target);
        self.voice_ctl_y.update(dt);
        if motion <= 0.0 {
            self.voice_ctl_y.snap(ctl_target);
        }
        let by = self.voice_ctl_y.pos;
        let muted = self.voice.muted || self.voice.deafened;
        let sharing = self.sharing();
        // files dropped on the room while in it: music for everyone here
        if !self.ui.input.dropped.is_empty() {
            for p in self.ui.input.dropped.drain(..).take(1) {
                self.echo.dropped.push((ch, p));
            }
        }
        let my_music = self.echo.playing.as_ref().map_or(false, |p| p.ch == ch && p.host == self.store.me);
        let items: [(Icon, &str, &str); 5] = [
            (if muted { Icon::MicOff } else { Icon::Mic }, "mic", if muted { "unmute" } else { "mute" }),
            (if self.voice.deafened { Icon::HeadphonesOff } else { Icon::Headphones }, "deafen", if self.voice.deafened { "undeafen" } else { "deafen" }),
            (if sharing { Icon::ScreenOff } else { Icon::Screen }, "share", if sharing { "stop sharing" } else { "share screen" }),
            (if my_music { Icon::Close } else { Icon::Play }, "music", if my_music { "stop music" } else { "play music" }),
            (Icon::Leave, "leave", "leave"),
        ];
        let mut bx = x + 20.0;
        for (k, (icon, key, label)) in items.into_iter().enumerate() {
            let rect = Rect::new(bx - 22.0, by - 22.0, 64.0, 66.0);
            let resp = self.ui.interact(ui::id(&format!("vbig-{key}")), rect, CursorIcon::Hand);
            let pulse = self.voice.pulse(key, self.time);
            let sc = resp.scale() * (1.0 - 0.2 * pulse);
            let age2 = age - 0.35 - k as f32 * 0.07;
            let appear = if motion > 0.0 { anim::spring_step(age2, 18.0, 0.5) } else { 1.0 };
            let on = (key == "mic" && muted) || (key == "share" && sharing);
            let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, resp.hover_t.max(if on { 1.0 } else { 0.0 })), appear.clamp(0.0, 1.0));
            self.ui.ring(bx + 10.0, by, 18.0 * sc * appear.max(0.01), 1.0, ui::with_alpha(col, if on { 0.9 } else { 0.5 }));
            self.ui.icon(icon, bx + 10.0, by, 15.0 * sc, col);
            let st = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, appear.clamp(0.0, 1.0)));
            let tw = self.ui.measure(label, st);
            self.ui.label(label, bx + 10.0 - tw * 0.5, by + 26.0, st, TextFx::None);
            if resp.clicked {
                match key {
                    "mic" => {
                        self.voice.toggle_mute(self.time);
                        self.breeze_here();
                    }
                    "deafen" => {
                        self.voice.toggle_deafen(self.time);
                        self.breeze_here();
                    }
                    "share" => self.share_button(Rect::new(bx - 8.0, by - 18.0, 36.0, 36.0)),
                    "music" => {
                        if my_music {
                            self.echo.playing = None;
                        } else {
                            self.echo.want_pick = Some(ch);
                        }
                    }
                    _ => self.leave_voice(),
                }
            }
            bx += 84.0;
        }
        self.ui.wants_frame = true;
    }

    /// Tiny identity markers above each participant's flowers in the landscape.
    pub fn voice_landscape_labels(&mut self) {
        if self.voice.channel.is_none() && self.voice.participants.is_empty() {
            return;
        }
        // a conversation's composer sits right where these names would be
        if matches!(self.view, View::Channel(_)) || self.share_focused() {
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let (_, h) = self.logical();
        let fade = 1.0 - self.dive();
        if fade <= 0.01 {
            return;
        }
        let parts: Vec<(Id, usize, f32, f32)> = self.voice.participants.iter().map(|p| (p.user, p.slot, p.amp, p.grow.pos)).collect();
        // a crowd: only the names of whoever is speaking (and yours) stand in the grass
        let crowd = parts.len() > 8;
        let me = self.store.me;
        for (u, slot, amp, grow) in parts {
            if grow < 0.35 || slot >= 16 || (crowd && amp < 0.15 && u != me) {
                continue;
            }
            let x = self.grass.slot_x[slot];
            // the names stand with their flowers, wherever the ground is
            let y = self.ground_y() - 112.0 * grow.min(1.0) - 4.0;
            if y - 14.0 > h {
                continue;
            }
            let name = if u == self.store.me { self.store.me().name.clone() } else { self.store.user(u).name.clone() };
            let a = ((grow - 0.35) / 0.4).clamp(0.0, 1.0) * fade;
            let st = Style::new(Font::Regular, 10.5 * ts, ui::with_alpha(ui::mix(pal.dim, pal.ink, amp), a));
            let tw = self.ui.measure(&name, st);
            self.ui.label(&name, x - tw * 0.5, y - 14.0, st, TextFx::None);
            self.ui.line(x, y + 1.0, x, y + 7.0, 0.8, ui::with_alpha(pal.dim, a * 0.7));
        }
    }
}
