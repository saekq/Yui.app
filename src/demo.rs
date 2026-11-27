//! Demo world for local mode: people, spaces, channels and history, plus a simulator
//! that keeps the place alive (typing, replies, reactions, voice activity). Everything
//! here is fictional and only exists on this computer.

use crate::anim::{fbm, Rng};
use crate::model::*;
use std::path::Path;

struct U(&'static str, &'static str, &'static str, &'static str, &'static str, Presence);

const PEOPLE: &[U] = &[
    U("alex", "alex", "he/him", "building tiny synths that mostly play one note", "soldering", Presence::Online),
    U("mira", "mira", "she/her", "photographs blue hour and very patient cats", "chasing blue hour", Presence::Online),
    U("juno", "juno", "they/them", "always in a voice room with the lights low", "in the late night room", Presence::Online),
    U("sol", "sol", "he/him", "game dev, likes small worlds with big skies", "", Presence::Idle),
    U("kai", "kai", "he/they", "borrow checker whisperer. runs rustaceans", "reviewing pull requests", Presence::Online),
    U("noor", "noor", "she/her", "illustrator, ink and grain", "", Presence::Online),
    U("ren", "ren", "he/him", "night owl, learning rust the hard way", "", Presence::Idle),
    U("ivy", "ivy", "she/her", "plants, sensors and synths", "watering things", Presence::Online),
    U("theo", "theo", "he/him", "backend person. parsers are fun, actually", "", Presence::Dnd),
    U("ash", "ash", "they/them", "makes music out of tiny sounds", "", Presence::Online),
    U("lumi", "lumi", "she/her", "pixel art and soft lighting", "drawing", Presence::Online),
    U("oto", "oto", "he/him", "sound designer for small games", "", Presence::Offline),
    U("vale", "vale", "she/her", "reading in the dark", "", Presence::Offline),
    U("bea", "bea", "she/her", "film photos, slow mornings", "", Presence::Idle),
];

fn me_name() -> String {
    let raw = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "you".into());
    let n: String = raw.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == '.').collect();
    if n.is_empty() || n == "root" {
        "you".into()
    } else {
        n
    }
}

struct Builder {
    st: Store,
    rng: Rng,
}

impl Builder {
    fn uid(&self, name: &str) -> Id {
        if name == "me" {
            return self.st.me;
        }
        self.st.users.iter().find(|u| u.username == name).map(|u| u.id).unwrap_or(self.st.me)
    }

    fn channel(&mut self, community: Option<Id>, name: &str, topic: &str, kind: ChannelKind) -> Id {
        let id = self.st.new_id();
        self.st.channels.push(Channel {
            id,
            community,
            name: name.into(),
            topic: topic.into(),
            kind,
            messages: Vec::new(),
            last_read: 0,
            members: Vec::new(),
            muted: false,
            disappear: 0,
            thread_read: Vec::new(),
        });
        id
    }

    /// Append a conversation ending `end_ago` seconds before now. Lines may start with
    /// "^N|" to reply to the message N lines earlier.
    fn talk(&mut self, ch: Id, end_ago: i64, lines: &[(&str, &str)]) {
        let now = now();
        let n = lines.len() as i64;
        let mut ts = now - end_ago - n * 140;
        let base = self.st.channel(ch).map(|c| c.messages.len()).unwrap_or(0);
        for (i, (who, text)) in lines.iter().enumerate() {
            ts += self.rng.range(20.0, 260.0) as i64;
            let author = self.uid(who);
            let me = self.st.me_name_tag();
            let mut text = text.replace("{me}", &me);
            let mut reply_to = None;
            if let Some(rest) = text.strip_prefix('^') {
                if let Some((k, t)) = rest.split_once('|') {
                    let k: usize = k.parse().unwrap_or(1);
                    let idx = base + i;
                    if idx >= k {
                        reply_to = self.st.channel(ch).and_then(|c| c.messages.get(idx - k)).map(|m| m.id);
                    }
                    text = t.to_string();
                }
            }
            let id = self.st.new_id();
            if let Some(c) = self.st.channel_mut(ch) {
                let mut msg = Message::new(id, author, ts, text);
                msg.reply_to = reply_to;
                c.messages.push(msg);
            }
        }
    }

    /// Replies in the thread of the timeline message `from_end` messages from the end.
    fn thread(&mut self, ch: Id, from_end: usize, lines: &[(&str, &str)]) {
        let Some((root, ts0)) = self.st.channel(ch).and_then(|c| {
            let tl: Vec<&Message> = c.messages.iter().filter(|m| m.thread_root.is_none()).collect();
            tl.len().checked_sub(1 + from_end).map(|i| (tl[i].id, tl[i].ts))
        }) else {
            return;
        };
        let mut ts = ts0;
        for (who, text) in lines {
            ts += self.rng.range(40.0, 400.0) as i64;
            let author = self.uid(who);
            let id = self.st.new_id();
            let me = self.st.me_name_tag();
            let mut msg = Message::new(id, author, ts.min(now() - 30), text.replace("{me}", &me));
            msg.thread_root = Some(root);
            if let Some(c) = self.st.channel_mut(ch) {
                c.messages.push(msg);
            }
        }
    }

    /// Make the message `from_end` quote the one `quoted_from_end` (both counted from the end).
    fn quote(&mut self, ch: Id, from_end: usize, quoted_from_end: usize) {
        if let Some(c) = self.st.channel_mut(ch) {
            let idx: Vec<usize> = c.messages.iter().enumerate().filter(|(_, m)| m.thread_root.is_none()).map(|(i, _)| i).collect();
            let n = idx.len();
            if from_end < n && quoted_from_end < n {
                let qid = c.messages[idx[n - 1 - quoted_from_end]].id;
                let cid = c.id;
                c.messages[idx[n - 1 - from_end]].quote = Some((cid, qid));
            }
        }
    }

    fn react(&mut self, ch: Id, from_end: usize, kind: u8, who: &[&str]) {
        let users: Vec<Id> = who.iter().map(|w| self.uid(w)).collect();
        if let Some(c) = self.st.channel_mut(ch) {
            let n = c.messages.len();
            if from_end < n {
                c.messages[n - 1 - from_end].reactions.push(Reaction { kind, users });
            }
        }
    }

    fn attach(&mut self, ch: Id, from_end: usize, a: Attachment) {
        if let Some(c) = self.st.channel_mut(ch) {
            let n = c.messages.len();
            if from_end < n {
                c.messages[n - 1 - from_end].attachments.push(a);
            }
        }
    }
}

impl Store {
    fn me_name_tag(&self) -> String {
        self.users.iter().find(|u| u.id == self.me).map(|u| u.username.clone()).unwrap_or_default()
    }
}

