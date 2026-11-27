//! Message markdown: blocks (paragraphs, quotes, lists, fenced code) and inline styles
//! (**bold**, *italic*, ~~strike~~, `code`, ||spoilers||, links, @mentions).

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub spoiler: Option<u16>,
    pub link: Option<String>,
    pub mention: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Vec<Inline>),
    Quote(Vec<Inline>),
    Bullet(Vec<Inline>),
    Numbered(u32, Vec<Inline>),
    Code { lang: String, text: String },
}

pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut quote: Vec<String> = Vec::new();
    let mut spoiler_id = 0u16;
    let lines: Vec<&str> = text.split('\n').collect();
    let mut i = 0;
    let flush = |para: &mut Vec<String>, quote: &mut Vec<String>, blocks: &mut Vec<Block>, sid: &mut u16| {
        if !para.is_empty() {
            blocks.push(Block::Para(inline(&para.join("\n"), sid)));
            para.clear();
        }
        if !quote.is_empty() {
            blocks.push(Block::Quote(inline(&quote.join("\n"), sid)));
            quote.clear();
        }
    };
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if let Some(lang) = t.strip_prefix("```") {
            flush(&mut para, &mut quote, &mut blocks, &mut spoiler_id);
            let mut code = Vec::new();
            // Single-line fence: ```code```
            if lang.ends_with("```") && lang.len() > 3 {
                blocks.push(Block::Code { lang: String::new(), text: lang[..lang.len() - 3].to_string() });
                i += 1;
                continue;
            }
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            i += 1;
            blocks.push(Block::Code { lang: lang.trim().to_string(), text: code.join("\n") });
            continue;
        }
        if let Some(q) = t.strip_prefix("> ").or_else(|| if t == ">" { Some("") } else { None }) {
            if !para.is_empty() {
                blocks.push(Block::Para(inline(&para.join("\n"), &mut spoiler_id)));
                para.clear();
            }
            quote.push(q.to_string());
            i += 1;
            continue;
        }
        if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut para, &mut quote, &mut blocks, &mut spoiler_id);
            blocks.push(Block::Bullet(inline(b, &mut spoiler_id)));
            i += 1;
            continue;
        }
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && t[digits.len()..].starts_with(". ") {
            flush(&mut para, &mut quote, &mut blocks, &mut spoiler_id);
            blocks.push(Block::Numbered(digits.parse().unwrap_or(1), inline(&t[digits.len() + 2..], &mut spoiler_id)));
            i += 1;
            continue;
        }
        if !quote.is_empty() {
            blocks.push(Block::Quote(inline(&quote.join("\n"), &mut spoiler_id)));
            quote.clear();
        }
        para.push(line.to_string());
        i += 1;
    }
    flush(&mut para, &mut quote, &mut blocks, &mut spoiler_id);
    // Drop empty paragraphs produced by blank lines at the edges.
    blocks.retain(|b| !matches!(b, Block::Para(v) if v.iter().all(|s| s.text.trim().is_empty())));
    blocks
}

fn find(chars: &[char], from: usize, pat: &[char]) -> Option<usize> {
    if pat.is_empty() || chars.len() < pat.len() {
        return None;
    }
    (from..=chars.len() - pat.len()).find(|&i| chars[i..i + pat.len()] == *pat)
}

