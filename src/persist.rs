//! Saving and loading the store as JSON in the user's data folder. Writes happen on a
//! background thread (atomic replace) so the UI never stalls.

use crate::json::{self, b, id, ids, n, obj, s, J};
use crate::model::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("YUI_DATA_DIR") {
        return PathBuf::from(d);
    }
    #[cfg(windows)]
    {
        if let Ok(a) = std::env::var("APPDATA") {
            return PathBuf::from(a).join("Yui");
        }
    }
    if let Ok(x) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(x).join("yui");
    }
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join(".local").join("share").join("yui");
    }
    PathBuf::from("yui-data")
}

fn hex(v: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(v.len() * 2);
    for &x in v {
        s.push(D[(x >> 4) as usize] as char);
        s.push(D[(x & 15) as usize] as char);
    }
    s
}

fn unhex(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let val = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(b.len() / 2);
    for pair in b.chunks_exact(2) {
        match (val(pair[0]), val(pair[1])) {
            (Some(h), Some(l)) => out.push(h << 4 | l),
            _ => return Vec::new(),
        }
    }
    out
}

fn settings_to(st: &Settings) -> J {
    obj(vec![
        ("reduced_motion", b(st.reduced_motion)),
        ("motion", n(st.motion)),
        ("particle_density", n(st.particle_density)),
        ("grass_density", n(st.grass_density)),
        ("text_scale", n(st.text_scale)),
        ("contrast", n(st.contrast)),
        ("texture", b(st.texture)),
        ("stars", b(st.stars)),
        ("frame", b(st.frame)),
        ("sounds", b(st.sounds)),
        ("demo_activity", b(st.demo_activity)),
        ("notify", n(st.notify as u8)),
        ("mic_threshold", n(st.mic_threshold)),
        ("push_to_talk", b(st.push_to_talk)),
        ("noise_suppression", b(st.noise_suppression)),
        ("echo_cancellation", b(st.echo_cancellation)),
        ("dm_from", n(st.dm_from as u8)),
        ("friend_requests", b(st.friend_requests)),
        ("show_presence", b(st.show_presence)),
        ("low_power", b(st.low_power)),
        ("show_fps", b(st.show_fps)),
        ("compact", b(st.compact)),
        ("image_previews", n(st.image_previews)),
        ("onboarded", b(st.onboarded)),
        ("global_keys", b(st.global_keys)),
        ("bind_mouth", n(st.bind_mouth)),
        ("bind_ears", n(st.bind_ears)),
        ("binds", binds_to(&st.binds)),
        ("show_activity", b(st.show_activity)),
        ("gif_links", b(st.gif_links)),
        ("giphy_key", s(&st.giphy_key)),
        ("user_volume", J::Arr(st.user_volume.iter().map(|(u, v)| J::Arr(vec![s(&u.to_string()), n(*v as f64)])).collect())),
        ("user_muted", J::Arr(st.user_muted.iter().map(|u| s(&u.to_string())).collect())),
        ("input_device", s(&st.input_device)),
        ("output_device", s(&st.output_device)),
        ("share_window", b(st.share_window)),
        ("volume", n(st.volume as f64)),
        ("lucid_channels", J::Arr(st.lucid_channels.iter().map(|u| s(&u.to_string())).collect())),
        ("share_lucid", b(st.share_lucid)),
        ("focus_mode", b(st.focus_mode)),
        ("auto_still", b(st.auto_still)),
        ("vector_mode", b(st.vector_mode)),
        ("auto_vector", b(st.auto_vector)),
        ("familiar_texture", n(st.familiar_texture)),
        ("star_shape", n(st.star_shape)),
        ("music_volume", n(st.music_volume as f64)),
        ("hud", b(st.hud)),
    ])
}

/// Binds as { "mute": ["ctrl+shift+m", "ctrl+alt+shift+f13"], ... } ("" for none).
fn binds_to(binds: &[crate::binds::Bind]) -> J {
    let text = |c: Option<crate::binds::Chord>| s(&c.map(|c| c.to_text()).unwrap_or_default());
    J::Obj(
        crate::binds::ACTIONS
            .iter()
            .map(|info| {
                let b = crate::binds::get(binds, info.action);
                (info.id.to_string(), J::Arr(vec![text(b.here), text(b.anywhere)]))
            })
            .collect(),
    )
}