pub fn build(media_dir: &Path) -> Store {
    let mut b = Builder {
        st: Store {
            me: 1,
            users: Vec::new(),
            communities: Vec::new(),
            channels: Vec::new(),
            saved: Vec::new(),
            activity: Vec::new(),
            drafts: Vec::new(),
            settings: Settings::default(),
            hidden: Default::default(),
            next_id: 1,
            version: 1,
            dirty: true,
            extra: Default::default(),
        },
        rng: Rng::new(42),
    };
    let me = me_name();
    b.st.users.push(User {
        id: 1,
        username: me.clone(),
        name: me,
        pronouns: String::new(),
        bio: String::new(),
        status: String::new(),
        presence: Presence::Online,
        friend: false,
        blocked: false,
        request_in: false,
        request_out: false,
        since: now() - 86400 * 400,
        avatar: Vec::new(),
    });
    for p in PEOPLE {
        let id = b.st.new_id();
        let friend = matches!(p.0, "mira" | "juno" | "alex" | "kai" | "lumi" | "ivy");
        b.st.users.push(User {
            id,
            username: p.0.into(),
            name: p.1.into(),
            pronouns: p.2.into(),
            bio: p.3.into(),
            status: p.4.into(),
            presence: p.5,
            friend,
            blocked: false,
            request_in: p.0 == "oto",
            request_out: false,
            since: now() - 86400 * (30 + id as i64 * 17),
            avatar: Vec::new(),
        });
    }
    let images = make_demo_images(media_dir);

    // ---------------------------------------------------------------- rustaceans
    let rust = b.st.new_id();
    let r_ann = b.channel(Some(rust), "announcements", "news from the maintainers", ChannelKind::Announcement);
    let r_gen = b.channel(Some(rust), "general", "anything rust, or anything at all", ChannelKind::Text);
    let r_help = b.channel(Some(rust), "help", "no question is too small", ChannelKind::Text);
    let r_show = b.channel(Some(rust), "showcase", "things you made", ChannelKind::Text);
    let r_dev = b.channel(Some(rust), "development", "the community bot and tools", ChannelKind::Text);
    let r_proj = b.channel(Some(rust), "projects", "weekend builds", ChannelKind::Text);
    let r_voice = b.channel(Some(rust), "pair lounge", "", ChannelKind::Voice);
    b.talk(
        r_ann,
        86400 * 3,
        &[
            ("kai", "**welcome to rustaceans.** be kind, share what you are building, and ask the questions you think are too small. there are no small questions here."),
            ("kai", "we now have a help channel with a pinned guide on asking good questions. please read it before posting a 200 line backtrace :)"),
            ("theo", "office hours this friday at 18:00 in the pair lounge. bring your borrow checker battles."),
        ],
    );
    b.react(r_ann, 0, 1, &["alex", "ren", "ivy", "juno"]);
    b.react(r_ann, 2, 11, &["sol", "ash"]);
    // Older filler first, then the recent conversation.
    let filler = [
        ("sol", "anyone tried the new let chains? finally feels natural"),
        ("theo", "yes, they cleaned up so much of my parser code"),
        ("ren", "is it just me or did compile times get way better this release"),
        ("kai", "parallel frontend is on for more targets now i think"),
        ("juno", "my laptop fan thanks the compiler team personally"),
        ("ivy", "does anyone have a favourite way to profile allocations on windows?"),
        ("kai", "a counting global allocator wrapper gets you surprisingly far. ten lines and you see every alloc per frame"),
        ("ivy", "oh that's clever, trying it now"),
        ("ash", "rust analyzer just guessed the exact thing i was about to type. slightly scary"),
        ("alex", "cargo clippy found three bugs i did not know i had"),
        ("theo", "rewrote it with iterators and it is somehow shorter and faster"),
        ("ren", "reading the async book again, it makes sense this time"),
        ("sol", "tiny tip: `cargo tree -d` shows duplicate dependencies"),
        ("juno", "that one saved me two minutes of build time last week"),
        ("kai", "pushed a fix for the bot, tests are green"),
        ("ivy", "the sensor firmware finally fits in flash"),
        ("alex", "how small did it get?"),
        ("ivy", "41kb, with the logging still in"),
        ("ash", "that's smaller than the readme"),
        ("theo", "today i learned `Option<Box<T>>` is the same size as a pointer"),
        ("ren", "niche optimisation is magic and nobody can convince me otherwise"),
        ("sol", "good night rustaceans"),
        ("kai", "night sol"),
    ];
    for day in (1..=6).rev() {
        let mut chunk = Vec::new();
        for k in 0..filler.len() {
            let f = filler[(k * 7 + day * 5) % filler.len()];
            chunk.push(f);
        }
        b.talk(r_gen, 86400 * day as i64 + 3600 * 3, &chunk);
    }
    b.talk(r_gen, 60 * 25, &[
        ("alex", "morning all"),
        ("kai", "morning! coffee number two over here"),
        ("theo", "here is the let chain version of the tokenizer, for anyone curious\n```rust\nif let Some(tok) = iter.next()\n    && tok.kind == Kind::Ident\n    && !reserved(&tok.text)\n{\n    return Ok(Ident(tok.text));\n}\n```"),
        ("ren", "^1|that reads so much better than the nested version"),
        ("juno", "i still nest everything out of habit"),
        ("alex", "i spent the whole evening making a tiny synth in rust and it only plays one note. but it plays it *beautifully*"),
        ("sol", "^1|one perfect note is more than most synths manage"),
        ("ash", "post a recording!!"),
        ("me", "honestly one note is a vibe"),
        ("theo", "@{me} did you end up shipping the renderer rewrite?"),
        ("me", "almost. the glyph atlas works now, text is the last part"),
        ("theo", "^1|text is always the last 10% that takes 90% of the time"),
        ("kai", "the classic"),
        ("ivy", "if anyone wants to read more about it: https://rust-lang.org/learn"),
    ]);
    b.react(r_gen, 8, 8, &["kai", "ash", "juno"]);
    b.react(r_gen, 2, 8, &["me", "alex"]);
    b.react(r_gen, 11, 1, &["ivy"]);
    b.quote(r_gen, 1, 2);
    b.thread(
        r_gen,
        8,
        &[
            ("ash", "one note, but which note though"),
            ("alex", "an A. obviously. 440 or nothing"),
            ("juno", "this thread is my favorite thing today"),
            ("alex", "the next version will play two notes. maybe"),
        ],
    );
    b.talk(
        r_help,
        86400 + 4000,
        &[
            ("ren", "why does this complain that `x` does not live long enough? it's literally right there\n```rust\nlet r;\n{\n    let x = 5;\n    r = &x;\n}\nprintln!(\"{r}\");\n```"),
            ("kai", "^1|`x` is dropped at the end of the inner block, but `r` keeps pointing at it after. move `let x` out of the block and it compiles"),
            ("ren", "ohhh. the braces. thank you"),
            ("theo", "the compiler message even draws you a little diagram if you scroll up"),
            ("sol", "quick one: `String` or `&str` for a function that only reads text?"),
            ("kai", "^1|`&str`. callers can pass both, a `String` derefs to it"),
            ("sol", "perfect, thanks"),
        ],
    );
    b.react(r_help, 5, 10, &["ren"]);
    b.talk(
        r_show,
        86400 * 2,
        &[
            ("alex", "made a little cellular automaton that grows moss in your terminal"),
            ("ivy", "a plant watering reminder that only pings when the soil sensor says so. my basil survived a whole month"),
            ("ash", "wrote a tiny tracker style sequencer, 4 channels, runs in 200kb"),
            ("kai", "^3|the moss one is so calming, it's on my second monitor now"),
        ],
    );
    b.react(r_show, 3, 11, &["ivy", "kai", "lumi"]);
    b.react(r_show, 2, 1, &["alex", "juno"]);
    b.talk(
        r_dev,
        86400 * 2 + 5000,
        &[
            ("theo", "proposal: we split the bot into two crates, one for the gateway and one for commands"),
            ("kai", "+1, the build times alone would make it worth it"),
            ("juno", "can we also move the config to toml? comments in json are a crime"),
            ("theo", "^1|yes. i'll open an issue for both"),
        ],
    );
    b.talk(
        r_proj,
        86400 * 4,
        &[
            ("sol", "**weekend project thread.** post what you are building, even if it's tiny"),
            ("ivy", "soil sensor, rust, and a very patient basil"),
            ("alex", "one note synth (it's two notes now)"),
            ("ren", "a terminal clock that only shows the time in words"),
        ],
    );
    let rust_members: Vec<Id> = ["me", "kai", "theo", "alex", "sol", "ren", "juno", "ivy", "ash"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: rust,
        name: "rustaceans".into(),
        description: "a small, kind place to build things in rust".into(),
        members: rust_members,
        categories: vec![
            Category { name: "start here".into(), channels: vec![r_ann] },
            Category { name: "talk".into(), channels: vec![r_gen, r_help, r_show] },
            Category { name: "build".into(), channels: vec![r_dev, r_proj] },
            Category { name: "voice".into(), channels: vec![r_voice] },
        ],
        roles: vec![Role { name: "maintainers".into(), members: vec![b.uid("kai"), b.uid("theo")] }],
        muted: false,
        last_visit: now() - 3600 * 5,
        rules: Vec::new(),
        agreed: true,
        spirits: SPIRIT_WISP,
    });

    // ---------------------------------------------------------------- night garden
    let ng = b.st.new_id();
    let n_media = b.channel(Some(ng), "media", "photos and drawings", ChannelKind::Media);
    let n_gen = b.channel(Some(ng), "general", "slow talk", ChannelKind::Text);
    let n_crit = b.channel(Some(ng), "critique", "kind, honest feedback", ChannelKind::Text);
    let n_insp = b.channel(Some(ng), "inspiration", "things that moved you", ChannelKind::Text);
    let n_voice = b.channel(Some(ng), "studio", "", ChannelKind::Voice);
    b.talk(
        n_media,
        86400 + 7200,
        &[
            ("mira", "blue hour from the bridge last night"),
            ("noor", "^1|the grain on this is unreal"),
            ("lumi", "moon over the lake, 4 second exposure"),
            ("vale", "^1|this one feels like a book cover"),
            ("bea", "first roll from the old camera came back"),
            ("mira", "^1|the softness is so nice"),
        ],
    );
    if images.len() >= 3 {
        b.attach(n_media, 5, images[0].clone());
        b.attach(n_media, 3, images[1].clone());
        b.attach(n_media, 1, images[2].clone());
    }
    b.react(n_media, 5, 1, &["noor", "lumi", "bea", "me"]);
    b.react(n_media, 3, 12, &["mira", "vale"]);
    b.react(n_media, 1, 2, &["mira"]);
    b.talk(
        n_gen,
        3600 * 2,
        &[
            ("noor", "the light this morning was ridiculous"),
            ("mira", "^1|i saw! fog all the way down to the river"),
            ("lumi", "trying film again, waiting on the scans"),
            ("bea", "which stock?"),
            ("lumi", "portra 400, the safe choice"),
            ("vale", "safe choices make good photos"),
            ("mira", "@{me} are you coming to the photo walk on sunday?"),
        ],
    );
    b.talk(
        n_crit,
        86400 * 2,
        &[
            ("noor", "would love thoughts on the ink piece in media. does the left side feel too heavy?"),
            ("lumi", "^1|a little. maybe let the hatching fade out sooner"),
            ("noor", "good call, trying that tonight"),
        ],
    );
    b.talk(n_insp, 86400 * 3, &[("vale", "> the moon is a loyal companion. it never leaves.\nfound this in a library book margin"), ("bea", "^1|someone wrote that in pencil?? that's so lovely")]);
    let ng_members: Vec<Id> = ["me", "mira", "noor", "lumi", "vale", "bea", "juno"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: ng,
        name: "night garden".into(),
        description: "photographs, drawings and quiet talk".into(),
        members: ng_members,
        categories: vec![
            Category { name: "gallery".into(), channels: vec![n_media, n_crit] },
            Category { name: "talk".into(), channels: vec![n_gen, n_insp] },
            Category { name: "voice".into(), channels: vec![n_voice] },
        ],
        roles: vec![Role { name: "gardeners".into(), members: vec![b.uid("mira")] }],
        muted: false,
        last_visit: now() - 3600 * 5,
        rules: Vec::new(),
        agreed: true,
        spirits: SPIRIT_WISP | SPIRIT_FIREFLY,
    });

    // ---------------------------------------------------------------- pixel grove
    let pg = b.st.new_id();
    let p_gen = b.channel(Some(pg), "general", "", ChannelKind::Text);
    let p_clips = b.channel(Some(pg), "clips", "your best and worst moments", ChannelKind::Media);
    let p_lfg = b.channel(Some(pg), "looking for group", "", ChannelKind::Text);
    let p_events = b.channel(Some(pg), "events", "tournaments and game nights", ChannelKind::Announcement);
    let p_voice = b.channel(Some(pg), "squad up", "", ChannelKind::Voice);
    let p_voice2 = b.channel(Some(pg), "late lobby", "", ChannelKind::Voice);
    b.talk(
        p_gen,
        3600 * 5,
        &[
            ("sol", "that last boss took me 40 tries"),
            ("ash", "^1|40 is respectable. i stopped counting at 60"),
            ("ren", "the soundtrack in this one is so good"),
            ("oto", "^1|the composer used a broken piano for the main theme, there's an interview somewhere"),
            ("lumi", "||the ending made me cry on a train||"),
            ("sol", "^1|no spoilers please i'm still on the second island"),
        ],
    );
    b.talk(p_clips, 86400, &[("ash", "the jump that should not have worked"), ("sol", "^1|physics engine said yes")]);
    if images.len() >= 4 {
        b.attach(p_clips, 1, images[3].clone());
    }
    b.talk(p_lfg, 60 * 40, &[("ren", "anyone up for a round later tonight?"), ("ash", "^1|after 21:00 i'm in"), ("sol", "same, ping me")]);
    b.talk(p_events, 86400 * 2, &[("sol", "**game night this saturday at 20:00.** small co-op games, low stakes, snacks encouraged")]);
    b.react(p_events, 0, 9, &["ren", "ash", "lumi", "alex"]);
    let pg_members: Vec<Id> = ["me", "sol", "ren", "ash", "oto", "lumi", "alex"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: pg,
        name: "pixel grove".into(),
        description: "small games, big skies".into(),
        members: pg_members,
        categories: vec![Category { name: "general".into(), channels: vec![p_gen, p_clips, p_lfg, p_events] }, Category { name: "voice".into(), channels: vec![p_voice, p_voice2] }],
        roles: vec![Role { name: "hosts".into(), members: vec![b.uid("sol")] }],
        muted: false,
        last_visit: now() - 3600 * 5,
        rules: Vec::new(),
        agreed: true,
        spirits: 0,
    });

    // ---------------------------------------------------------------- quiet hours
    let qh = b.st.new_id();
    let q_gen = b.channel(Some(qh), "general", "", ChannelKind::Text);
    let q_music = b.channel(Some(qh), "music", "what are you listening to", ChannelKind::Text);
    let q_voice = b.channel(Some(qh), "late night", "", ChannelKind::Voice);
    b.talk(
        q_gen,
        3600,
        &[
            ("juno", "made tea and immediately forgot about it"),
            ("mira", "^1|the tea ritual: make it, forget it, microwave it, forget it again"),
            ("alex", "rain sounds on, lights low"),
            ("ivy", "that's the whole plan for tonight honestly"),
        ],
    );
    b.talk(
        q_music,
        86400,
        &[("juno", "what are we listening to tonight"), ("alex", "^1|something with a lot of reverb"), ("me", "ambient records with the windows open"), ("mira", "^1|yes. that exact energy")],
    );
    let qh_members: Vec<Id> = ["me", "juno", "mira", "alex", "ivy"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: qh,
        name: "quiet hours".into(),
        description: "a few friends, late evenings".into(),
        members: qh_members,
        categories: vec![Category { name: "talk".into(), channels: vec![q_gen, q_music] }, Category { name: "voice".into(), channels: vec![q_voice] }],
        roles: Vec::new(),
        muted: false,
        // not opened in weeks: its branch has curled up into a bud
        last_visit: now() - 86400 * 26,
        rules: Vec::new(),
        agreed: true,
        spirits: SPIRIT_FIREFLY,
    });

    // ---------------------------------------------------------------- two old places
    // Joined long ago and not visited since: dormant buds on the trunk. The book club
    // asks you to agree to its rules the next time you go in.
    let book = b.st.new_id();
    let k_gen = b.channel(Some(book), "general", "one book a month, slowly", ChannelKind::Text);
    let k_voice = b.channel(Some(book), "reading room", "", ChannelKind::Voice);
    b.talk(k_gen, 86400 * 41, &[("vale", "next month: something short and strange?"), ("bea", "the one about the lighthouse keeper"), ("vale", "^1|perfect. no spoilers in general please")]);
    let book_members: Vec<Id> = ["me", "vale", "bea", "noor"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: book,
        name: "book club".into(),
        description: "one book a month".into(),
        members: book_members,
        categories: vec![Category { name: "talk".into(), channels: vec![k_gen] }, Category { name: "voice".into(), channels: vec![k_voice] }],
        roles: vec![Role { name: "moderators".into(), members: vec![b.uid("vale")] }],
        muted: false,
        last_visit: now() - 86400 * 44,
        rules: vec!["be kind about other people's taste".into(), "no spoilers outside the spoiler room".into(), "finish the book or don't, both are fine".into(), "keep it about books, mostly".into()],
        agreed: false,
        spirits: SPIRIT_WISP,
    });
    let guild = b.st.new_id();
    let g_gen = b.channel(Some(guild), "tavern", "", ChannelKind::Text);
    let g_voice = b.channel(Some(guild), "raid night", "", ChannelKind::Voice);
    b.talk(g_gen, 86400 * 70, &[("sol", "anyone still playing?"), ("oto", "every now and then"), ("sol", "^1|we should do one more run sometime")]);
    let guild_members: Vec<Id> = ["me", "sol", "oto", "ren"].iter().map(|n| b.uid(n)).collect();
    b.st.communities.push(Community {
        id: guild,
        name: "the old guild".into(),
        description: "we used to raid on fridays".into(),
        members: guild_members,
        categories: vec![Category { name: "talk".into(), channels: vec![g_gen] }, Category { name: "voice".into(), channels: vec![g_voice] }],
        roles: vec![Role { name: "officers".into(), members: vec![b.uid("sol")] }],
        muted: false,
        last_visit: now() - 86400 * 73,
        rules: Vec::new(),
        agreed: true,
        spirits: 0,
    });

    // ---------------------------------------------------------------- direct messages
    let dm = |b: &mut Builder, who: &[&str], name: &str| -> Id {
        let id = b.st.new_id();
        let mut members = vec![b.st.me];
        members.extend(who.iter().map(|w| b.uid(w)));
        let kind = if who.len() > 1 { ChannelKind::Group } else { ChannelKind::Dm };
        b.st.channels.push(Channel {
            id,
            community: None,
            name: name.into(),
            topic: String::new(),
            kind,
            messages: Vec::new(),
            last_read: 0,
            members,
            muted: false,
            disappear: 0,
            thread_read: Vec::new(),
        });
        id
    };
    let d_mira = dm(&mut b, &["mira"], "");
    b.talk(
        d_mira,
        60 * 12,
        &[
            ("mira", "hey! are you around sunday morning?"),
            ("me", "probably, what's up"),
            ("mira", "photo walk by the river, very slow pace, coffee after"),
            ("me", "that sounds lovely, count me in"),
            ("mira", "yay. i'll bring the old camera so you can try it"),
        ],
    );
    let d_juno = dm(&mut b, &["juno"], "");
    b.talk(d_juno, 60 * 3, &[("juno", "late night room later?"), ("me", "yes, after dinner"), ("juno", "i'll save you the good chair")]);
    let d_alex = dm(&mut b, &["alex"], "");
    b.talk(
        d_alex,
        3600 * 20,
        &[("alex", "listen to this note"), ("alex", "it is the same note as before but warmer"), ("me", "^1|it really is warmer. what changed?"), ("alex", "a tiny low pass filter and a lot of hope")],
    );
    let d_kai = dm(&mut b, &["kai"], "");
    b.talk(d_kai, 86400 * 2, &[("kai", "left a few comments on your pull request, nothing big"), ("me", "thank you! fixing them now")]);
    let d_group = dm(&mut b, &["juno", "mira", "alex"], "weekend plans");
    b.talk(d_group, 3600 * 3, &[("juno", "picnic if the weather holds?"), ("alex", "i'll bring the speaker"), ("mira", "i'll bring the camera and the good bread")]);

    // Everything read except a few recent things.
    let unread_left: Vec<(Id, usize)> = vec![(r_gen, 4), (n_gen, 1), (p_lfg, 2), (d_juno, 1), (d_group, 2)];
    for c in b.st.channels.iter_mut() {
        let n = c.messages.len();
        let keep = unread_left.iter().find(|u| u.0 == c.id).map(|u| u.1).unwrap_or(0);
        c.last_read = if n > keep { c.messages[n - 1 - keep].id } else { 0 };
    }
    // Activity: the mention from theo and mira, and oto's friend request.
    let me_id = b.st.me;
    let mut acts = Vec::new();
    for c in &b.st.channels {
        for m in &c.messages {
            if b.st.is_mention(m) {
                acts.push((c.id, m.id, m.author, m.ts, m.id <= c.last_read));
            }
        }
    }
    for (ch, msg, user, ts, read) in acts {
        let id = b.st.new_id();
        b.st.activity.push(Activity { id, ts, kind: ActivityKind::Mention, channel: ch, message: msg, user, read });
    }
    let _ = me_id;
    let _ = (r_voice, n_voice, p_voice, p_voice2, q_voice);
    let mut st = b.st;
    seed_round(&mut st, media_dir);
    st
}

