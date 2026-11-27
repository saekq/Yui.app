//! Scripted runs for visual testing: feeds synthetic input at fixed time steps and
//! saves screenshots. Only compiled with `--features autotest` (the test harness);
//! a normal build contains an inert stub. Enabled with `YUI_AUTOTEST=<script>`;
//! screenshots go to `YUI_SHOT_DIR` (default `./shots`).
//!
//! Script commands (one per line, `#` comments):
//!   wait <seconds>            move <x> <y>          click <x> <y>
//!   down <x> <y>              up <x> <y>            wheel <notches> [x y]
//!   key <name> [ctrl] [shift] type <text...>        shot <name>
//!   resize <w> <h>            quit

#[cfg(feature = "autotest")]
use crate::platform::{Event, Key, Mods, MouseButton};

#[cfg(feature = "autotest")]
pub enum Step {
    Wait(f32),
    Ev(Vec<Event>),
    Shot(String),
    Quit,
}

#[cfg(feature = "autotest")]
pub struct AutoTest {
    steps: Vec<Step>,
    pub pc: usize,
    wait: f32,
    pub dir: String,
    pub pending_shot: Option<String>,
    pub done: bool,
}

#[cfg(feature = "autotest")]
fn key_from(name: &str) -> Key {
    match name {
        "enter" => Key::Enter,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "space" => Key::Space,
        s if s.len() == 1 => Key::Char(s.chars().next().unwrap()),
        s if s.starts_with("mouse") => Key::Mouse(s[5..].parse().unwrap_or(4)),
        s if s.starts_with('f') => Key::F(s[1..].parse().unwrap_or(1)),
        _ => Key::Other(0),
    }
}

