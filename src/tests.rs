//! Unit tests for the parts that read untrusted input.

use crate::image;
use crate::json;
use crate::platform::safe_web_url;

#[test]
fn web_links_are_reencoded_or_refused() {
    assert_eq!(safe_web_url("https://rust-lang.org/learn").as_deref(), Some("https://rust-lang.org/learn"));
    assert_eq!(safe_web_url("HTTPS://example.com/a b").as_deref(), Some("https://example.com/a%20b"));
    assert_eq!(safe_web_url("https://x.io/\" --flag").as_deref(), Some("https://x.io/%22%20--flag"));
    assert_eq!(safe_web_url("https://x.io/é").as_deref(), Some("https://x.io/%C3%A9"));
    assert!(safe_web_url("file:///C:/Windows/system32/calc.exe").is_none());
    assert!(safe_web_url("javascript:alert(1)").is_none());
    assert!(safe_web_url("https://").is_none());
    assert!(safe_web_url("https:///etc/passwd").is_none());
}

#[test]
fn json_survives_hostile_input() {
    let deep = "[".repeat(5000);
    assert!(json::parse(&deep).is_err());
    assert!(json::parse("{\"a\":").is_err());
    assert!(json::parse("\"\\u12").is_err());
    let v = json::J::Num(f64::NAN);
    assert_eq!(json::to_string(&v), "0");
    let inf = json::parse("1e999").unwrap();
    assert_eq!(inf.i64(), i64::MAX);
}

fn bmp(w: i32, h: i32, bpp: u16, payload: usize) -> Vec<u8> {
    let mut d = vec![0u8; 54 + payload];
    d[0] = b'B';
    d[1] = b'M';
    d[10..14].copy_from_slice(&54u32.to_le_bytes());
    d[14..18].copy_from_slice(&40u32.to_le_bytes());
    d[18..22].copy_from_slice(&w.to_le_bytes());
    d[22..26].copy_from_slice(&h.to_le_bytes());
    d[28..30].copy_from_slice(&bpp.to_le_bytes());
    d
}

fn decode(bytes: &[u8]) -> Option<crate::platform::RgbaImage> {
    let p = std::env::temp_dir().join(format!("yui-test-{}-{}.bin", std::process::id(), bytes.len()));
    std::fs::write(&p, bytes).unwrap();
    let r = image::load_basic(&p);
    let _ = std::fs::remove_file(&p);
    r
}

#[test]
fn image_decoders_reject_lies() {
    // A real 2x2 image decodes.
    let ok = decode(&bmp(2, 2, 24, 16)).unwrap();
    assert_eq!((ok.w, ok.h, ok.px.len()), (2, 2, 16));
    // Sizes that would overflow or need more data than the file holds are refused.
    assert!(decode(&bmp(-5, 2, 24, 16)).is_none());
    assert!(decode(&bmp(2, i32::MIN, 24, 16)).is_none());
    assert!(decode(&bmp(70000, 70000, 32, 16)).is_none());
    assert!(decode(&bmp(1000, 1000, 24, 16)).is_none());
    assert!(decode(b"P6\n4 4\n255\n").is_none());
    assert!(decode(b"P6\n4").is_none());
    assert!(decode(b"P6\n99999 99999\n255\n").is_none());
    assert!(decode(b"P5\n2 1\n65535\nab").is_none());
    let g = decode(b"P5\n2 1\n255\nab").unwrap();
    assert_eq!(g.px, vec![b'a', b'a', b'a', 255, b'b', b'b', b'b', 255]);
}

