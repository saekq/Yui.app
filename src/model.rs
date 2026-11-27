//! Yui's data model: people, communities (spaces), channels, messages, saved items,
//! activity and settings. The store is the single source of truth for the client and
//! is persisted as JSON (see `persist.rs`).

#![allow(dead_code)]

pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    Idle,
    Dnd,
    Offline,
}

impl Presence {
    pub fn label(self) -> &'static str {
        match self {
            Presence::Online => "online",
            Presence::Idle => "idle",
            Presence::Dnd => "do not disturb",
            Presence::Offline => "offline",
        }
    }
    pub fn code(self) -> u8 {
        self as u8
    }
    pub fn from_code(c: u8) -> Presence {
        match c {
            0 => Presence::Online,
            1 => Presence::Idle,
            2 => Presence::Dnd,
            _ => Presence::Offline,
        }
    }
}

#[derive(Clone, Debug)]
pub struct User {
    pub id: Id,
    pub username: String,
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    pub status: String,
    pub presence: Presence,
    pub friend: bool,
    pub blocked: bool,
    pub request_in: bool,
    pub request_out: bool,
    pub since: i64,
    /// Optional profile picture: AVATAR_SIDE x AVATAR_SIDE grayscale, empty when unset.
    pub avatar: Vec<u8>,
}

/// Side of the stored profile picture thumbnail.
pub const AVATAR_SIDE: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelKind {
    Text,
    Voice,
    Announcement,
    Media,
    Dm,
    Group,
}