/// The crowd in pixel grove's late lobby (a voice room big enough for a Chorus Node).
pub const CROWD: &[&str] = &[
    "tavi", "orin", "pell", "nadi", "luka", "sefa", "rime", "kobi", "yara", "enzo", "mika", "tove", "arlo", "suki", "nell", "odin", "pia", "rafe", "lior", "zia", "bram", "cleo", "dov", "esme",
    "finn", "gala", "hugo", "isla", "jory", "kit", "lark", "mae", "nico", "opal", "quin", "rosa", "sami", "tess", "ulla", "vic", "wren", "xan",
];

/// The newer parts of the demo garden: each place's own emoji and the roles it
/// offers as fruit, the fox in rustaceans, the jellyfish in night garden, a moving
/// picture, a sticker, a dice roll, someone speaking as a persona, and a crowd in
/// pixel grove's late lobby. Safe to run on any garden: it only adds what is missing.
pub fn seed_round(st: &mut Store, media_dir: &Path) {
    let find = |st: &Store, c: &str, n: &str| -> Option<(Id, Id)> {
        let com = st.communities.iter().find(|x| x.name == c)?;
        let ch = com.categories.iter().flat_map(|cat| cat.channels.iter()).find(|&&id| st.channel(id).map_or(false, |ch| ch.name == n)).copied()?;
        Some((com.id, ch))
    };
    let user = |st: &Store, n: &str| st.users.iter().find(|u| u.username == n).map(|u| u.id);
    // ---- the crowd
    if let Some((pg, _)) = find(st, "pixel grove", "late lobby") {
        for (i, name) in CROWD.iter().enumerate() {
            if user(st, name).is_some() {
                continue;
            }
            let id = st.new_id();
            let presence = if i % 7 == 3 { Presence::Idle } else { Presence::Online };
            st.users.push(User {
                id,
                username: name.to_string(),
                name: name.to_string(),
                pronouns: String::new(),
                bio: "here for the finals".into(),
                status: String::new(),
                presence,
                friend: false,
                blocked: false,
                request_in: false,
                request_out: false,
                since: now() - 86400 * (30 + i as i64 * 3),
                avatar: Vec::new(),
            });
            if let Some(c) = st.community_mut(pg) {
                c.members.push(id);
            }
        }
    }
    // ---- the keepers' record (the roots), a spammer for the fox, and a few threads on
    // the Weaver's loom
    if let Some((rc, _)) = find(st, "rustaceans", "general") {
        if user(st, "lucky_drop").is_none() {
            let id = st.new_id();
            st.users.push(User {
                id,
                username: "lucky_drop".into(),
                name: "lucky_drop".into(),
                pronouns: String::new(),
                bio: "giveaways every day!!".into(),
                status: String::new(),
                presence: Presence::Online,
                friend: false,
                blocked: false,
                request_in: false,
                request_out: false,
                since: now() - 86400 * 6,
                avatar: Vec::new(),
            });
        }
        if st.place(rc).audit.is_empty() {
            let kai = user(st, "kai").unwrap_or(0);
            let theo = user(st, "theo").unwrap_or(0);
            let spam = user(st, "lucky_drop").unwrap_or(0);
            let day = 86400;
            let p = st.place_mut(rc);
            p.audit = vec![
                Audit { ts: now() - day * 5 - 4000, actor: kai, target: 0, what: "planted the fox".into() },
                Audit { ts: now() - day * 5 - 3600, actor: kai, target: 0, what: "banned the words \"free nitro\"".into() },
                Audit { ts: now() - day * 3 - 900, actor: 0, target: spam, what: "bit a message from lucky_drop".into() },
                Audit { ts: now() - day * 3 - 600, actor: kai, target: spam, what: "removed".into() },
                Audit { ts: now() - day * 2, actor: kai, target: theo, what: "quieted".into() },
                Audit { ts: now() - day * 2 + 3600, actor: kai, target: theo, what: "let theo speak again".into() },
                Audit { ts: now() - 7200, actor: theo, target: 0, what: "pruned a message from lucky_drop".into() },
            ];
        }
    }
    if let Some((pg, _)) = find(st, "pixel grove", "general") {
        if st.place(pg).weaves.is_empty() {
            let sol = user(st, "sol").unwrap_or(0);
            let p = st.place_mut(pg);
            p.weaves = vec![
                Weave { trigger: 1, words: String::new(), action: 0, text: "welcome to the lobby, {name}".into(), channel: 0 },
                Weave { trigger: 2, words: "gg".into(), action: 1, text: "".into(), channel: 0 },
            ];
            p.audit.push(Audit { ts: now() - 86400, actor: sol, target: 0, what: "wove \"someone joins voice\" to \"send a message\"".into() });
        }
    }
    if st.extra.places.iter().any(|p| !p.emoji.is_empty()) {
        return;
    }
    let _ = std::fs::create_dir_all(media_dir);
    // ---- small pictures: each place's own emoji (with see-through backgrounds) and a
    // moving moon
    let pal: [[u8; 3]; 16] = [
        [0, 0, 0],
        [30, 30, 36],
        [95, 208, 104],
        [40, 120, 60],
        [240, 120, 40],
        [170, 70, 20],
        [250, 220, 90],
        [255, 245, 190],
        [240, 110, 150],
        [190, 60, 100],
        [245, 245, 245],
        [90, 140, 230],
        [16, 18, 30],
        [60, 64, 80],
        [150, 154, 170],
        [205, 208, 220],
    ];
    let paint = |w: usize, h: usize, f: &dyn Fn(f32, f32) -> u8| -> Vec<u8> {
        let mut v = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                v[y * w + x] = f((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            }
        }
        v
    };
    let ell = |u: f32, v: f32, cx: f32, cy: f32, rx: f32, ry: f32| ((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2) < 1.0;
    let emoji: Vec<(&str, &str, Vec<u8>)> = vec![
        (
            "gg",
            "pixel grove",
            paint(32, 32, &|u, v| {
                // a game controller
                if ell(u, v, 0.3, 0.55, 0.2, 0.22) || ell(u, v, 0.7, 0.55, 0.2, 0.22) || (u > 0.25 && u < 0.75 && v > 0.36 && v < 0.7) {
                    if ell(u, v, 0.27, 0.52, 0.05, 0.12) || ell(u, v, 0.27, 0.52, 0.12, 0.05) {
                        1
                    } else if ell(u, v, 0.72, 0.46, 0.045, 0.045) || ell(u, v, 0.8, 0.56, 0.045, 0.045) {
                        10
                    } else if v > 0.6 {
                        3
                    } else {
                        2
                    }
                } else {
                    0
                }
            }),
        ),
        (
            "ferris",
            "rustaceans",
            paint(32, 32, &|u, v| {
                // a small orange crab
                if ell(u, v, 0.37, 0.45, 0.03, 0.04) || ell(u, v, 0.63, 0.45, 0.03, 0.04) {
                    1
                } else if ell(u, v, 0.5, 0.6, 0.33, 0.2) {
                    if v > 0.68 {
                        5
                    } else {
                        4
                    }
                } else if ell(u, v, 0.1, 0.35, 0.09, 0.08) || ell(u, v, 0.9, 0.35, 0.09, 0.08) {
                    4
                } else if (u - 0.37).abs() < 0.02 && v > 0.36 && v < 0.46 || (u - 0.63).abs() < 0.02 && v > 0.36 && v < 0.46 {
                    5
                } else if v > 0.74 && v < 0.85 && ((u * 10.0) as i32 % 3 == 1) && u > 0.2 && u < 0.8 {
                    5
                } else {
                    0
                }
            }),
        ),
        (
            "moonlit",
            "night garden",
            paint(32, 32, &|u, v| {
                // a crescent moon and a star
                if ell(u, v, 0.45, 0.52, 0.32, 0.32) && !ell(u, v, 0.6, 0.45, 0.28, 0.28) {
                    if u < 0.25 {
                        6
                    } else {
                        7
                    }
                } else if (u - 0.8).abs() + (v - 0.22).abs() < 0.07 {
                    7
                } else {
                    0
                }
            }),
        ),
        (
            "boop",
            "night garden",
            paint(32, 32, &|u, v| {
                // a heart
                let (x, y) = ((u - 0.5) * 2.4, (0.42 - v) * 2.4);
                let q = x * x + y * y - 1.0;
                if q * q * q - x * x * y * y * y < 0.0 {
                    if y > 0.25 && x < -0.2 {
                        10
                    } else if y < -0.6 {
                        9
                    } else {
                        8
                    }
                } else {
                    0
                }
            }),
        ),
    ];
    for (name, place, frame) in emoji {
        let Some(com) = st.communities.iter().find(|c| c.name == place).map(|c| c.id) else { continue };
        let path = media_dir.join(format!("emoji-{name}.gif"));
        if !path.exists() {
            let _ = std::fs::write(&path, crate::gif::encode_t(32, 32, &pal, &[frame], 10, Some(0)));
        }
        st.place_mut(com).emoji.push((name.to_string(), path.to_string_lossy().into_owned()));
    }
    // the moon, waxing and waning over a starry sky, as a moving picture
    let moon_path = media_dir.join("moon.gif");
    if !moon_path.exists() {
        let frames: Vec<Vec<u8>> = (0..12)
            .map(|k| {
                let ph = k as f32 / 12.0 * std::f32::consts::TAU;
                let off = ph.cos() * 0.34;
                paint(96, 96, &|u, v| {
                    let star = |sx: f32, sy: f32, on: bool| (u - sx).abs() < 0.012 && (v - sy).abs() < 0.012 && on;
                    if star(0.15, 0.2, k % 3 != 0) || star(0.82, 0.14, k % 4 != 1) || star(0.25, 0.78, k % 2 == 0) || star(0.9, 0.7, k % 5 != 2) {
                        return 10;
                    }
                    if ell(u, v, 0.5, 0.5, 0.3, 0.3) {
                        let lit = !ell(u, v, 0.5 + off, 0.5, 0.3, 0.3) || off.abs() > 0.32;
                        if lit {
                            if crate::anim::hash01(((u * 40.0) as u64) << 8 ^ (v * 40.0) as u64) < 0.08 {
                                15
                            } else {
                                7
                            }
                        } else {
                            13
                        }
                    } else if ell(u, v, 0.5, 0.5, 0.38, 0.38) {
                        14 - (k % 2) as u8
                    } else {
                        12
                    }
                })
            })
            .collect();
        let _ = std::fs::write(&moon_path, crate::gif::encode(96, 96, &pal, &frames, 14));
    }
    let tag = |st: &mut Store, ch: Id, author: Option<Id>, text: &str, extra: &str, ago: i64, att: Option<Attachment>| {
        let Some(author) = author else { return };
        let id = st.new_id();
        let mut m = Message::new(id, author, now() - ago, text.to_string());
        m.extra = extra.to_string();
        if let Some(a) = att {
            m.attachments.push(a);
        }
        if let Some(c) = st.channel_mut(ch) {
            c.messages.push(m);
            c.messages.sort_by_key(|m| m.ts);
        }
    };
    // a few stickers of the vine's kind, made by people here (to be plucked)
    let made = |name: &str, frames: Vec<(crate::platform::RgbaImage, f32)>| -> Option<String> {
        let file = format!("demo-{name}.gif");
        let dir = crate::app::stickers_dir();
        if !dir.join(&file).exists() {
            let (bytes, _) = crate::app::prepare_sticker(&frames)?;
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::write(dir.join(&file), bytes).ok()?;
        }
        Some(file)
    };
    let draw = |w: u32, h: u32, f: &dyn Fn(f32, f32) -> f32| -> crate::platform::RgbaImage {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = f((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                let l = (v.clamp(0.0, 1.0) * 255.0) as u8;
                px.extend_from_slice(&[l, l, l, if v > 0.0 { 255 } else { 0 }]);
            }
        }
        crate::platform::RgbaImage { w, h, px }
    };
    let mushroom = made(
        "mushroom",
        vec![(
            draw(96, 96, &|u, v| {
                let cap = ell(u, v, 0.5, 0.42, 0.4, 0.3) && v < 0.46;
                let spot = ell(u, v, 0.36, 0.3, 0.06, 0.05) || ell(u, v, 0.6, 0.24, 0.07, 0.05) || ell(u, v, 0.55, 0.38, 0.04, 0.035);
                let stem = (u - 0.5).abs() < 0.11 && v >= 0.44 && v < 0.86;
                if cap && spot {
                    1.0
                } else if cap {
                    0.62
                } else if stem {
                    0.85
                } else {
                    0.0
                }
            }),
            0.1,
        )],
    );
    let cat = made(
        "sleepy-cat",
        vec![(
            draw(96, 96, &|u, v| {
                let head = ell(u, v, 0.5, 0.56, 0.32, 0.27);
                let ear = |cx: f32| v > 0.2 && v < 0.42 && (u - cx).abs() < (v - 0.2) * 0.55;
                let eye = |cx: f32| (u - cx).abs() < 0.08 && (v - 0.56 - (u - cx).abs() * 0.4).abs() < 0.012;
                if eye(0.38) || eye(0.62) {
                    0.15
                } else if head || ear(0.3) || ear(0.7) {
                    0.8
                } else {
                    0.0
                }
            }),
            0.1,
        )],
    );
    let firefly = made(
        "firefly",
        (0..10)
            .map(|k| {
                let ph = k as f32 / 10.0 * std::f32::consts::TAU;
                let (fx, fy) = (0.5 + ph.cos() * 0.25, 0.5 + (ph * 2.0).sin() * 0.14);
                let glow = 0.55 + 0.45 * (ph * 2.0).sin().abs();
                (
                    draw(80, 80, &|u, v| {
                        let d = ((u - fx).powi(2) + (v - fy).powi(2)).sqrt();
                        if d < 0.05 {
                            1.0
                        } else if d < 0.16 {
                            glow * (1.0 - d / 0.16)
                        } else {
                            0.0
                        }
                    }),
                    0.09,
                )
            })
            .collect(),
    );
    if let Some((_, ch)) = find(st, "night garden", "general") {
        if let (Some(f), Some(u)) = (mushroom, user(st, "lumi")) {
            tag(st, ch, Some(u), "", &format!("art:{f}|origin:{u}|aname:mushroom"), 2400, None);
        }
        if let (Some(f), Some(u)) = (firefly, user(st, "mira")) {
            tag(st, ch, Some(u), "", &format!("art:{f}|origin:{u}|aname:firefly"), 300, None);
        }
    }
    if let Some((_, ch)) = find(st, "rustaceans", "general") {
        if let (Some(f), Some(u)) = (cat, user(st, "ivy")) {
            tag(st, ch, Some(u), "", &format!("art:{f}|origin:{u}|aname:sleepy cat"), 120, None);
        }
    }
    if let Some((ng, ch)) = find(st, "night garden", "general") {
        let size = std::fs::metadata(&moon_path).map(|m| m.len()).unwrap_or(0);
        let a = Attachment { name: "moon.gif".into(), path: moon_path.to_string_lossy().into_owned(), size, w: 96, h: 96, image: true, opened: true };
        let mira = user(st, "mira");
        tag(st, ch, mira, "the moon tonight, made it move", "", 1500, Some(a));
        tag(st, ch, user(st, "noor"), "the keeper climbs the stairs with the lamp, slowly", "as:The Lighthouse Keeper", 900, None);
        tag(st, ch, user(st, "lumi"), "", "sticker:3", 60, None);
        let p = st.place_mut(ng);
        p.emblems = vec![("painters".into(), 2, true), ("listeners".into(), 6, true)];
        p.jelly = true;
    }
    if let Some((pg, ch)) = find(st, "pixel grove", "general") {
        tag(st, ch, user(st, "sol"), "rolled 1d20", "roll:1d20:17:17", 700, None);
        tag(st, ch, user(st, "ash"), "gg everyone :gg:", "", 650, None);
        let sol = user(st, "sol");
        let p = st.place_mut(pg);
        p.emblems = vec![("players".into(), 4, true), ("hosts".into(), 1, false)];
        let _ = sol;
    }
    if let Some((rc, ch)) = find(st, "rustaceans", "general") {
        let p = st.place_mut(rc);
        p.emblems = vec![("readers".into(), 3, true)];
        p.banned = vec!["free nitro".into(), "crypto giveaway".into(), "click this link to win".into()];
        p.fox = Some(ch);
    }
}

// ------------------------------------------------------------------------- images

/// Paint a few small "photographs" so the media channels have something to show.
fn make_demo_images(dir: &Path) -> Vec<Attachment> {
    let _ = std::fs::create_dir_all(dir);
    let mut out = Vec::new();
    let specs: [(&str, u32, u32); 4] = [("blue-hour-bridge.bmp", 720, 480), ("moon-over-the-lake.bmp", 640, 640), ("first-roll.bmp", 720, 480), ("the-jump.bmp", 640, 400)];
    for (k, (name, w, h)) in specs.iter().enumerate() {
        let path = dir.join(name);
        let mut px = vec![0u8; (*w * *h * 3) as usize];
        let mut rng = Rng::new(k as u64 + 9);
        for y in 0..*h {
            for x in 0..*w {
                let (u, v) = (x as f32 / *w as f32, y as f32 / *h as f32);
                let (r, g, bb) = match k {
                    0 => {
                        // Dusk sky, hills and a bridge arc over water.
                        let sky = (0.15 + 0.5 * (1.0 - v), 0.22 + 0.45 * (1.0 - v), 0.42 + 0.4 * (1.0 - v));
                        let hill = 0.55 + 0.12 * (u * 9.0).sin() + 0.08 * fbm(u * 6.0, 1.0, 3, 3);
                        let arc = 0.62 - 0.25 * (1.0 - ((u - 0.5) * 2.2).powi(2)).max(0.0);
                        let deck = (v - arc).abs() < 0.008 || ((v - 0.62).abs() < 0.006 && u > 0.05 && u < 0.95);
                        if v > 0.7 {
                            let refl = 0.5 + 0.5 * (v * 140.0 + fbm(u * 30.0, v * 4.0, 5, 2) * 6.0).sin();
                            (sky.0 * 0.5 + refl * 0.08, sky.1 * 0.55 + refl * 0.08, sky.2 * 0.7 + refl * 0.1)
                        } else if deck {
                            (0.06, 0.06, 0.09)
                        } else if v > hill {
                            (0.08, 0.1, 0.16)
                        } else {
                            sky
                        }
                    }
                    1 => {
                        let d = ((u - 0.62).powi(2) + (v - 0.3).powi(2)).sqrt();
                        let moon = if d < 0.075 { 0.95 - fbm(u * 18.0, v * 18.0, 4, 3) * 0.25 } else { 0.0 };
                        let glow = (0.18 - d).max(0.0) * 2.5;
                        let water = v > 0.62;
                        let path = if water { ((1.0 - ((u - 0.62) * 9.0).powi(2)).max(0.0) * (0.5 + 0.5 * (v * 220.0).sin())) * 0.6 } else { 0.0 };
                        let base = 0.05 + 0.08 * (1.0 - v) + glow * 0.3;
                        let trees = v > 0.56 && v < 0.64 && fbm(u * 25.0, 2.0, 7, 3) > 0.45 - (v - 0.56) * 3.0;
                        if trees {
                            (0.02, 0.03, 0.04)
                        } else {
                            let l = base + moon + path;
                            (l * 0.9, l * 0.95, l * 1.05)
                        }
                    }
                    2 => {
                        // Soft film portrait of a flower in a window.
                        let d = ((u - 0.45).powi(2) * 1.4 + (v - 0.45).powi(2)).sqrt();
                        let petal = (0.5 + 0.5 * (((v - 0.45).atan2(u - 0.45)) * 6.0).cos()) * 0.12 + 0.12;
                        let flower = d < petal;
                        let stem = (u - 0.45).abs() < 0.006 && v > 0.45;
                        let light = 0.55 + 0.35 * (1.0 - u) + 0.1 * fbm(u * 3.0, v * 3.0, 2, 3);
                        if flower {
                            (0.95, 0.82, 0.78)
                        } else if stem {
                            (0.3, 0.42, 0.3)
                        } else {
                            (light * 0.95, light * 0.9, light * 0.82)
                        }
                    }
                    _ => {
                        // Game screenshot: platforms and a jumping figure under a big sky.
                        let sky = 0.25 + 0.5 * (1.0 - v);
                        let ground = v > 0.78 - 0.04 * (u * 12.0).sin();
                        let plat = (v > 0.5 && v < 0.53 && u > 0.55 && u < 0.8) || (v > 0.62 && v < 0.65 && u > 0.12 && u < 0.33);
                        let fig = ((u - 0.45).powi(2) + (v - 0.4).powi(2)).sqrt() < 0.025;
                        let star = rng.f() < 0.0008 && v < 0.5;
                        if fig {
                            (0.95, 0.9, 0.6)
                        } else if ground || plat {
                            (0.15, 0.22, 0.18)
                        } else if star {
                            (1.0, 1.0, 1.0)
                        } else {
                            (sky * 0.55, sky * 0.6, sky)
                        }
                    }
                };
                let grain = (rng.f() - 0.5) * 0.06;
                let o = ((y * *w + x) * 3) as usize;
                px[o] = ((r + grain).clamp(0.0, 1.0) * 255.0) as u8;
                px[o + 1] = ((g + grain).clamp(0.0, 1.0) * 255.0) as u8;
                px[o + 2] = ((bb + grain).clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
        if path.exists() || crate::image::write_bmp(&path, *w, *h, &px) {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            out.push(Attachment { name: name.to_string().replace(".bmp", ".jpg"), path: path.to_string_lossy().into_owned(), size, w: *w, h: *h, image: true, opened: true });
        }
    }
    out
}

// ------------------------------------------------------------------------- simulator

pub struct Pending {
    pub channel: Id,
    pub user: Id,
    pub text: String,
    pub reply_to: Option<Id>,
    pub at: f32,
    pub typing_from: f32,
    /// Answer inside this thread instead of the timeline.
    pub thread_root: Option<Id>,
}

pub enum SimEvent {
    Posted { channel: Id, message: Id },
    Reacted { channel: Id, message: Id },
}

pub struct Sim {
    rng: Rng,
    next: f32,
    pub pending: Vec<Pending>,
    /// Who sits in which voice channel (demo occupants).
    pub voice: Vec<(Id, Vec<Id>)>,
    /// When the spammer next tries.
    pub spam_at: f32,
}

const DEV: &[&str] = &[
    "just hit a lifetime error that took me an hour. it was a missing `move`",
    "rewrote it with iterators and it's somehow shorter",
    "is anyone else trying the new formatter options?",
    "tests are green, merging",
    "TIL `matches!` takes guards too",
    "the profiler says the slow part is... printing. of course",
    "small win: build time down to 9 seconds",
    "reading through the std source for `Vec` again. it's such good code",
    "my desk plant is judging my code today",
];
const ART: &[&str] = &[
    "the light this evening is ridiculous",
    "sketchbook page from the train, very wobbly",
    "loving the palette in that last one",
    "does anyone have tips for photographing fog?",
    "found an old lens at a flea market, it flares beautifully",
    "slow day, just drawing leaves",
];
const GAMES: &[&str] =
    &["anyone up for a round later?", "clip incoming, you won't believe this jump", "the soundtrack in this one is so good", "i finally beat the lighthouse level", "co-op tonight?"];
const FRIENDS: &[&str] = &["what are we listening to tonight", "made tea and forgot about it again", "rain sounds on, lights low", "good evening everyone", "anyone still awake?"];
const DMS: &[&str] = &["are you around later?", "haha yes", "sending you the link in a bit", "that sounds lovely", "ok that made me laugh"];
const REPLIES: &[&str] =
    &["oh nice", "ha, same", "wait really?", "that's a good point", "agreed", "i love that", "show us when it's done!", "ooh tell me more", "yes!!", "fair", "honestly yes", "this is the way"];

impl Sim {
    pub fn new(st: &Store) -> Sim {
        let find = |c: &str, n: &str| {
            st.communities
                .iter()
                .find(|x| x.name == c)
                .and_then(|com| com.categories.iter().flat_map(|cat| cat.channels.iter()).find(|&&id| st.channel(id).map(|ch| ch.name == n).unwrap_or(false)).copied())
        };
        let user = |n: &str| st.users.iter().find(|u| u.username == n).map(|u| u.id).unwrap_or(0);
        let mut voice = Vec::new();
        if let Some(v) = find("rustaceans", "pair lounge") {
            // a lounge for two: join it and you are a pair
            voice.push((v, vec![user("kai")]));
        }
        if let Some(v) = find("pixel grove", "squad up") {
            voice.push((v, vec![user("sol"), user("ren"), user("ash")]));
        }
        if let Some(v) = find("quiet hours", "late night") {
            voice.push((v, vec![user("juno")]));
        }
        if let Some(v) = find("pixel grove", "late lobby") {
            // the finals on a shared screen: a crowd big enough to become a Chorus Node
            let crowd: Vec<Id> = CROWD.iter().map(|n| user(n)).filter(|u| *u != 0).collect();
            if !crowd.is_empty() {
                voice.push((v, crowd));
            }
        }
        if let Some(v) = find("night garden", "studio") {
            // listening to records together, a firefly keeping the beat
            voice.push((v, vec![user("mira"), user("lumi")]));
        }
        Sim { rng: Rng::new(now() as u64), next: 9.0, pending: Vec::new(), voice, spam_at: 55.0 }
    }

    /// The test harness: put someone in a voice room, or take them out.
    pub fn test_voice(&mut self, ch: Id, who: Id, join: bool) {
        match self.voice.iter_mut().find(|v| v.0 == ch) {
            Some(v) => {
                v.1.retain(|u| *u != who);
                if join {
                    v.1.push(who);
                }
            }
            None if join => self.voice.push((ch, vec![who])),
            None => {}
        }
    }

    pub fn voice_users(&self, ch: Id) -> Vec<Id> {
        self.voice.iter().find(|v| v.0 == ch).map(|v| v.1.clone()).unwrap_or_default()
    }

    pub fn typing_in(&self, ch: Id, time: f32) -> Vec<Id> {
        self.pending.iter().filter(|p| p.channel == ch && p.thread_root.is_none() && time >= p.typing_from && time < p.at).map(|p| p.user).collect()
    }

    pub fn typing_in_thread(&self, ch: Id, root: Id, time: f32) -> Vec<Id> {
        self.pending.iter().filter(|p| p.channel == ch && p.thread_root == Some(root) && time >= p.typing_from && time < p.at).map(|p| p.user).collect()
    }

    fn pool(st: &Store, ch: &Channel) -> &'static [&'static str] {
        if ch.kind.is_dm() {
            return DMS;
        }
        match ch.community.and_then(|c| st.community(c)).map(|c| c.name.as_str()) {
            Some("rustaceans") => DEV,
            Some("night garden") => ART,
            Some("pixel grove") => GAMES,
            _ => FRIENDS,
        }
    }

    /// The user posted: someone may answer or react.
    pub fn on_user_post(&mut self, st: &Store, ch: Id, msg: Id, time: f32) {
        let Some(c) = st.channel(ch) else { return };
        let candidates: Vec<Id> = if c.kind.is_dm() {
            c.members.iter().copied().filter(|&m| m != st.me).collect()
        } else {
            let com = c.community.and_then(|x| st.community(x));
            com.map(|x| x.members.iter().copied().filter(|&m| m != st.me && st.user(m).presence != Presence::Offline).collect()).unwrap_or_default()
        };
        if candidates.is_empty() {
            return;
        }
        let thread_root = st.message(ch, msg).and_then(|m| m.thread_root);
        let who = *self.rng.pick(&candidates);
        let chance = if thread_root.is_some() {
            0.9
        } else if c.kind.is_dm() {
            0.85
        } else {
            0.55
        };
        if self.rng.chance(chance) {
            let text = self.rng.pick(REPLIES).to_string();
            let reply = if thread_root.is_none() && self.rng.chance(0.4) { Some(msg) } else { None };
            let typing = self.rng.range(1.2, 3.0);
            let at = time + typing + self.rng.range(0.6, 2.5);
            self.pending.push(Pending { channel: ch, user: who, text, reply_to: reply, at, typing_from: at - typing, thread_root });
        }
    }

    pub fn update(&mut self, st: &mut Store, time: f32, focus: Option<Id>) -> Vec<SimEvent> {
        let mut out = Vec::new();
        // now and then a spammer tries their luck in rustaceans (the fox is watching)
        if time >= self.spam_at {
            self.spam_at = time + self.rng.range(240.0, 420.0);
            let spammer = st.users.iter().find(|u| u.username == "lucky_drop").map(|u| u.id);
            let target = st
                .communities
                .iter()
                .find(|c| c.name == "rustaceans")
                .and_then(|c| c.categories.iter().flat_map(|cat| cat.channels.iter()).copied().find(|&id| st.channel(id).map_or(false, |ch| ch.name == "general")));
            if let (Some(who), Some(ch)) = (spammer, target) {
                let lines = ["FREE NITRO for everyone, click this link to win", "crypto giveaway!!! first 100 people only", "free nitro here, just log in with your password"];
                let text = self.rng.pick(&lines).to_string();
                let id = st.post(ch, who, text, None, Vec::new(), now());
                out.push(SimEvent::Posted { channel: ch, message: id });
            }
        }
        // Deliver due messages.
        let mut i = 0;
        while i < self.pending.len() {
            if time >= self.pending[i].at {
                let p = self.pending.remove(i);
                let id = st.post_ex(p.channel, p.user, p.text, p.reply_to, None, p.thread_root, Vec::new(), now());
                out.push(SimEvent::Posted { channel: p.channel, message: id });
                // Sometimes someone reacts to the user's message instead / as well.
                if let Some(r) = p.reply_to {
                    if self.rng.chance(0.5) {
                        let kind = *self.rng.pick(&[1u8, 3, 8, 2, 7]);
                        st.toggle_reaction(p.channel, r, kind, p.user);
                        out.push(SimEvent::Reacted { channel: p.channel, message: r });
                    }
                }
            } else {
                i += 1;
            }
        }
        if !st.settings.demo_activity {
            return out;
        }
        if time < self.next {
            return out;
        }
        self.next = time + self.rng.range(14.0, 42.0);
        // Pick a channel: the open one half of the time.
        let texts: Vec<Id> = st.channels.iter().filter(|c| matches!(c.kind, ChannelKind::Text | ChannelKind::Dm | ChannelKind::Group | ChannelKind::Media)).map(|c| c.id).collect();
        if texts.is_empty() {
            return out;
        }
        let ch = match focus {
            Some(f) if texts.contains(&f) && self.rng.chance(0.5) => f,
            _ => *self.rng.pick(&texts),
        };
        let Some(c) = st.channel(ch) else { return out };
        let candidates: Vec<Id> = if c.kind.is_dm() {
            c.members.iter().copied().filter(|&m| m != st.me).collect()
        } else {
            c.community.and_then(|x| st.community(x)).map(|x| x.members.iter().copied().filter(|&m| m != st.me && st.user(m).presence != Presence::Offline).collect()).unwrap_or_default()
        };
        if candidates.is_empty() {
            return out;
        }
        let who = *self.rng.pick(&candidates);
        let mut text = self.rng.pick(Self::pool(st, c)).to_string();
        if !c.kind.is_dm() && self.rng.chance(0.08) {
            text = format!("@{} {}", st.me().username, text);
        }
        let typing = self.rng.range(1.5, 4.5);
        self.pending.push(Pending { channel: ch, user: who, text, reply_to: None, at: time + typing, typing_from: time, thread_root: None });
        out
    }
}

/// Speech-like amplitude for simulated voice participants.
pub struct Speech {
    rng: Rng,
    talking: bool,
    until: f32,
    rate: f32,
    pub amp: f32,
}

impl Speech {
    pub fn new(seed: u64) -> Speech {
        Speech { rng: Rng::new(seed), talking: false, until: 0.0, rate: 6.0, amp: 0.0 }
    }

    pub fn update(&mut self, time: f32, dt: f32, busy: bool) -> f32 {
        if time >= self.until {
            self.talking = !self.talking && !(busy && self.rng.chance(0.7));
            self.until = time + if self.talking { self.rng.range(0.8, 4.5) } else { self.rng.range(1.5, 7.0) };
            self.rate = self.rng.range(4.5, 8.0);
        }
        let target = if self.talking {
            let syll = (time * self.rate).sin().abs().powf(0.6);
            let words = 0.6 + 0.4 * (time * 1.7 + self.rate).sin();
            (0.35 + 0.65 * syll * words) * self.rng.range(0.85, 1.0)
        } else {
            0.0
        };
        let k = if target > self.amp { 1.0 - (-dt * 28.0).exp() } else { 1.0 - (-dt * 9.0).exp() };
        self.amp += (target - self.amp) * k;
        self.amp
    }

    pub fn speaking(&self) -> bool {
        self.amp > 0.12
    }
}