/// Missing actions (new in this version) keep their defaults.
fn binds_from(j: &J) -> Vec<crate::binds::Bind> {
    let mut out = crate::binds::defaults();
    for b in out.iter_mut() {
        let id = crate::binds::info_of(b.action).id;
        let v = j.get(id).arr();
        if v.len() == 2 {
            b.here = crate::binds::Chord::parse(v[0].str());
            b.anywhere = crate::binds::Chord::parse(v[1].str()).filter(|c| c.global_ok());
        }
    }
    out
}

pub fn settings_from(j: &J) -> Settings {
    let d = Settings::default();
    Settings {
        reduced_motion: j.get("reduced_motion").bool(d.reduced_motion),
        motion: j.get("motion").f32(d.motion),
        particle_density: j.get("particle_density").f32(d.particle_density),
        grass_density: j.get("grass_density").f32(d.grass_density),
        text_scale: j.get("text_scale").f32(d.text_scale),
        contrast: j.get("contrast").f32(d.contrast),
        texture: j.get("texture").bool(d.texture),
        stars: j.get("stars").bool(d.stars),
        frame: j.get("frame").bool(d.frame),
        sounds: j.get("sounds").bool(d.sounds),
        demo_activity: j.get("demo_activity").bool(d.demo_activity),
        notify: match j.get("notify").u64() {
            0 => Notify::All,
            2 => Notify::Nothing,
            _ => Notify::Mentions,
        },
        mic_threshold: j.get("mic_threshold").f32(d.mic_threshold),
        push_to_talk: j.get("push_to_talk").bool(d.push_to_talk),
        noise_suppression: j.get("noise_suppression").bool(d.noise_suppression),
        echo_cancellation: j.get("echo_cancellation").bool(d.echo_cancellation),
        dm_from: match j.get("dm_from").u64() {
            1 => Privacy::Friends,
            2 => Privacy::Nobody,
            _ => Privacy::Everyone,
        },
        friend_requests: j.get("friend_requests").bool(d.friend_requests),
        show_presence: j.get("show_presence").bool(d.show_presence),
        low_power: j.get("low_power").bool(d.low_power),
        show_fps: j.get("show_fps").bool(d.show_fps),
        compact: j.get("compact").bool(d.compact),
        image_previews: j.get("image_previews").u64() as u8,
        // Files written before the introduction existed belong to people who are already in.
        onboarded: j.get("onboarded").bool(true),
        global_keys: j.get("global_keys").bool(d.global_keys),
        bind_mouth: (j.get("bind_mouth").f(d.bind_mouth as f64).clamp(0.0, 4.0)) as u8,
        bind_ears: (j.get("bind_ears").f(d.bind_ears as f64).clamp(0.0, 4.0)) as u8,
        binds: binds_from(j.get("binds")),
        show_activity: j.get("show_activity").bool(d.show_activity),
        gif_links: j.get("gif_links").bool(d.gif_links),
        giphy_key: j.get("giphy_key").str().chars().filter(|c| c.is_ascii_alphanumeric()).take(64).collect(),
        user_volume: j
            .get("user_volume")
            .arr()
            .iter()
            .filter_map(|x| {
                let v = x.arr();
                let u: Id = v.first()?.str().parse().ok()?;
                Some((u, v.get(1)?.f(1.0).clamp(0.0, 2.0) as f32))
            })
            .take(500)
            .collect(),
        user_muted: j.get("user_muted").arr().iter().filter_map(|x| x.str().parse().ok()).take(500).collect(),
        input_device: j.get("input_device").str().chars().take(64).collect(),
        output_device: j.get("output_device").str().chars().take(64).collect(),
        share_window: j.get("share_window").bool(d.share_window),
        volume: j.get("volume").f(d.volume as f64).clamp(0.0, 1.0) as f32,
        lucid_channels: j.get("lucid_channels").arr().iter().filter_map(|x| x.str().parse().ok()).take(500).collect(),
        share_lucid: j.get("share_lucid").bool(d.share_lucid),
        focus_mode: j.get("focus_mode").bool(d.focus_mode),
        auto_still: j.get("auto_still").bool(d.auto_still),
        vector_mode: j.get("vector_mode").bool(d.vector_mode),
        auto_vector: j.get("auto_vector").bool(d.auto_vector),
        familiar_texture: (j.get("familiar_texture").u64().min(2)) as u8,
        star_shape: (j.get("star_shape").u64().min(3)) as u8,
        music_volume: j.get("music_volume").f(d.music_volume as f64).clamp(0.0, 1.0) as f32,
        hud: j.get("hud").bool(d.hud),
    }
}