impl ChannelKind {
    pub fn code(self) -> u8 {
        self as u8
    }
    pub fn from_code(c: u8) -> ChannelKind {
        match c {
            1 => ChannelKind::Voice,
            2 => ChannelKind::Announcement,
            3 => ChannelKind::Media,
            4 => ChannelKind::Dm,
            5 => ChannelKind::Group,
            _ => ChannelKind::Text,
        }
    }
    pub fn is_dm(self) -> bool {
        matches!(self, ChannelKind::Dm | ChannelKind::Group)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendState {
    Sent,
    Sending,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Reaction {
    pub kind: u8,
    pub users: Vec<Id>,
}

#[derive(Clone, Debug)]
pub struct Attachment {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub w: u32,
    pub h: u32,
    pub image: bool,
    /// A picture that arrived as a bud has been opened (it stays open after that).
    pub opened: bool,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: Id,
    pub author: Id,
    pub ts: i64,
    pub text: String,
    pub edited: bool,
    pub reply_to: Option<Id>,
    pub reactions: Vec<Reaction>,
    pub attachments: Vec<Attachment>,
    pub pinned: bool,
    pub state: SendState,
    /// This message lives in the thread of that root message, not in the timeline.
    pub thread_root: Option<Id>,
    /// A quoted message, embedded in this one: (channel, message).
    pub quote: Option<(Id, Id)>,
    /// Unix time after which this message disappears (0 = it stays).
    pub expires_at: i64,
    /// What else it is, as a short tag: "roll:2d6+1:9:4,4" (a dice roll), "sticker:2"
    /// (a sticker), "as:Name" (said as a persona), "bit" (bitten apart by the fox).
    /// Tags are joined by '|'. Empty for a plain message.
    pub extra: String,
}

impl Message {
    pub fn new(id: Id, author: Id, ts: i64, text: String) -> Message {
        Message {
            id,
            author,
            ts,
            text,
            edited: false,
            reply_to: None,
            reactions: Vec::new(),
            attachments: Vec::new(),
            pinned: false,
            state: SendState::Sent,
            thread_root: None,
            quote: None,
            expires_at: 0,
            extra: String::new(),
        }
    }

    /// The value of one of its extra tags ("roll", "sticker", "as").
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.extra.split('|').find_map(|t| t.strip_prefix(key).and_then(|r| r.strip_prefix(':')))
    }
}

/// Choices for disappearing messages, in seconds (0 = off).
pub const DISAPPEAR_CHOICES: [u32; 5] = [0, 300, 3600, 86400, 604800];

pub fn disappear_label(secs: u32) -> &'static str {
    match secs {
        0 => "off",
        300 => "5 minutes",
        3600 => "1 hour",
        86400 => "1 day",
        _ => "1 week",
    }
}

#[derive(Clone, Debug)]
pub struct Channel {
    pub id: Id,
    pub community: Option<Id>,
    pub name: String,
    pub topic: String,
    pub kind: ChannelKind,
    pub messages: Vec<Message>,
    pub last_read: Id,
    pub members: Vec<Id>,
    pub muted: bool,
    /// New messages here disappear after this many seconds (0 = off).
    pub disappear: u32,
    /// Last read reply per thread: (root, last read message).
    pub thread_read: Vec<(Id, Id)>,
}

#[derive(Clone, Debug)]
pub struct Category {
    pub name: String,
    pub channels: Vec<Id>,
}

#[derive(Clone, Debug)]
pub struct Role {
    pub name: String,
    pub members: Vec<Id>,
}

#[derive(Clone, Debug)]
pub struct Community {
    pub id: Id,
    pub name: String,
    pub description: String,
    pub members: Vec<Id>,
    pub categories: Vec<Category>,
    pub roles: Vec<Role>,
    pub muted: bool,
    /// When you last went in (unix seconds). Weeks without a visit and its branch
    /// wilts into a dormant bud.
    pub last_visit: i64,
    /// The community's rules, agreed to once before going in.
    pub rules: Vec<String>,
    pub agreed: bool,
    /// The place's helpers, as spirits: `SPIRIT_WISP` (a moderation helper keeping
    /// watch over its busiest conversation), `SPIRIT_FIREFLY` (a music helper keeping
    /// the beat around its voice grove).
    pub spirits: u8,
}

pub const SPIRIT_WISP: u8 = 1;
pub const SPIRIT_FIREFLY: u8 = 2;

/// Unvisited this long, a community's branch is a dormant bud.
pub const DORMANT_AFTER: i64 = 14 * 86400;

impl Community {
    pub fn dormant(&self, now: i64) -> bool {
        self.last_visit > 0 && now - self.last_visit > DORMANT_AFTER
    }
}

#[derive(Clone, Debug)]
pub struct SavedItem {
    pub channel: Id,
    pub message: Id,
    pub ts: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    Mention,
    Reply,
    Reaction,
    FriendRequest,
}

impl ActivityKind {
    pub fn code(self) -> u8 {
        self as u8
    }
    pub fn from_code(c: u8) -> ActivityKind {
        match c {
            1 => ActivityKind::Reply,
            2 => ActivityKind::Reaction,
            3 => ActivityKind::FriendRequest,
            _ => ActivityKind::Mention,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Activity {
    pub id: Id,
    pub ts: i64,
    pub kind: ActivityKind,
    pub channel: Id,
    pub message: Id,
    pub user: Id,
    pub read: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notify {
    All,
    Mentions,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privacy {
    Everyone,
    Friends,
    Nobody,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub reduced_motion: bool,
    pub motion: f32,
    pub particle_density: f32,
    pub grass_density: f32,
    pub text_scale: f32,
    pub contrast: f32,
    pub texture: bool,
    pub stars: bool,
    pub frame: bool,
    /// What Yui plays (the music) is heard; off, it is muted.
    pub sounds: bool,
    pub demo_activity: bool,
    pub notify: Notify,
    pub mic_threshold: f32,
    pub push_to_talk: bool,
    pub noise_suppression: bool,
    pub echo_cancellation: bool,
    pub dm_from: Privacy,
    pub friend_requests: bool,
    pub show_presence: bool,
    pub low_power: bool,
    pub show_fps: bool,
    pub compact: bool,
    pub image_previews: u8,
    /// False until the first launch introduction has been completed.
    pub onboarded: bool,
    /// System wide shortcuts (for a Stream Deck or any macro pad).
    pub global_keys: bool,
    /// What the person's mouth and headphones do (see app::corner::Bind).
    pub bind_mouth: u8,
    pub bind_ears: u8,
    /// Every action's keys, inside Yui and anywhere (see binds.rs).
    pub binds: Vec<crate::binds::Bind>,
    /// Your star shows what you're doing (music playing, a game full screen).
    pub show_activity: bool,
    /// A Tenor or Giphy link shows its GIF (fetched from that site when it is seen).
    pub gif_links: bool,
    /// A GIPHY key of your own, for searching GIFs in the nest ("" none: only the
    /// GIFs already here). What is searched goes to GIPHY.
    pub giphy_key: String,
    /// Your own volume for some people (1 as they are), and people muted for you only.
    pub user_volume: Vec<(Id, f32)>,
    pub user_muted: Vec<Id>,
    /// The microphone and the speaker or headphones by name ("" the system's default).
    pub input_device: String,
    pub output_device: String,
    /// Sharing starts from a window instead of a whole display.
    pub share_window: bool,
    /// Everything Yui plays, together (0..1). Muted altogether: `sounds` off. (Yui makes
    /// no sounds of its own: what it plays is music.)
    pub volume: f32,
    /// Conversations in Lucid mode: their pictures bloom open at once.
    pub lucid_channels: Vec<Id>,
    /// Shared screens shown without their moss (only the picture).
    pub share_lucid: bool,
    /// Photosynthesis: the tree holds still to spare the computer (by choice), and
    /// does so by itself while a game or anything fills the screen.
    pub focus_mode: bool,
    pub auto_still: bool,
    /// Dormant vector mode: the world drawn as still lines (by choice), and by itself
    /// when frames stay slow.
    pub vector_mode: bool,
    pub auto_vector: bool,
    /// Your figure: what its dust is made of (0 fine dust, 1 shards, 2 nebula) and
    /// the shape of its star (0 star, 1 crescent, 2 crystal, 3 flower).
    pub familiar_texture: u8,
    pub star_shape: u8,
    /// Music played into a voice room from a file, how loud for you.
    pub music_volume: f32,
    /// The Ghost HUD over games (Alt+Y).
    pub hud: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            reduced_motion: false,
            motion: 1.0,
            particle_density: 1.0,
            grass_density: 1.0,
            text_scale: 1.0,
            contrast: 0.0,
            texture: true,
            stars: true,
            frame: true,
            sounds: true,
            demo_activity: true,
            notify: Notify::Mentions,
            mic_threshold: 0.25,
            push_to_talk: false,
            noise_suppression: true,
            echo_cancellation: true,
            dm_from: Privacy::Everyone,
            friend_requests: true,
            show_presence: true,
            low_power: false,
            show_fps: false,
            compact: false,
            image_previews: 0,
            onboarded: true,
            global_keys: true,
            bind_mouth: 1,
            bind_ears: 4,
            binds: crate::binds::defaults(),
            show_activity: true,
            gif_links: true,
            giphy_key: String::new(),
            user_volume: Vec::new(),
            user_muted: Vec::new(),
            input_device: String::new(),
            output_device: String::new(),
            share_window: false,
            volume: 1.0,
            lucid_channels: Vec::new(),
            share_lucid: false,
            focus_mode: false,
            auto_still: true,
            vector_mode: false,
            auto_vector: true,
            familiar_texture: 0,
            star_shape: 0,
            music_volume: 0.8,
            hud: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Store {
    pub me: Id,
    pub users: Vec<User>,
    pub communities: Vec<Community>,
    pub channels: Vec<Channel>,
    pub saved: Vec<SavedItem>,
    pub activity: Vec<Activity>,
    pub drafts: Vec<(Id, String)>,
    pub settings: Settings,
    /// Messages deleted for me only: (channel, message). Others still have them.
    pub hidden: std::collections::HashSet<(Id, Id)>,
    pub next_id: Id,
    /// Bumped on every change; views compare it to know when to refresh.
    pub version: u64,
    pub dirty: bool,
    /// The newer parts of the garden (see `Extra`).
    pub extra: Extra,
}

/// The newer parts of a garden: what each place keeps beyond its channels and roles,
/// your personas, and the fossils of places left. Older saves read as empty.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub places: Vec<PlaceExtra>,
    pub personas: Vec<Persona>,
    /// The persona you speak as (None: as yourself).
    pub persona: Option<usize>,
    pub fossils: Vec<Fossil>,
    /// The stickers on your Spore Vine (at most 25).
    pub stickers: Vec<Sticker>,
}

/// A sticker on the Spore Vine: its name, who first made it (the origin thread: it
/// can't be plucked back by them), the file it lives in (in the data folder's
/// stickers), and whether it moves.
#[derive(Clone, Debug, Default)]
pub struct Sticker {
    pub name: String,
    pub origin: Id,
    pub file: String,
    pub animated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PlaceExtra {
    pub community: Id,
    /// Its own emoji: (name typed between colons, the picture's path).
    pub emoji: Vec<(String, String)>,
    /// Roles that wear a small emblem (role name, emblem shape), and whether the role
    /// hangs on the tree as a fruit anyone may pick (reaction roles).
    pub emblems: Vec<(String, u8, bool)>,
    /// Words the fox bites (the AutoMod symbiote).
    pub banned: Vec<String>,
    /// What keepers did, newest last: the root system.
    pub audit: Vec<Audit>,
    /// The Weaver's threads: when this, do that.
    pub weaves: Vec<Weave>,
    /// Where the fox was planted (a conversation), if it was.
    pub fox: Option<Id>,
    /// Whether the jellyfish (the music symbiote) lives in its voice grove.
    pub jelly: bool,
}

#[derive(Clone, Debug)]
pub struct Audit {
    pub ts: i64,
    pub actor: Id,
    pub target: Id,
    /// What happened, in a few words ("quieted", "removed", "bit a message").
    pub what: String,
}

/// A thread on the Weaver's loom: a trigger, an optional condition, an action.
#[derive(Clone, Debug, Default)]
pub struct Weave {
    /// 0 someone joins the place, 1 someone joins voice, 2 a message contains words,
    /// 3 someone reacts.
    pub trigger: u8,
    /// The words for trigger 2.
    pub words: String,
    /// 0 send a message, 1 give a role, 2 delete the message, 3 quiet them.
    pub action: u8,
    /// The message to send (with {name} for who it was) or the role to give.
    pub text: String,
    /// Where to send it (0: where it happened).
    pub channel: Id,
}

#[derive(Clone, Debug)]
pub struct Persona {
    pub name: String,
    /// 0 a tall cloaked figure, 1 a small round one, 2 a winged one.
    pub shape: u8,
}

/// A place left, kept as an archive file in the data folder.
#[derive(Clone, Debug)]
pub struct Fossil {
    pub name: String,
    pub file: String,
    pub ts: i64,
}

impl Store {
    /// The newer parts of a place (empty when it has none yet).
    pub fn place(&self, community: Id) -> PlaceExtra {
        self.extra.places.iter().find(|p| p.community == community).cloned().unwrap_or(PlaceExtra { community, ..Default::default() })
    }

    pub fn place_mut(&mut self, community: Id) -> &mut PlaceExtra {
        if let Some(i) = self.extra.places.iter().position(|p| p.community == community) {
            return &mut self.extra.places[i];
        }
        self.extra.places.push(PlaceExtra { community, ..Default::default() });
        self.extra.places.last_mut().unwrap()
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Store {
    pub fn touch(&mut self) {
        self.version += 1;
        self.dirty = true;
    }

    pub fn new_id(&mut self) -> Id {
        self.next_id += 1;
        self.next_id
    }

    pub fn me(&self) -> &User {
        self.user(self.me)
    }

    pub fn user(&self, id: Id) -> &User {
        static UNKNOWN: std::sync::OnceLock<User> = std::sync::OnceLock::new();
        self.users.iter().find(|u| u.id == id).unwrap_or_else(|| {
            UNKNOWN.get_or_init(|| User {
                id: 0,
                username: "someone".into(),
                name: "someone".into(),
                pronouns: String::new(),
                bio: String::new(),
                status: String::new(),
                presence: Presence::Offline,
                friend: false,
                blocked: false,
                request_in: false,
                request_out: false,
                since: 0,
                avatar: Vec::new(),
            })
        })
    }

    pub fn user_mut(&mut self, id: Id) -> Option<&mut User> {
        self.users.iter_mut().find(|u| u.id == id)
    }

    pub fn user_by_name(&self, name: &str) -> Option<&User> {
        let n = name.to_lowercase();
        self.users.iter().find(|u| u.username.to_lowercase() == n || u.name.to_lowercase() == n)
    }

    pub fn channel(&self, id: Id) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == id)
    }

    pub fn channel_mut(&mut self, id: Id) -> Option<&mut Channel> {
        self.channels.iter_mut().find(|c| c.id == id)
    }

    pub fn community(&self, id: Id) -> Option<&Community> {
        self.communities.iter().find(|c| c.id == id)
    }

    pub fn community_mut(&mut self, id: Id) -> Option<&mut Community> {
        self.communities.iter_mut().find(|c| c.id == id)
    }

    /// Channels of a community in category order.
    /// Plant a new community of your own (a general room and a voice room to start).
    /// None when the grove is full: 25 communities per account at most.
    pub fn create_community(&mut self, name: &str) -> Option<Id> {
        if self.communities.len() >= crate::world::MAX_COMMUNITIES {
            return None;
        }
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string();
        if name.is_empty() {
            return None;
        }
        let id = self.new_id();
        let room = |s: &mut Store, n: &str, kind: ChannelKind| {
            let cid = s.new_id();
            s.channels.push(Channel {
                id: cid,
                community: Some(id),
                name: n.into(),
                topic: String::new(),
                kind,
                messages: Vec::new(),
                last_read: 0,
                members: Vec::new(),
                muted: false,
                disappear: 0,
                thread_read: Vec::new(),
            });
            cid
        };
        let general = room(self, "general", ChannelKind::Text);
        let lounge = room(self, "lounge", ChannelKind::Voice);
        let me = self.me;
        self.communities.push(Community {
            id,
            name,
            description: String::new(),
            members: vec![me],
            categories: vec![Category { name: "talk".into(), channels: vec![general] }, Category { name: "voice".into(), channels: vec![lounge] }],
            roles: Vec::new(),
            muted: false,
            last_visit: now(),
            rules: Vec::new(),
            agreed: true,
            spirits: 0,
        });
        self.touch();
        Some(id)
    }

    /// Leave a community: it and its conversations are gone from this computer.
    pub fn leave_community(&mut self, cid: Id) {
        let chans = self.community_channels(cid);
        self.channels.retain(|c| c.community != Some(cid) && !chans.contains(&c.id));
        self.communities.retain(|c| c.id != cid);
        self.hidden.retain(|(ch, _)| !chans.contains(ch));
        self.saved.retain(|s| !chans.contains(&s.channel));
        self.touch();
    }

    pub fn community_channels(&self, cid: Id) -> Vec<Id> {
        self.community(cid).map(|c| c.categories.iter().flat_map(|cat| cat.channels.iter().copied()).collect()).unwrap_or_default()
    }

    pub fn category_of(&self, ch: Id) -> Option<String> {
        let c = self.channel(ch)?;
        let com = self.community(c.community?)?;
        com.categories.iter().find(|cat| cat.channels.contains(&ch)).map(|cat| cat.name.clone())
    }

    /// DM / group channels, most recent first.
    pub fn dms(&self) -> Vec<Id> {
        let mut v: Vec<&Channel> = self.channels.iter().filter(|c| c.kind.is_dm()).collect();
        v.sort_by_key(|c| -c.messages.last().map(|m| m.ts).unwrap_or(0));
        v.iter().map(|c| c.id).collect()
    }

    pub fn friends(&self) -> Vec<Id> {
        let mut v: Vec<&User> = self.users.iter().filter(|u| u.friend && !u.blocked).collect();
        v.sort_by_key(|u| (u.presence.code(), u.name.clone()));
        v.iter().map(|u| u.id).collect()
    }

    pub fn dm_title(&self, ch: &Channel) -> String {
        if ch.kind == ChannelKind::Group && !ch.name.is_empty() {
            return ch.name.clone();
        }
        let others: Vec<String> = ch.members.iter().filter(|&&m| m != self.me).map(|&m| self.user(m).name.clone()).collect();
        if others.is_empty() {
            "notes to self".into()
        } else {
            others.join(", ")
        }
    }

    pub fn channel_title(&self, id: Id) -> String {
        match self.channel(id) {
            Some(c) if c.kind.is_dm() => self.dm_title(c),
            Some(c) => c.name.clone(),
            None => String::new(),
        }
    }

    pub fn dm_with(&mut self, user: Id) -> Id {
        let me = self.me;
        if let Some(c) = self.channels.iter().find(|c| c.kind == ChannelKind::Dm && c.members.contains(&user) && c.members.contains(&me)) {
            return c.id;
        }
        let id = self.new_id();
        self.channels.push(Channel {
            id,
            community: None,
            name: String::new(),
            topic: String::new(),
            kind: ChannelKind::Dm,
            messages: Vec::new(),
            last_read: 0,
            members: vec![me, user],
            muted: false,
            disappear: 0,
            thread_read: Vec::new(),
        });
        self.touch();
        id
    }

    pub fn is_mention(&self, m: &Message) -> bool {
        if m.author == self.me {
            return false;
        }
        let me = self.me();
        let t = m.text.to_lowercase();
        t.contains(&format!("@{}", me.username.to_lowercase())) || t.contains("@everyone")
    }

    /// After the user picks a new handle, keep earlier mentions of them pointing at them.
    pub fn rename_mentions(&mut self, old: &str, new: &str) {
        let from = format!("@{}", old.to_lowercase());
        let to = format!("@{new}");
        let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
        let fix = |text: &str| -> Option<String> {
            let lower = text.to_lowercase();
            // Only rewrite when lowercasing kept byte offsets (plain text, the usual case).
            if lower.len() != text.len() || !lower.contains(&from) {
                return None;
            }
            let mut out = String::with_capacity(text.len() + 8);
            let mut i = 0;
            while let Some(k) = lower[i..].find(&from) {
                let at = i + k;
                let end = at + from.len();
                let boundary = lower[end..].chars().next().map(|c| !is_name(c)).unwrap_or(true);
                out.push_str(&text[i..at]);
                if boundary {
                    out.push_str(&to);
                } else {
                    out.push_str(&text[at..end]);
                }
                i = end;
            }
            out.push_str(&text[i..]);
            Some(out)
        };
        for c in self.channels.iter_mut() {
            for m in c.messages.iter_mut() {
                if let Some(t) = fix(&m.text) {
                    m.text = t;
                }
            }
        }
        for d in self.drafts.iter_mut() {
            if let Some(t) = fix(&d.1) {
                d.1 = t;
            }
        }
        self.touch();
    }

    /// A message shown in the main timeline (not a thread reply, not deleted for me).
    pub fn in_timeline(&self, ch: Id, m: &Message) -> bool {
        m.thread_root.is_none() && !self.hidden.contains(&(ch, m.id))
    }

    pub fn unread(&self, ch: Id) -> usize {
        self.channel(ch).map(|c| c.messages.iter().rev().take_while(|m| m.id > c.last_read).filter(|m| m.author != self.me && self.in_timeline(ch, m)).count()).unwrap_or(0)
    }

    pub fn unread_mentions(&self, ch: Id) -> usize {
        self.channel(ch)
            .map(|c| c.messages.iter().rev().take_while(|m| m.id > c.last_read).filter(|m| self.in_timeline(ch, m) && (self.is_mention(m) || (c.kind.is_dm() && m.author != self.me))).count())
            .unwrap_or(0)
    }

    /// Every message in this conversation that mentions me, oldest first (timeline only).
    pub fn mentions_in(&self, ch: Id) -> Vec<Id> {
        self.channel(ch).map(|c| c.messages.iter().filter(|m| self.in_timeline(ch, m) && self.is_mention(m)).map(|m| m.id).collect()).unwrap_or_default()
    }

    // ---- threads

    pub fn thread(&self, ch: Id, root: Id) -> Vec<&Message> {
        self.channel(ch).map(|c| c.messages.iter().filter(|m| m.thread_root == Some(root) && !self.hidden.contains(&(ch, m.id))).collect()).unwrap_or_default()
    }

    pub fn thread_len(&self, ch: Id, root: Id) -> usize {
        self.channel(ch).map(|c| c.messages.iter().filter(|m| m.thread_root == Some(root) && !self.hidden.contains(&(ch, m.id))).count()).unwrap_or(0)
    }

    pub fn thread_unread(&self, ch: Id, root: Id) -> usize {
        let Some(c) = self.channel(ch) else { return 0 };
        let read = c.thread_read.iter().find(|t| t.0 == root).map(|t| t.1).unwrap_or(0);
        c.messages.iter().filter(|m| m.thread_root == Some(root) && m.id > read && m.author != self.me && !self.hidden.contains(&(ch, m.id))).count()
    }

    pub fn mark_thread_read(&mut self, ch: Id, root: Id) {
        let last = self.thread(ch, root).last().map(|m| m.id);
        let Some(last) = last else { return };
        if let Some(c) = self.channel_mut(ch) {
            match c.thread_read.iter_mut().find(|t| t.0 == root) {
                Some(t) if t.1 == last => return,
                Some(t) => t.1 = last,
                None => c.thread_read.push((root, last)),
            }
        }
        self.touch();
    }

    // ---- delete for me, disappearing messages

    pub fn hide(&mut self, ch: Id, msg: Id) {
        self.hidden.insert((ch, msg));
        self.saved.retain(|s| !(s.channel == ch && s.message == msg));
        self.touch();
    }

    pub fn set_disappear(&mut self, ch: Id, secs: u32) {
        if let Some(c) = self.channel_mut(ch) {
            c.disappear = secs;
        }
        self.touch();
    }

    /// Messages whose time is up: (channel, message).
    pub fn expired(&self, now: i64) -> Vec<(Id, Id)> {
        let mut out = Vec::new();
        for c in &self.channels {
            for m in &c.messages {
                if m.expires_at > 0 && m.expires_at <= now {
                    out.push((c.id, m.id));
                }
            }
        }
        out
    }

    /// Remove a message and everything that points at it (thread replies, saves, notes).
    pub fn remove_message(&mut self, ch: Id, msg: Id) {
        if let Some(c) = self.channel_mut(ch) {
            c.messages.retain(|m| m.id != msg && m.thread_root != Some(msg));
            c.thread_read.retain(|t| t.0 != msg);
        }
        self.saved.retain(|s| !(s.channel == ch && s.message == msg));
        self.activity.retain(|a| !(a.channel == ch && a.message == msg));
        self.hidden.remove(&(ch, msg));
        self.touch();
    }

    pub fn mark_read(&mut self, ch: Id) {
        let mut changed = false;
        if let Some(c) = self.channel_mut(ch) {
            if let Some(last) = c.messages.iter().rev().find(|m| m.thread_root.is_none()) {
                if c.last_read < last.id {
                    c.last_read = last.id;
                    changed = true;
                }
            }
        }
        if changed {
            for a in self.activity.iter_mut().filter(|a| a.channel == ch) {
                a.read = true;
            }
            self.touch();
        }
    }

    pub fn message(&self, ch: Id, msg: Id) -> Option<&Message> {
        self.channel(ch)?.messages.iter().find(|m| m.id == msg)
    }

    pub fn post(&mut self, ch: Id, author: Id, text: String, reply_to: Option<Id>, attachments: Vec<Attachment>, ts: i64) -> Id {
        self.post_ex(ch, author, text, reply_to, None, None, attachments, ts)
    }

    /// Post with every option: a reply reference, a quoted message, a thread to post in.
    #[allow(clippy::too_many_arguments)]
    pub fn post_ex(&mut self, ch: Id, author: Id, text: String, reply_to: Option<Id>, quote: Option<(Id, Id)>, thread_root: Option<Id>, attachments: Vec<Attachment>, ts: i64) -> Id {
        let id = self.new_id();
        let me = self.me;
        let mut msg = Message::new(id, author, ts, text);
        msg.reply_to = reply_to;
        msg.attachments = attachments;
        msg.quote = quote;
        msg.thread_root = thread_root;
        let timer = self.channel(ch).map(|c| c.disappear).unwrap_or(0);
        if timer > 0 {
            msg.expires_at = ts + timer as i64;
        }
        let mention = self.is_mention(&msg);
        let reply_to_me = reply_to.and_then(|r| self.message(ch, r)).map(|m| m.author == me && author != me).unwrap_or(false);
        if let Some(c) = self.channel_mut(ch) {
            c.messages.push(msg);
            if author == me && thread_root.is_none() {
                c.last_read = id;
            }
            if author == me {
                if let Some(root) = thread_root {
                    match c.thread_read.iter_mut().find(|t| t.0 == root) {
                        Some(t) => t.1 = id,
                        None => c.thread_read.push((root, id)),
                    }
                }
            }
        }
        if mention || reply_to_me {
            let aid = self.new_id();
            self.activity.push(Activity { id: aid, ts, kind: if reply_to_me { ActivityKind::Reply } else { ActivityKind::Mention }, channel: ch, message: id, user: author, read: false });
        }
        self.touch();
        id
    }

    pub fn edit(&mut self, ch: Id, msg: Id, text: String) {
        if let Some(m) = self.channel_mut(ch).and_then(|c| c.messages.iter_mut().find(|m| m.id == msg)) {
            if m.text != text {
                m.text = text;
                m.edited = true;
            }
        }
        self.touch();
    }

    pub fn delete(&mut self, ch: Id, msg: Id) {
        self.remove_message(ch, msg);
    }

    pub fn toggle_reaction(&mut self, ch: Id, msg: Id, kind: u8, user: Id) -> bool {
        let mut added = false;
        if let Some(m) = self.channel_mut(ch).and_then(|c| c.messages.iter_mut().find(|m| m.id == msg)) {
            match m.reactions.iter_mut().position(|r| r.kind == kind) {
                Some(i) => {
                    let r = &mut m.reactions[i];
                    if let Some(p) = r.users.iter().position(|&u| u == user) {
                        r.users.remove(p);
                    } else {
                        r.users.push(user);
                        added = true;
                    }
                    if r.users.is_empty() {
                        m.reactions.remove(i);
                    }
                }
                None => {
                    m.reactions.push(Reaction { kind, users: vec![user] });
                    added = true;
                }
            }
        }
        self.touch();
        added
    }

    pub fn toggle_pin(&mut self, ch: Id, msg: Id) {
        if let Some(m) = self.channel_mut(ch).and_then(|c| c.messages.iter_mut().find(|m| m.id == msg)) {
            m.pinned = !m.pinned;
        }
        self.touch();
    }

    pub fn is_saved(&self, ch: Id, msg: Id) -> bool {
        self.saved.iter().any(|s| s.channel == ch && s.message == msg)
    }

    pub fn toggle_saved(&mut self, ch: Id, msg: Id) -> bool {
        let saved = if let Some(i) = self.saved.iter().position(|s| s.channel == ch && s.message == msg) {
            self.saved.remove(i);
            false
        } else {
            self.saved.push(SavedItem { channel: ch, message: msg, ts: now() });
            true
        };
        self.touch();
        saved
    }

    pub fn draft(&self, ch: Id) -> String {
        self.drafts.iter().find(|d| d.0 == ch).map(|d| d.1.clone()).unwrap_or_default()
    }

    pub fn set_draft(&mut self, ch: Id, text: &str) {
        let old = self.draft(ch);
        if old == text {
            return;
        }
        self.drafts.retain(|d| d.0 != ch);
        if !text.trim().is_empty() {
            self.drafts.push((ch, text.to_string()));
        }
        self.dirty = true;
    }

    pub fn last_activity(&self, ch: Id) -> i64 {
        self.channel(ch).and_then(|c| c.messages.iter().rev().find(|m| m.thread_root.is_none())).map(|m| m.ts).unwrap_or(0)
    }

    pub fn shared_communities(&self, user: Id) -> Vec<String> {
        self.communities.iter().filter(|c| c.members.contains(&user) && c.members.contains(&self.me)).map(|c| c.name.clone()).collect()
    }

    pub fn unread_activity(&self) -> usize {
        self.activity.iter().filter(|a| !a.read).count() + self.users.iter().filter(|u| u.request_in).count()
    }
}
