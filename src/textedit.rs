//! Editable text with a caret, selection, word movement, clipboard and undo. Each
//! character remembers when it was typed so the composer can make letters bounce in.

/// Longest text an editor holds (a message, a name, a search).
pub const MAX_CHARS: usize = 8000;

use crate::platform::{Host, Key, Mods};
use crate::text::Layout;

#[derive(Clone, Debug, Default)]
pub struct TextEdit {
    pub chars: Vec<char>,
    pub born: Vec<f32>,
    pub cursor: usize,
    pub anchor: usize,
    undo: Vec<(Vec<char>, usize)>,
    pub last_edit: f32,
    /// Preferred caret x for vertical movement.
    goal_x: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EditResult {
    pub changed: bool,
    pub submit: bool,
    pub up_at_start: bool,
    pub escape: bool,
    pub moved: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl TextEdit {
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn set(&mut self, s: &str) {
        self.chars = s.chars().take(MAX_CHARS).collect();
        self.born = vec![-100.0; self.chars.len()];
        self.cursor = self.chars.len();
        self.anchor = self.cursor;
        self.goal_x = None;
    }

    pub fn clear(&mut self) {
        self.snapshot();
        self.chars.clear();
        self.born.clear();
        self.cursor = 0;
        self.anchor = 0;
    }

    fn snapshot(&mut self) {
        if self.undo.last().map(|u| u.0 != self.chars).unwrap_or(true) {
            self.undo.push((self.chars.clone(), self.cursor));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        if self.cursor == self.anchor {
            None
        } else {
            Some((self.cursor.min(self.anchor), self.cursor.max(self.anchor)))
        }
    }

    pub fn selected_text(&self) -> String {
        self.selection().map(|(a, b)| self.chars[a..b].iter().collect()).unwrap_or_default()
    }

    fn delete_range(&mut self, a: usize, b: usize) {
        self.chars.drain(a..b);
        self.born.drain(a..b);
        self.cursor = a;
        self.anchor = a;
    }

    pub fn delete_selection(&mut self) -> bool {
        if let Some((a, b)) = self.selection() {
            self.delete_range(a, b);
            true
        } else {
            false
        }
    }

    pub fn insert(&mut self, s: &str, time: f32) {
        self.delete_selection();
        // One splice (a huge paste stays fast), no control characters, and a hard cap.
        let room = MAX_CHARS.saturating_sub(self.chars.len());
        let new: Vec<char> = s.chars().filter(|&c| c == '\n' || c == '\t' || !c.is_control()).take(room).collect();
        let n = new.len();
        let at = self.cursor;
        self.chars.splice(at..at, new);
        self.born.splice(at..at, std::iter::repeat(time).take(n));
        self.cursor += n;
        self.anchor = self.cursor;
        self.last_edit = time;
        self.goal_x = None;
    }

    fn word_left(&self, mut i: usize) -> usize {
        while i > 0 && !is_word(self.chars[i - 1]) {
            i -= 1;
        }
        while i > 0 && is_word(self.chars[i - 1]) {
            i -= 1;
        }
        i
    }

    fn word_right(&self, mut i: usize) -> usize {
        let n = self.chars.len();
        while i < n && !is_word(self.chars[i]) {
            i += 1;
        }
        while i < n && is_word(self.chars[i]) {
            i += 1;
        }
        i
    }

    fn line_start(&self, i: usize) -> usize {
        let mut j = i;
        while j > 0 && self.chars[j - 1] != '\n' {
            j -= 1;
        }
        j
    }

    fn line_end(&self, i: usize) -> usize {
        let mut j = i;
        while j < self.chars.len() && self.chars[j] != '\n' {
            j += 1;
        }
        j
    }

    fn move_to(&mut self, i: usize, select: bool) {
        self.cursor = i.min(self.chars.len());
        if !select {
            self.anchor = self.cursor;
        }
    }

    /// Process this frame's keys and text. `layout` (if any) enables up/down by visual line.
    pub fn handle(&mut self, keys: &mut Vec<(Key, Mods, bool)>, text: &mut Vec<char>, host: &mut dyn Host, time: f32, multiline: bool, layout: Option<&Layout>) -> EditResult {
        let mut r = EditResult::default();
        let before = self.chars.clone();
        let before_cursor = (self.cursor, self.anchor);
        let mut consumed = Vec::new();
        for (idx, (key, m, _)) in keys.iter().enumerate() {
            let (key, m) = (*key, *m);
            let sel = m.shift;
            let mut used = true;
            match key {
                Key::Char('a') if m.ctrl => {
                    self.anchor = 0;
                    self.cursor = self.chars.len();
                }
                Key::Char('c') if m.ctrl => {
                    let t = self.selected_text();
                    if !t.is_empty() {
                        host.set_clipboard_text(&t);
                    }
                }
                Key::Char('x') if m.ctrl => {
                    let t = self.selected_text();
                    if !t.is_empty() {
                        host.set_clipboard_text(&t);
                        self.snapshot();
                        self.delete_selection();
                    }
                }
                Key::Char('v') if m.ctrl => {
                    if let Some(t) = host.clipboard_text() {
                        self.snapshot();
                        let t = if multiline { t } else { t.replace('\n', " ") };
                        self.insert(&t, time);
                    }
                }
                Key::Char('z') if m.ctrl => {
                    if let Some((c, cur)) = self.undo.pop() {
                        self.born = vec![-100.0; c.len()];
                        self.chars = c;
                        self.cursor = cur.min(self.chars.len());
                        self.anchor = self.cursor;
                    }
                }
                Key::Backspace => {
                    self.snapshot();
                    if !self.delete_selection() && self.cursor > 0 {
                        let a = if m.ctrl { self.word_left(self.cursor) } else { self.cursor - 1 };
                        self.delete_range(a, self.cursor);
                    }
                }
                Key::Delete => {
                    self.snapshot();
                    if !self.delete_selection() && self.cursor < self.chars.len() {
                        let b = if m.ctrl { self.word_right(self.cursor) } else { self.cursor + 1 };
                        let a = self.cursor;
                        self.delete_range(a, b);
                    }
                }
                Key::Left => {
                    let t = if !sel && self.selection().is_some() {
                        self.selection().unwrap().0
                    } else if m.ctrl {
                        self.word_left(self.cursor)
                    } else {
                        self.cursor.saturating_sub(1)
                    };
                    self.move_to(t, sel);
                    self.goal_x = None;
                }
                Key::Right => {
                    let t = if !sel && self.selection().is_some() {
                        self.selection().unwrap().1
                    } else if m.ctrl {
                        self.word_right(self.cursor)
                    } else {
                        (self.cursor + 1).min(self.chars.len())
                    };
                    self.move_to(t, sel);
                    self.goal_x = None;
                }
                Key::Home => {
                    let t = if m.ctrl { 0 } else { self.line_start(self.cursor) };
                    self.move_to(t, sel);
                }
                Key::End => {
                    let t = if m.ctrl { self.chars.len() } else { self.line_end(self.cursor) };
                    self.move_to(t, sel);
                }
                // A single-line field leaves Up and Down to the list under it.
                Key::Up | Key::Down if !multiline => used = false,
                Key::Up | Key::Down => {
                    let up = key == Key::Up;
                    match layout {
                        Some(l) if !l.lines.is_empty() && self.cursor < l.caret_x.len() => {
                            let line = l.caret_line[self.cursor] as usize;
                            if up && line == 0 {
                                if self.chars.is_empty() || self.cursor == 0 {
                                    r.up_at_start = true;
                                    used = self.chars.is_empty();
                                    if !used {
                                        self.move_to(0, sel);
                                        used = true;
                                    }
                                } else {
                                    self.move_to(0, sel);
                                }
                            } else if !up && line + 1 >= l.lines.len() {
                                let n = self.chars.len();
                                self.move_to(n, sel);
                            } else {
                                let gx = self.goal_x.unwrap_or(l.caret_x[self.cursor]);
                                let target = if up { line - 1 } else { line + 1 };
                                let y = l.lines[target].top + l.line_height * 0.5;
                                let i = l.hit(gx, y);
                                self.move_to(i, sel);
                                self.goal_x = Some(gx);
                            }
                        }
                        _ => {
                            if up {
                                if self.chars.is_empty() {
                                    r.up_at_start = true;
                                }
                                self.move_to(0, sel);
                            } else {
                                let n = self.chars.len();
                                self.move_to(n, sel);
                            }
                        }
                    }
                }
                Key::Enter => {
                    if multiline && (m.shift || m.ctrl && false) {
                        self.snapshot();
                        self.insert("\n", time);
                    } else {
                        r.submit = true;
                    }
                }
                Key::Escape => {
                    r.escape = true;
                    used = false;
                }
                Key::Tab => used = false,
                _ => used = false,
            }
            if used {
                consumed.push(idx);
            }
        }
        for idx in consumed.into_iter().rev() {
            keys.remove(idx);
        }
        if !text.is_empty() {
            let s: String = text.drain(..).filter(|c| !c.is_control() || *c == '\n').collect();
            if !s.is_empty() {
                if s.chars().any(|c| c == ' ') || self.chars.is_empty() {
                    self.snapshot();
                }
                self.insert(&s, time);
            }
        }
        r.changed = self.chars != before;
        r.moved = (self.cursor, self.anchor) != before_cursor;
        if r.changed {
            self.last_edit = time;
        }
        r
    }
}