fn message_to(m: &Message) -> J {
    let mut v = vec![("id", id(m.id)), ("a", id(m.author)), ("t", n(m.ts as f64)), ("x", s(&m.text))];
    if m.edited {
        v.push(("e", b(true)));
    }
    if let Some(r) = m.reply_to {
        v.push(("r", id(r)));
    }
    if m.pinned {
        v.push(("p", b(true)));
    }
    if !m.reactions.is_empty() {
        v.push(("re", J::Arr(m.reactions.iter().map(|r| obj(vec![("k", n(r.kind)), ("u", ids(&r.users))])).collect())));
    }
    if !m.attachments.is_empty() {
        v.push((
            "at",
            J::Arr(
                m.attachments.iter().map(|a| obj(vec![("n", s(&a.name)), ("p", s(&a.path)), ("s", n(a.size as f64)), ("w", n(a.w)), ("h", n(a.h)), ("i", b(a.image)), ("o", b(a.opened))])).collect(),
            ),
        ));
    }
    if m.state == SendState::Failed {
        v.push(("f", b(true)));
    }
    if let Some(r) = m.thread_root {
        v.push(("th", id(r)));
    }
    if let Some((qc, qm)) = m.quote {
        v.push(("q", ids(&[qc, qm])));
    }
    if m.expires_at > 0 {
        v.push(("xp", n(m.expires_at as f64)));
    }
    if !m.extra.is_empty() {
        v.push(("xx", s(&m.extra)));
    }
    obj(v)
}

fn message_from(j: &J) -> Message {
    Message {
        id: j.get("id").u64(),
        author: j.get("a").u64(),
        ts: j.get("t").i64(),
        text: j.get("x").string(),
        edited: j.get("e").bool(false),
        reply_to: match j.get("r") {
            J::Num(v) => Some(*v as u64),
            _ => None,
        },
        reactions: j.get("re").arr().iter().map(|r| Reaction { kind: r.get("k").u64() as u8, users: r.get("u").ids() }).collect(),
        attachments: j
            .get("at")
            .arr()
            .iter()
            .map(|a| Attachment {
                name: a.get("n").string(),
                path: a.get("p").string(),
                size: a.get("s").u64(),
                w: a.get("w").u64() as u32,
                h: a.get("h").u64() as u32,
                image: a.get("i").bool(false),
                opened: a.get("o").bool(true),
            })
            .collect(),
        pinned: j.get("p").bool(false),
        state: if j.get("f").bool(false) { SendState::Failed } else { SendState::Sent },
        thread_root: match j.get("th") {
            J::Num(v) => Some(*v as u64),
            _ => None,
        },
        quote: match j.get("q").ids().as_slice() {
            [c, m] => Some((*c, *m)),
            _ => None,
        },
        expires_at: j.get("xp").i64(),
        extra: j.get("xx").str().chars().take(200).collect(),
    }
}