#[test]
fn tree_regions_are_whole_and_quick() {
    use crate::world::{build_tree, BranchSpec, MAX_SUBS};
    for n in [1usize, 2, 5, 8, 15, 29] {
        let branches: Vec<BranchSpec> = (0..n).map(|i| BranchSpec { key: 1000 + i as u64 * 77, weight: (i % 3) as f32 / 2.0, subs: 1 + (i * 5) % MAX_SUBS, dormant: i % 4 == 3 }).collect();
        let t0 = std::time::Instant::now();
        let tree = build_tree(&branches, 1.0, 42, n.saturating_sub(4));
        let took = t0.elapsed();
        assert!(took.as_millis() < 1500, "{n} lobes took {took:?}");
        assert_eq!(tree.lobes.len(), n);
        for (li, l) in tree.lobes.iter().enumerate() {
            assert_eq!(l.subs.len(), branches[li].subs);
            // a dormant branch is grown small, a bud (it blooms only while hovered, and
            // its conversations open only once it is visited and grown back): the bud
            // as a whole has its leaves, each living conversation has its own
            if l.dormant {
                let all: usize = l.subs.iter().map(|s| s.count).sum();
                assert!(all > 20, "dormant lobe {li} of {n} has {all} leaves");
            } else {
                for (si, s) in l.subs.iter().enumerate() {
                    assert!(s.count > 20, "lobe {li} sub {si} of {n} has {} leaves", s.count);
                }
            }
            if l.dormant {
                assert!(l.bud.0.abs() < 260.0 && l.bud.0 * l.side > 0.0, "the bud of lobe {li} sits out of the crown on its side");
            }
            // labels hang off the outer side of the lobe
            assert!(l.edge_l.0 < l.center.0 && l.edge_r.0 > l.center.0);
        }
        // the pointer finds every lobe somewhere near its middle
        for (li, l) in tree.lobes.iter().enumerate().filter(|(_, l)| !l.dormant) {
            let found = (-6..=6)
                .flat_map(|dx| (-6..=6).map(move |dy| (dx, dy)))
                .any(|(dx, dy)| tree.grid.region_at(l.center.0 + dx as f32 * 4.0, l.center.1 + dy as f32 * 4.0).map_or(false, |r| r as usize / MAX_SUBS == li));
            assert!(found, "lobe {li} of {n} cannot be pointed at");
        }
    }
}

#[test]
fn glyphs_keep_their_ink_at_every_subpixel_offset() {
    // A glyph shifted by a third of a pixel must carry the same amount of ink. (A bad
    // clamp once dropped the right hand stems of letters at some offsets.)
    use crate::font::{Font, Fonts};
    let mut f = Fonts::new();
    for font in [Font::Regular, Font::Light, Font::Medium] {
        for size in [9.0f32, 11.0, 12.5, 14.0, 22.0] {
            for c in "nomie@aW".chars() {
                let gid = f.gid(font, c);
                let ink: Vec<f32> = (0..3u8)
                    .map(|sub| {
                        let s = f.glyph(font, gid, size, sub).unwrap();
                        let mut sum = 0.0;
                        for y in 0..s.h {
                            for x in 0..s.w {
                                sum += f.atlas.data[((s.y + y) * f.atlas.size + s.x + x) as usize] as f32;
                            }
                        }
                        sum
                    })
                    .collect();
                let max = ink.iter().cloned().fold(0.0, f32::max);
                let min = ink.iter().cloned().fold(f32::MAX, f32::min);
                assert!(min > max * 0.85, "{c:?} at {size}px in {font:?}: ink {ink:?}");
            }
        }
    }
}

#[test]
fn the_grove_holds_25_communities() {
    let mut st = crate::demo::build(std::path::Path::new("/nonexistent"));
    let start = st.communities.len();
    assert!(start < 25);
    for i in start..25 {
        assert!(st.create_community(&format!("space {i}")).is_some(), "community {i} should fit");
    }
    assert_eq!(st.communities.len(), 25);
    assert!(st.create_community("one too many").is_none(), "the 26th must be refused");
    assert!(st.create_community("   ").is_none());
    // leaving makes room again, and takes the community's rooms with it
    let c = st.communities[0].id;
    let rooms = st.community_channels(c);
    st.leave_community(c);
    assert!(rooms.iter().all(|r| st.channel(*r).is_none()));
    assert!(st.create_community("again").is_some());
    // a planted community starts with a place to talk and a place to meet
    let new = st.communities.last().unwrap().id;
    assert_eq!(st.community_channels(new).len(), 2);
}

#[test]
fn the_icon_has_a_picture_for_every_size() {
    let ico = include_bytes!("../assets/icon.ico");
    // a bitmap for the small sizes, PNG for the big one
    for want in [16u32, 20, 24, 32, 40, 48, 64] {
        let e = crate::platform::icon_entry(ico, want).expect("an entry");
        assert_eq!(&e[..4], &[40, 0, 0, 0], "a bitmap for {want} px");
    }
    let big = crate::platform::icon_entry(ico, 256).unwrap();
    assert_eq!(&big[..4], b"\x89PNG");
    // the smallest that is big enough: 20 px takes the 24 px picture
    let e = crate::platform::icon_entry(ico, 20).unwrap();
    assert_eq!(i32::from_le_bytes([e[4], e[5], e[6], e[7]]), 24);
    assert!(crate::platform::icon_entry(b"nope", 32).is_none());
}
