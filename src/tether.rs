//! The web tether: a friend on a phone joins one conversation from a browser, no app,
//! no account. Until Yui has a server this works on the same Wi-Fi: while a tether is
//! open Yui listens on the local network (and only then), behind a long random token
//! in the link. The phone gets one small page (in Yui's own type, served from here)
//! that shows the conversation and sends into it; nothing else is answered.
//!
//! The same small server carries a parent's consent for the thorny gate: a page with
//! one question and one answer.
//!
//! Everything a phone sends is checked before it is believed: one request at a time,
//! short time limits, small sizes, only the exact paths below, the token compared in
//! constant time, and the page builds its text with textContent (never as HTML).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the tether is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    /// A conversation, for friends on phones.
    Chat,
    /// A parent's yes for someone young (their name).
    Consent(String),
}

#[derive(Default)]
pub struct Shared {
    pub title: String,
    /// The conversation's last messages: (id, who, what).
    pub messages: Vec<(u64, String, String)>,
    /// Sent from phones and not yet posted: (their name, what).
    pub inbox: Vec<(String, String)>,
    /// Who has been here, and when last.
    pub guests: Vec<(String, Instant)>,
    /// A parent said yes.
    pub consent: bool,
}

pub struct Tether {
    pub token: String,
    pub url: String,
    pub mode: Mode,
    pub shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Tether {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// This computer's address on the local network (no packet is sent to find it).
fn lan_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .ok()
        .filter(|ip| ip != "0.0.0.0")
        .unwrap_or_else(|| "127.0.0.1".into())
}

impl Tether {
    /// Open a tether: listen on the local network and make the link.
    pub fn start(title: &str, mode: Mode) -> Option<Tether> {
        let mut raw = [0u8; 18];
        if !crate::platform::os_random(&mut raw) {
            return None;
        }
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let listener = (7790..7800).find_map(|p| TcpListener::bind(("0.0.0.0", p)).ok())?;
        let port = listener.local_addr().ok()?.port();
        listener.set_nonblocking(true).ok()?;
        let prefix = match mode {
            Mode::Chat => "t",
            Mode::Consent(_) => "c",
        };
        let url = format!("http://{}:{port}/{prefix}/{token}", lan_ip());
        let shared = Arc::new(Mutex::new(Shared { title: title.to_string(), ..Default::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let (sh, st, tk, md) = (shared.clone(), stop.clone(), token.clone(), mode.clone());
        std::thread::Builder::new()
            .name("yui-tether".into())
            .spawn(move || {
                while !st.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((s, _)) => {
                            let _ = serve(s, &tk, &md, &sh);
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(60)),
                    }
                }
            })
            .ok()?;
        Some(Tether { token, url, mode, shared, stop })
    }
}

/// Equal without telling, by how long it took, how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// %xx and + decoded, as text without control characters, at most `max` characters.
pub fn decode(s: &str, max: usize) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string()
}

/// Someone on a phone was just here.
fn seen(guests: &mut Vec<(String, Instant)>, name: &str) {
    if let Some(g) = guests.iter_mut().find(|g| g.0 == name) {
        g.1 = Instant::now();
    } else if guests.len() < 32 {
        guests.push((name.to_string(), Instant::now()));
    }
}

fn field<'a>(form: &'a str, key: &str) -> Option<&'a str> {
    form.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

fn json_str(s: &str) -> String {
    crate::json::to_string(&crate::json::J::Str(s.to_string()))
}

fn respond(s: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; font-src 'self'\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)
}