pub fn store_to(st: &Store) -> J {
    obj(vec![
        ("version", n(1)),
        ("me", id(st.me)),
        ("next_id", id(st.next_id)),
        (
            "users",
            J::Arr(
                st.users
                    .iter()
                    .map(|u| {
                        obj(vec![
                            ("id", id(u.id)),
                            ("username", s(&u.username)),
                            ("name", s(&u.name)),
                            ("pronouns", s(&u.pronouns)),
                            ("bio", s(&u.bio)),
                            ("status", s(&u.status)),
                            ("presence", n(u.presence.code())),
                            ("friend", b(u.friend)),
                            ("blocked", b(u.blocked)),
                            ("request_in", b(u.request_in)),
                            ("request_out", b(u.request_out)),
                            ("since", n(u.since as f64)),
                            ("avatar", s(&hex(&u.avatar))),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "communities",
            J::Arr(
                st.communities
                    .iter()
                    .map(|c| {
                        obj(vec![
                            ("id", id(c.id)),
                            ("name", s(&c.name)),
                            ("description", s(&c.description)),
                            ("members", ids(&c.members)),
                            ("categories", J::Arr(c.categories.iter().map(|cat| obj(vec![("name", s(&cat.name)), ("channels", ids(&cat.channels))])).collect())),
                            ("roles", J::Arr(c.roles.iter().map(|r| obj(vec![("name", s(&r.name)), ("members", ids(&r.members))])).collect())),
                            ("muted", b(c.muted)),
                            ("last_visit", n(c.last_visit as f64)),
                            ("rules", J::Arr(c.rules.iter().map(|r| s(r)).collect())),
                            ("agreed", b(c.agreed)),
                            ("spirits", n(c.spirits as f64)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "channels",
            J::Arr(
                st.channels
                    .iter()
                    .map(|c| {
                        obj(vec![
                            ("id", id(c.id)),
                            ("community", c.community.map(id).unwrap_or(J::Null)),
                            ("name", s(&c.name)),
                            ("topic", s(&c.topic)),
                            ("kind", n(c.kind.code())),
                            ("last_read", id(c.last_read)),
                            ("members", ids(&c.members)),
                            ("muted", b(c.muted)),
                            ("disappear", n(c.disappear)),
                            ("thread_read", J::Arr(c.thread_read.iter().map(|t| ids(&[t.0, t.1])).collect())),
                            ("messages", J::Arr(c.messages.iter().map(message_to).collect())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("saved", J::Arr(st.saved.iter().map(|x| obj(vec![("c", id(x.channel)), ("m", id(x.message)), ("t", n(x.ts as f64))])).collect())),
        (
            "activity",
            J::Arr(
                st.activity
                    .iter()
                    .map(|a| obj(vec![("id", id(a.id)), ("t", n(a.ts as f64)), ("k", n(a.kind.code())), ("c", id(a.channel)), ("m", id(a.message)), ("u", id(a.user)), ("r", b(a.read))]))
                    .collect(),
            ),
        ),
        ("drafts", J::Arr(st.drafts.iter().map(|(c, t)| obj(vec![("c", id(*c)), ("t", s(t))])).collect())),
        ("hidden", J::Arr(st.hidden.iter().map(|h| ids(&[h.0, h.1])).collect())),
        ("settings", settings_to(&st.settings)),
        ("extra", extra_to(&st.extra)),
    ])
}

fn extra_to(e: &Extra) -> J {
    obj(vec![
        (
            "places",
            J::Arr(
                e.places
                    .iter()
                    .map(|p| {
                        obj(vec![
                            ("c", id(p.community)),
                            ("emoji", J::Arr(p.emoji.iter().map(|(a, b)| J::Arr(vec![s(a), s(b)])).collect())),
                            ("emblems", J::Arr(p.emblems.iter().map(|(r, e, o)| obj(vec![("r", s(r)), ("e", n(*e)), ("o", b(*o))])).collect())),
                            ("banned", J::Arr(p.banned.iter().map(|w| s(w)).collect())),
                            ("audit", J::Arr(p.audit.iter().map(|a| obj(vec![("t", n(a.ts as f64)), ("a", id(a.actor)), ("u", id(a.target)), ("w", s(&a.what))])).collect())),
                            ("weaves", J::Arr(p.weaves.iter().map(|w| obj(vec![("tr", n(w.trigger)), ("wd", s(&w.words)), ("ac", n(w.action)), ("tx", s(&w.text)), ("ch", id(w.channel))])).collect())),
                            ("fox", id(p.fox.unwrap_or(0))),
                            ("jelly", b(p.jelly)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("personas", J::Arr(e.personas.iter().map(|p| obj(vec![("n", s(&p.name)), ("s", n(p.shape))])).collect())),
        ("persona", n(e.persona.map_or(-1.0, |i| i as f64))),
        ("fossils", J::Arr(e.fossils.iter().map(|f| obj(vec![("n", s(&f.name)), ("f", s(&f.file)), ("t", n(f.ts as f64))])).collect())),
        ("stickers", J::Arr(e.stickers.iter().map(|k| obj(vec![("n", s(&k.name)), ("o", id(k.origin)), ("f", s(&k.file)), ("a", b(k.animated))])).collect())),
    ])
}

fn extra_from(j: &J) -> Extra {
    let short = |v: &J, n: usize| -> String { v.str().chars().take(n).collect() };
    let places = j
        .get("places")
        .arr()
        .iter()
        .take(64)
        .map(|p| PlaceExtra {
            community: p.get("c").u64(),
            emoji: p
                .get("emoji")
                .arr()
                .iter()
                .take(200)
                .filter_map(|e| match e.arr() {
                    [a, b] => Some((short(a, 32), short(b, 400))),
                    _ => None,
                })
                .filter(|(a, _)| !a.is_empty())
                .collect(),
            emblems: p.get("emblems").arr().iter().take(64).map(|e| (short(e.get("r"), 40), e.get("e").u64().min(16) as u8, e.get("o").bool(false))).collect(),
            banned: p.get("banned").arr().iter().take(200).map(|w| short(w, 40)).filter(|w| !w.is_empty()).collect(),
            audit: p.get("audit").arr().iter().rev().take(500).rev().map(|a| Audit { ts: a.get("t").i64(), actor: a.get("a").u64(), target: a.get("u").u64(), what: short(a.get("w"), 80) }).collect(),
            weaves: p
                .get("weaves")
                .arr()
                .iter()
                .take(64)
                .map(|w| Weave {
                    trigger: w.get("tr").u64().min(3) as u8,
                    words: short(w.get("wd"), 80),
                    action: w.get("ac").u64().min(3) as u8,
                    text: short(w.get("tx"), 300),
                    channel: w.get("ch").u64(),
                })
                .collect(),
            fox: Some(p.get("fox").u64()).filter(|c| *c != 0),
            jelly: p.get("jelly").bool(false),
        })
        .collect();
    let personas: Vec<Persona> =
        j.get("personas").arr().iter().take(16).map(|p| Persona { name: short(p.get("n"), 40), shape: p.get("s").u64().min(2) as u8 }).filter(|p| !p.name.is_empty()).collect();
    let persona = match j.get("persona") {
        J::Num(v) if *v >= 0.0 && (*v as usize) < personas.len() => Some(*v as usize),
        _ => None,
    };
    let fossils = j
        .get("fossils")
        .arr()
        .iter()
        .take(64)
        .map(|f| Fossil { name: short(f.get("n"), 80), file: short(f.get("f"), 120), ts: f.get("t").i64() })
        .filter(|f| crate::app::fossil_file_ok(&f.file))
        .collect();
    let stickers = j
        .get("stickers")
        .arr()
        .iter()
        .take(crate::app::VINE_BUDS)
        .map(|k| Sticker { name: short(k.get("n"), 32), origin: k.get("o").u64(), file: short(k.get("f"), 80), animated: k.get("a").bool(false) })
        .filter(|k| crate::app::sticker_file_ok(&k.file))
        .collect();
    Extra { places, personas, persona, fossils, stickers }
}

pub fn store_from(j: &J) -> Option<Store> {
    if j.get("version").u64() != 1 {
        return None;
    }
    let users = j
        .get("users")
        .arr()
        .iter()
        .map(|u| User {
            id: u.get("id").u64(),
            username: u.get("username").string(),
            name: u.get("name").string(),
            pronouns: u.get("pronouns").string(),
            bio: u.get("bio").string(),
            status: u.get("status").string(),
            presence: Presence::from_code(u.get("presence").u64() as u8),
            friend: u.get("friend").bool(false),
            blocked: u.get("blocked").bool(false),
            request_in: u.get("request_in").bool(false),
            request_out: u.get("request_out").bool(false),
            since: u.get("since").i64(),
            avatar: {
                let v = unhex(&u.get("avatar").string());
                if v.len() == (AVATAR_SIDE * AVATAR_SIDE) as usize {
                    v
                } else {
                    Vec::new()
                }
            },
        })
        .collect();
    let communities = j
        .get("communities")
        .arr()
        .iter()
        .map(|c| Community {
            id: c.get("id").u64(),
            name: c.get("name").string(),
            description: c.get("description").string(),
            members: c.get("members").ids(),
            categories: c.get("categories").arr().iter().map(|cat| Category { name: cat.get("name").string(), channels: cat.get("channels").ids() }).collect(),
            roles: c.get("roles").arr().iter().map(|r| Role { name: r.get("name").string(), members: r.get("members").ids() }).collect(),
            muted: c.get("muted").bool(false),
            // communities from before visits were kept count as visited now
            last_visit: match c.get("last_visit").i64() {
                0 => crate::model::now(),
                v => v,
            },
            rules: c.get("rules").arr().iter().map(|r| r.string()).filter(|r| !r.is_empty()).take(12).collect(),
            agreed: c.get("agreed").bool(true),
            spirits: c.get("spirits").f(0.0).clamp(0.0, 3.0) as u8,
        })
        .collect();
    let channels = j
        .get("channels")
        .arr()
        .iter()
        .map(|c| Channel {
            id: c.get("id").u64(),
            community: match c.get("community") {
                J::Num(v) => Some(*v as u64),
                _ => None,
            },
            name: c.get("name").string(),
            topic: c.get("topic").string(),
            kind: ChannelKind::from_code(c.get("kind").u64() as u8),
            last_read: c.get("last_read").u64(),
            members: c.get("members").ids(),
            muted: c.get("muted").bool(false),
            disappear: c.get("disappear").u64().min(u32::MAX as u64) as u32,
            thread_read: c
                .get("thread_read")
                .arr()
                .iter()
                .filter_map(|t| match t.ids().as_slice() {
                    [r, m] => Some((*r, *m)),
                    _ => None,
                })
                .collect(),
            messages: c.get("messages").arr().iter().map(message_from).collect(),
        })
        .collect();
    Some(Store {
        me: j.get("me").u64(),
        next_id: j.get("next_id").u64(),
        users,
        communities,
        channels,
        saved: j.get("saved").arr().iter().map(|x| SavedItem { channel: x.get("c").u64(), message: x.get("m").u64(), ts: x.get("t").i64() }).collect(),
        activity: j
            .get("activity")
            .arr()
            .iter()
            .map(|a| Activity {
                id: a.get("id").u64(),
                ts: a.get("t").i64(),
                kind: ActivityKind::from_code(a.get("k").u64() as u8),
                channel: a.get("c").u64(),
                message: a.get("m").u64(),
                user: a.get("u").u64(),
                read: a.get("r").bool(false),
            })
            .collect(),
        drafts: j.get("drafts").arr().iter().map(|d| (d.get("c").u64(), d.get("t").string())).collect(),
        hidden: j
            .get("hidden")
            .arr()
            .iter()
            .filter_map(|h| match h.ids().as_slice() {
                [c, m] => Some((*c, *m)),
                _ => None,
            })
            .collect(),
        settings: settings_from(j.get("settings")),
        extra: extra_from(j.get("extra")),
        version: 1,
        dirty: false,
    })
}

/// The world saved before there were accounts.
pub const LEGACY: &str = "yui.json";

/// Load a world (a file in the data folder).
pub fn load_world(file: &str) -> Option<Store> {
    let path = data_dir().join(file);
    let bytes = std::fs::read(&path).ok()?;
    let parsed = std::str::from_utf8(&bytes).ok().and_then(|t| json::parse(t).ok()).and_then(|j| store_from(&j));
    if parsed.is_none() {
        // Keep a copy of a file we could not read instead of overwriting it with a fresh world.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = std::fs::rename(&path, data_dir().join(format!("{}.unreadable-{stamp}.json", file.trim_end_matches(".json"))));
    }
    parsed
}

pub fn load() -> Option<Store> {
    load_world(LEGACY)
}

/// Saves a world in the background. Nothing is written while `file` is empty (nobody
/// signed in: the garden asleep is only something to look at).
pub struct Saver {
    tx: Sender<(String, String)>,
    handle: Option<std::thread::JoinHandle<()>>,
    pub pending_since: Option<f32>,
    pub file: String,
}

fn write_atomic(file: &str, text: &str) {
    if file.is_empty() || file.contains(['/', '\\']) {
        return;
    }
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join(format!("{file}.tmp"));
    let fin = dir.join(file);
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &fin);
    }
}

impl Saver {
    pub fn new(file: &str) -> Saver {
        let (tx, rx) = channel::<(String, String)>();
        let handle = std::thread::spawn(move || {
            while let Ok(mut job) = rx.recv() {
                // Coalesce bursts: only the newest snapshot of a file matters.
                while let Ok(newer) = rx.try_recv() {
                    if newer.0 != job.0 {
                        write_atomic(&job.0, &job.1);
                    }
                    job = newer;
                }
                write_atomic(&job.0, &job.1);
            }
        });
        Saver { tx, handle: Some(handle), pending_since: None, file: file.to_string() }
    }

    pub fn save(&mut self, st: &Store) {
        if !self.file.is_empty() {
            let _ = self.tx.send((self.file.clone(), json::to_string(&store_to(st))));
        }
        self.pending_since = None;
    }

    pub fn flush(&mut self, st: &Store) {
        write_atomic(&self.file, &json::to_string(&store_to(st)));
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        let (tx, _) = channel();
        let old = std::mem::replace(&mut self.tx, tx);
        drop(old);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