#[cfg(feature = "autotest")]
impl AutoTest {
    pub fn from_env() -> Option<AutoTest> {
        let path = std::env::var("YUI_AUTOTEST").ok()?;
        let src = std::fs::read_to_string(&path).ok()?;
        let dir = std::env::var("YUI_SHOT_DIR").unwrap_or_else(|_| "shots".into());
        let _ = std::fs::create_dir_all(&dir);
        let mut steps = Vec::new();
        let scale: f32 = std::env::var("YUI_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.split_whitespace();
            let cmd = it.next().unwrap_or("");
            let rest: Vec<&str> = it.collect();
            let f = |i: usize| rest.get(i).and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0) * scale;
            match cmd {
                "wait" => steps.push(Step::Wait(rest.first().and_then(|s| s.parse().ok()).unwrap_or(0.5))),
                "move" => steps.push(Step::Ev(vec![Event::MouseMove { x: f(0), y: f(1) }])),
                "click" => steps.push(Step::Ev(vec![
                    Event::MouseMove { x: f(0), y: f(1) },
                    Event::MouseDown { button: MouseButton::Left, x: f(0), y: f(1) },
                    Event::MouseUp { button: MouseButton::Left, x: f(0), y: f(1) },
                ])),
                "rclick" => steps.push(Step::Ev(vec![
                    Event::MouseMove { x: f(0), y: f(1) },
                    Event::MouseDown { button: MouseButton::Right, x: f(0), y: f(1) },
                    Event::MouseUp { button: MouseButton::Right, x: f(0), y: f(1) },
                ])),
                "down" => steps.push(Step::Ev(vec![Event::MouseMove { x: f(0), y: f(1) }, Event::MouseDown { button: MouseButton::Left, x: f(0), y: f(1) }])),
                "up" => steps.push(Step::Ev(vec![Event::MouseMove { x: f(0), y: f(1) }, Event::MouseUp { button: MouseButton::Left, x: f(0), y: f(1) }])),
                "wheel" => {
                    let n: f32 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(-1.0);
                    let mut evs = Vec::new();
                    if rest.len() >= 3 {
                        evs.push(Event::MouseMove { x: f(1), y: f(2) });
                    }
                    evs.push(Event::Wheel { dx: 0.0, dy: n });
                    steps.push(Step::Ev(evs));
                }
                "key" => {
                    let k = key_from(rest.first().copied().unwrap_or(""));
                    let mods = Mods { ctrl: rest.contains(&"ctrl"), shift: rest.contains(&"shift"), alt: rest.contains(&"alt"), meta: false };
                    steps.push(Step::Ev(vec![Event::KeyDown { key: k, mods, repeat: false }, Event::KeyUp { key: k, mods }]));
                }
                "hold" => {
                    let k = key_from(rest.first().copied().unwrap_or(""));
                    let mods = Mods { ctrl: rest.contains(&"ctrl"), shift: rest.contains(&"shift"), alt: false, meta: false };
                    steps.push(Step::Ev(vec![Event::KeyDown { key: k, mods, repeat: false }]));
                }
                "release" => {
                    let k = key_from(rest.first().copied().unwrap_or(""));
                    steps.push(Step::Ev(vec![Event::KeyUp { key: k, mods: Mods::default() }]));
                }
                "type" => {
                    let text = line[4..].trim_start().to_string();
                    for c in text.chars() {
                        steps.push(Step::Ev(vec![Event::Text(c)]));
                        steps.push(Step::Wait(0.03));
                    }
                }
                "resize" => steps.push(Step::Ev(vec![Event::Resized { w: f(0) as u32, h: f(1) as u32, scale }])),
                "global" => {
                    // a system wide shortcut by its action's stored name: global mute
                    let name = rest.first().copied().unwrap_or("");
                    let id = crate::binds::ACTIONS.iter().position(|a| a.id == name).unwrap_or(0) as u32;
                    steps.push(Step::Ev(vec![Event::Global { id, down: rest.get(1) != Some(&"up") }]));
                }
                "drop" => steps.push(Step::Ev(vec![Event::DroppedFiles(rest.iter().map(std::path::PathBuf::from).collect())])),
                "world" => steps.push(Step::Ev(vec![Event::Test(rest.join(" "))])),
                "shot" => steps.push(Step::Shot(rest.first().copied().unwrap_or("shot").to_string())),
                "quit" => steps.push(Step::Quit),
                _ => eprintln!("autotest: unknown command {cmd}"),
            }
        }
        Some(AutoTest { steps, pc: 0, wait: 0.0, dir, pending_shot: None, done: false })
    }

    /// Advance by dt; returns events to inject this frame.
    pub fn tick(&mut self, dt: f32) -> Vec<Event> {
        let mut out = Vec::new();
        if self.wait > 0.0 {
            self.wait -= dt;
            return out;
        }
        while self.pc < self.steps.len() {
            match &self.steps[self.pc] {
                Step::Wait(s) => {
                    self.wait = *s;
                    self.pc += 1;
                    return out;
                }
                Step::Ev(evs) => {
                    out.extend(evs.iter().cloned());
                    self.pc += 1;
                    // Let each event batch land on its own frame.
                    return out;
                }
                Step::Shot(name) => {
                    self.pending_shot = Some(name.clone());
                    self.pc += 1;
                    return out;
                }
                Step::Quit => {
                    self.done = true;
                    self.pc += 1;
                    return out;
                }
            }
        }
        self.done = true;
        out
    }

    pub fn save_ppm(&self, name: &str, w: u32, h: u32, rgb: &[u8]) {
        let path = format!("{}/{}.ppm", self.dir, name);
        let mut data = format!("P6\n{} {}\n255\n", w, h).into_bytes();
        data.extend_from_slice(rgb);
        if let Err(e) = std::fs::write(&path, data) {
            eprintln!("autotest: cannot write {path}: {e}");
        }
    }
}

/// Without the `autotest` feature nothing here can read a script, inject input or
/// write a file: the type only exists so the app compiles the same way.
#[cfg(not(feature = "autotest"))]
pub struct AutoTest {
    pub pending_shot: Option<String>,
    pub done: bool,
}

#[cfg(not(feature = "autotest"))]
impl AutoTest {
    pub fn from_env() -> Option<AutoTest> {
        None
    }
    pub fn tick(&mut self, _dt: f32) -> Vec<crate::platform::Event> {
        Vec::new()
    }
    pub fn save_ppm(&mut self, _name: &str, _w: u32, _h: u32, _px: &[u8]) {}
}