/// One request, answered (or not).
fn serve(mut s: TcpStream, token: &str, mode: &Mode, shared: &Arc<Mutex<Shared>>) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if buf.len() > 8192 {
            return respond(&mut s, "431 Too Large", "text/plain", b"");
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let len: usize = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse().ok()).unwrap_or(0);
    if len > 4096 {
        return respond(&mut s, "413 Too Large", "text/plain", b"");
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let prefix = match mode {
        Mode::Chat => "/t/",
        Mode::Consent(_) => "/c/",
    };
    let Some(rest) = path.strip_prefix(prefix) else { return respond(&mut s, "404 Not Found", "text/plain", b"") };
    let (tok, sub) = rest.split_once('/').map(|(a, b)| (a, b)).unwrap_or((rest, ""));
    if !same(tok, token) {
        return respond(&mut s, "404 Not Found", "text/plain", b"");
    }
    match (mode, method, sub) {
        (_, "GET", "font") => respond(&mut s, "200 OK", "font/ttf", crate::font::regular_file()),
        (Mode::Chat, "GET", "") => respond(&mut s, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        (Mode::Chat, "GET", "poll") => {
            let after: u64 = field(query, "after").and_then(|v| v.parse().ok()).unwrap_or(0);
            let me = decode(field(query, "me").unwrap_or(""), 24);
            let body = {
                let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                if !me.is_empty() {
                    seen(&mut sh.guests, &me);
                }
                let msgs: Vec<String> = sh.messages.iter().filter(|m| m.0 > after).map(|m| format!("{{\"id\":{},\"a\":{},\"t\":{}}}", m.0, json_str(&m.1), json_str(&m.2))).collect();
                format!("{{\"title\":{},\"messages\":[{}]}}", json_str(&sh.title), msgs.join(","))
            };
            respond(&mut s, "200 OK", "application/json", body.as_bytes())
        }
        (Mode::Chat, "POST", "send") => {
            let form = String::from_utf8_lossy(&body).to_string();
            let name = decode(field(&form, "name").unwrap_or(""), 24);
            let text = decode(field(&form, "text").unwrap_or(""), 500);
            if name.is_empty() || text.is_empty() {
                return respond(&mut s, "400 Bad Request", "text/plain", b"");
            }
            {
                let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                if sh.inbox.len() < 64 {
                    sh.inbox.push((name.clone(), text));
                }
                seen(&mut sh.guests, &name);
            }
            respond(&mut s, "204 No Content", "text/plain", b"")
        }
        (Mode::Consent(child), "GET", "") => {
            let page = CONSENT.replace("{child}", &child.replace(['<', '>', '&', '"', '\''], ""));
            respond(&mut s, "200 OK", "text/html; charset=utf-8", page.as_bytes())
        }
        (Mode::Consent(_), "POST", "yes") => {
            shared.lock().unwrap_or_else(|e| e.into_inner()).consent = true;
            respond(&mut s, "204 No Content", "text/plain", b"")
        }
        _ => respond(&mut s, "404 Not Found", "text/plain", b""),
    }
}

/// The phone's page: the conversation in Yui's grey, a little tree of dots at the
/// top, and a line to write on.
const PAGE: &str = r##"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>yui</title><style>
@font-face{font-family:Supreme;src:url("font") format("truetype")}
html,body{margin:0;background:#29292d;color:#d6d6da;font-family:Supreme,sans-serif}
canvas{display:block;width:100%;height:150px}
h1{font-weight:300;font-size:22px;margin:4px 18px 10px}
#log{padding:0 18px 96px}
.m{margin:14px 0}.n{color:#8d8d95;font-size:12px;margin-bottom:2px}.t{font-size:15px;line-height:1.45;white-space:pre-wrap;overflow-wrap:anywhere}
form{position:fixed;left:0;right:0;bottom:0;background:#29292d;padding:10px 14px 14px;display:flex;gap:8px}
input{min-width:0;background:transparent;border:0;border-bottom:1px dotted #8d8d95;color:#f2f2f4;font:inherit;font-size:16px;padding:8px 2px;outline:none}
#nm{flex:0 0 84px}#tx{flex:1}
button{background:transparent;border:1px solid #8d8d95;color:#f2f2f4;border-radius:16px;padding:6px 14px;font:inherit}
</style></head><body><canvas id="c"></canvas><h1 id="h"></h1><div id="log"></div>
<form id="f"><input id="nm" placeholder="your name" maxlength="24" autocomplete="nickname"><input id="tx" placeholder="write something" maxlength="500" autocomplete="off"><button>send</button></form>
<script>
var base=location.pathname.replace(/\/$/,""),last=0,c=document.getElementById("c"),x=c.getContext("2d");
function tree(){var w=c.width=c.clientWidth*2,h=c.height=300;x.fillStyle="#c8c8cc";var s=Date.now()/4000;
for(var i=0;i<2600;i++){var a=Math.random()*6.283,r=Math.sqrt(Math.random()),cx=w/2+Math.cos(a)*r*w*0.16+Math.sin(s+i)*0.6,cy=h*0.42+Math.sin(a)*r*h*0.3;x.globalAlpha=0.3+0.7*(1-r);x.fillRect(cx,cy,1.6,1.6)}
x.globalAlpha=0.8;for(var j=0;j<70;j++){x.fillRect(w/2+Math.sin(j*0.3)*0.8,h*0.6+j*1.6,2,2)}}
tree();
function add(m){var e=document.createElement("div");e.className="m";var a=document.createElement("div");a.className="n";a.textContent=m.a;var t=document.createElement("div");t.className="t";t.textContent=m.t;e.appendChild(a);e.appendChild(t);document.getElementById("log").appendChild(e);last=Math.max(last,m.id)}
function poll(){fetch(base+"/poll?after="+last+"&me="+encodeURIComponent(document.getElementById("nm").value.trim())).then(function(r){return r.json()}).then(function(d){document.getElementById("h").textContent=d.title;d.messages.forEach(add);if(d.messages.length){window.scrollTo(0,document.body.scrollHeight)}}).catch(function(){}).then(function(){setTimeout(poll,2000)})}
document.getElementById("f").onsubmit=function(e){e.preventDefault();var n=document.getElementById("nm").value.trim(),tx=document.getElementById("tx"),t=tx.value.trim();if(!n){document.getElementById("nm").focus();return}if(!t)return;
fetch(base+"/send",{method:"POST",headers:{"Content-Type":"application/x-www-form-urlencoded"},body:"name="+encodeURIComponent(n)+"&text="+encodeURIComponent(t)}).then(function(){tx.value=""})};
poll();
</script></body></html>"##;

/// The page a parent sees: one question, one answer.
const CONSENT: &str = r##"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>yui</title><style>
@font-face{font-family:Supreme;src:url("font") format("truetype")}
html,body{margin:0;background:#29292d;color:#d6d6da;font-family:Supreme,sans-serif}
main{max-width:420px;margin:18vh auto 0;padding:0 24px}
h1{font-weight:300;font-size:24px}p{font-size:15px;line-height:1.5;color:#a8a8b0}
button{background:transparent;border:1px solid #d6d6da;color:#f2f2f4;border-radius:18px;padding:8px 18px;font:inherit;font-size:15px;margin-top:12px}
</style></head><body><main><h1>{child} wants to start a garden in Yui</h1>
<p>Yui is a place to talk with friends and communities, on this computer. Where you live, someone this young needs a parent to agree before it grows.</p>
<button id="y">I agree</button><p id="d"></p></main><script>
document.getElementById("y").onclick=function(){fetch(location.pathname.replace(/\/$/,"")+"/yes",{method:"POST"}).then(function(){document.getElementById("y").remove();document.getElementById("d").textContent="Thank you. The garden is growing."})};
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(url_path: &str, port: u16, method: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!("{method} {url_path} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nContent-Type: application/x-www-form-urlencoded\r\n\r\n{body}", body.len());
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn form_text_decodes_safely() {
        assert_eq!(decode("hello+there%21", 50), "hello there!");
        assert_eq!(decode("a%0Ab", 50), "a\nb");
        assert_eq!(decode("%zz%", 50), "%zz%");
        assert_eq!(decode("x%00y", 50), "xy");
        assert_eq!(decode("long", 2), "lo");
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
    }

    #[test]
    fn only_the_token_gets_an_answer() {
        let t = Tether::start("general", Mode::Chat).expect("listens");
        let port: u16 = t.url.rsplit(':').next().unwrap().split('/').next().unwrap().parse().unwrap();
        t.shared.lock().unwrap().messages.push((5, "mira".into(), "<b>hi</b> \"there\"".into()));
        assert!(ask("/t/wrongtoken", port, "GET", "").starts_with("HTTP/1.1 404"));
        assert!(ask("/", port, "GET", "").starts_with("HTTP/1.1 404"));
        let page = ask(&format!("/t/{}", t.token), port, "GET", "");
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("textContent"));
        let poll = ask(&format!("/t/{}/poll?after=0&me=sam", t.token), port, "GET", "");
        assert!(poll.contains("\\\"there\\\"") && poll.contains("mira"));
        let sent = ask(&format!("/t/{}/send", t.token), port, "POST", "name=sam&text=hello%20yui");
        assert!(sent.starts_with("HTTP/1.1 204"));
        let sh = t.shared.lock().unwrap();
        assert_eq!(sh.inbox, vec![("sam".to_string(), "hello yui".to_string())]);
        assert!(sh.guests.iter().any(|g| g.0 == "sam"));
    }
}