pub fn inline(text: &str, spoiler_id: &mut u16) -> Vec<Inline> {
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<Inline> = Vec::new();
    let mut cur = Inline::default();
    let mut buf = String::new();
    let mut i = 0;
    let push = |out: &mut Vec<Inline>, cur: &Inline, buf: &mut String| {
        if !buf.is_empty() {
            let mut s = cur.clone();
            s.text = std::mem::take(buf);
            out.push(s);
        }
    };
    while i < c.len() {
        let ch = c[i];
        // Inline code: no further parsing inside.
        if ch == '`' {
            if let Some(end) = find(&c, i + 1, &['`']) {
                push(&mut out, &cur, &mut buf);
                let mut s = cur.clone();
                s.code = true;
                s.text = c[i + 1..end].iter().collect();
                out.push(s);
                i = end + 1;
                continue;
            }
        }
        let two = if i + 1 < c.len() { Some((c[i], c[i + 1])) } else { None };
        match two {
            Some(('*', '*')) if cur.bold || find(&c, i + 2, &['*', '*']).is_some() => {
                push(&mut out, &cur, &mut buf);
                cur.bold = !cur.bold;
                i += 2;
                continue;
            }
            Some(('~', '~')) if cur.strike || find(&c, i + 2, &['~', '~']).is_some() => {
                push(&mut out, &cur, &mut buf);
                cur.strike = !cur.strike;
                i += 2;
                continue;
            }
            Some(('|', '|')) if cur.spoiler.is_some() || find(&c, i + 2, &['|', '|']).is_some() => {
                push(&mut out, &cur, &mut buf);
                if cur.spoiler.is_some() {
                    cur.spoiler = None;
                } else {
                    *spoiler_id += 1;
                    cur.spoiler = Some(*spoiler_id);
                }
                i += 2;
                continue;
            }
            _ => {}
        }
        if ch == '*' && (cur.italic || find(&c, i + 1, &['*']).is_some()) && !(i + 1 < c.len() && c[i + 1] == ' ' && !cur.italic) {
            push(&mut out, &cur, &mut buf);
            cur.italic = !cur.italic;
            i += 1;
            continue;
        }
        let at_word_start = i == 0 || c[i - 1].is_whitespace() || c[i - 1] == '(';
        if at_word_start && (c[i..].starts_with(&['h', 't', 't', 'p', 's', ':', '/', '/']) || c[i..].starts_with(&['h', 't', 't', 'p', ':', '/', '/'])) {
            push(&mut out, &cur, &mut buf);
            let mut end = i;
            while end < c.len() && !c[end].is_whitespace() {
                end += 1;
            }
            // Trailing punctuation is not part of the link.
            while end > i && matches!(c[end - 1], '.' | ',' | ')' | '!' | '?' | ';' | ':') {
                end -= 1;
            }
            let url: String = c[i..end].iter().collect();
            let mut s = cur.clone();
            s.link = Some(url.clone());
            s.text = url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
            out.push(s);
            i = end;
            continue;
        }
        if ch == '@' && at_word_start && i + 1 < c.len() && (c[i + 1].is_alphanumeric()) {
            push(&mut out, &cur, &mut buf);
            let mut end = i + 1;
            while end < c.len() && (c[end].is_alphanumeric() || c[end] == '_' || c[end] == '.') {
                end += 1;
            }
            while end > i + 1 && c[end - 1] == '.' {
                end -= 1;
            }
            let name: String = c[i + 1..end].iter().collect();
            let mut s = cur.clone();
            s.mention = Some(name.to_lowercase());
            s.text = format!("@{name}");
            out.push(s);
            i = end;
            continue;
        }
        buf.push(ch);
        i += 1;
    }
    push(&mut out, &cur, &mut buf);
    out
}

/// Plain text with markdown markers removed (for previews, search snippets).
pub fn plain(text: &str) -> String {
    let mut sid = 0;
    let mut out = String::new();
    for b in parse(text) {
        if !out.is_empty() {
            out.push(' ');
        }
        match b {
            Block::Code { text, .. } => out.push_str(&text.replace('\n', " ")),
            Block::Para(v) | Block::Quote(v) | Block::Bullet(v) | Block::Numbered(_, v) => {
                for s in v {
                    if s.spoiler.is_some() {
                        out.push_str("spoiler");
                    } else {
                        out.push_str(&s.text.replace('\n', " "));
                    }
                }
            }
        }
    }
    let _ = &mut sid;
    out
}
