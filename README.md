<div align="center">

<img src="icon.png" alt="Yui" width="150" />

# Yui

**A digital terrarium for conversation, grown from dust and light.**

*Talk, call and share inside a living, breathing world of stippled particles.*

<br />

[![Rust](https://img.shields.io/badge/built%20with-Rust-2a282c?style=flat-square&logo=rust&logoColor=e8e8ee&labelColor=121113)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-2a282c?style=flat-square&labelColor=121113)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-2a282c?style=flat-square&labelColor=121113)](#-building--self-hosting)
[![Status](https://img.shields.io/badge/status-in%20development-2a282c?style=flat-square&labelColor=121113)](#-roadmap)
[![Version](https://img.shields.io/badge/version-1.0.0-2a282c?style=flat-square&labelColor=121113)](Cargo.toml)

</div>

---

## 🌱 Introduction

Most places where we talk online are loud. They glow, they blink, they count everything, and they keep asking for your attention.

**Yui** is the opposite: a **digital terrarium**. Your communities grow as the branches of a stippled tree, the people you talk to hang from it as softly glowing lanterns, and you are there too, a small figure of dust standing in the grass, headphones on, watching it all breathe. Every surface is made of tiny particles, every interaction has weight, and nothing moves unless it means something.

It is built **natively in Rust**, from the window up, with no web runtime underneath, no neon, no badges and no chaotic noise. Text, voice and screen sharing live in one calm, **tactile, physics-driven interface**, where buttons bloom and shatter instead of simply clicking.

---

## 🍃 The Philosophy: Why Yui?

- **Ruthlessly Lightweight.** A native Rust binary built on the standard library alone: no crates, no embedded browser, no Electron. It starts fast and fits in a few megabytes.
- **Intentional Minimalism.** No flashing badges, no red dots stacking up, no toxic neon. The world is monochrome and soft, so your eyes can rest while you talk.
- **Tactile UX.** Buttons don't just click: they **shatter, bloom and snap back** on spring-loaded physics. Messages are pruned with shears, searches splash into a pool, and leaving a place leaves a fossil behind.
- **Privacy by Design.** Your accounts and gardens are stored **locally** on your own machine, passwords are salted and stretched, calls carry a **visible encryption lock**, and every community can be exported as a **Fossil Record**, a portable archive that is entirely yours.
- **Zero Noise.** No algorithms, no feeds, no endless server lists. Just the people you chose, and the conversations you came for.

---

## ✨ Core Features

### 🌳 The Tree & The Familiar

- **A living tree.** Every community grows as a **lobe of a stippled tree**; its channels and people are the smaller clusters inside it. Your own branches hold your messages, friends, saved things and updates. Plant a community and a new branch erupts and blooms.
- **It breathes.** Every four seconds the canopy swells and settles with a rustle. Leaves bend away from the passing pointer, a fast swipe shakes loose a **shower of falling leaves**, and the branch under your hand leans toward it, as if to touch it.
- **Light instead of badges.** A mention is a **pulse of light** running up the trunk into its branch, with a small star spinning over it until you look.
- **Solid wood.** The trunk is woven from three layers of dust, like a rope of bark, and every three seconds a wave of **sap light** climbs from the roots into the crown.
- **The Familiar.** Your avatar is an ethereal silhouette of dust that **breathes**, stands while you are about and sits when you are idle.
  - Its **face is your microphone**: mute, and a **vine of grey dots snaps across it**.
  - The side of its head is your **headphones**: deafen, and a **dark dome closes over it like a canopy** while the meadow falls still.
  - The **star over its head** opens settings; carry the figure into a voice room to join it.

### 🏮 Voice & Audio

- **Resonance Lanterns.** Everyone in a voice room hangs from the branch on a silk thread as a glowing lantern. Speaking **ignites its core**, makes it tremble and sends a ripple up into the leaves. Drag a lantern up or down to set that person's volume; click it to mute them, just for you.
- **The Chorus Node.** When a room fills past five people, the lanterns draw back into the branch and a single **swirling orb of pollen** forms beneath it: a delicate wisp for six, a dense, bright sphere for eighty. Voices streak through it as light. Click it and it opens into a ring of dots you can tune one by one, drawing someone closer or setting them down as a small grey stone.
- **The Echo Chamber.** Play a song from your own files into a call and everyone in the room hears it together. A jellyfish's glowing vine winds through the lanterns as a wave that swells with the bass. WAV everywhere; MP3, AAC, WMA and FLAC through Windows' own decoders.
- **Encryption you can see.** Calls are **end-to-end encrypted** (X25519 and ChaCha20-Poly1305), shown by a lock with a safety code you can compare.

### 🎨 Media & Expression

- **Prismatic Infusion.** The world is monochrome, but your **photos, GIFs and shared screens keep their full colour**, glowing like windows in the dark. A few feelings carry a warm core too: a flame's orange heart, a heart's red one.
- **The Spore Vine.** Rest the pointer on your figure and a vine grows beside it with **25 buds for your own stickers**. Drop a picture or a GIF on it and a bud absorbs it as stippled dust; GIFs keep moving. Pull a bud into a conversation to send it, or pull it away to let it wither. Big files are made to fit automatically (256 px, 15 frames a second).
- **Plucking.** Hover a sticker someone sent and a **save** button appears, while a fine tendril reaches toward you; click and it streams across the window onto your vine as your own copy, which stays even if they delete theirs. Try it on your own and the button crumbles into grey ash: **you cannot pluck your own fruit.**
- **The Emoji Nest & Media Loom.** The emoji button lowers a **glowing nest of vines** that stays put until you click outside it. Type and the letters form in a vortex of dust while the nest narrows to what you mean. Three nodes on its rim weave it into **emoji, stickers or GIFs**; anything you pick flies across the window and splats onto your message. GIF search is powered by **GIPHY** with a free key of your own.
- **Lucid Screen Share.** Share a window or a whole display at up to **1080p and 30 frames a second**, in full colour, framed in soft moss. Frames stream straight into a GPU texture.
- **Living reactions.** Reactions drop in with a bounce and, when many people send the same one, merge into a single bigger, brighter object drifting round its message like a small moon.

### 🔮 Intelligent Tools

- **The Pollen Cloud Search.** No search box. Inside a conversation, a **vortex of dust** gathers at the foot of the tree and draws itself into the letters you type, while a glowing thread pulls each match down out of the leaves to be read.
- **The Echo Pool.** Search everywhere at once: a white pebble drops into a pool of the void, and what it finds rises as glowing spheres tied by threads to the branches they grew on.
- **The Weaver.** **Visual automations, your own bots without code.** Pull a thread from a spool of *when* (someone joins, a message says certain words, someone reacts) across a loom to a spool of *then* (send a message, give a role, remove a message, quiet someone). A thread missing something frays until it is whole.
- **The Web Tether.** Open a **temporary link** so a phone or browser on your own network can join a conversation without installing anything. It is guarded by a long random token, and cutting the tether closes it.
- **Dormant Vector Mode.** If your GPU can't keep up (slower than about 40 frames a second for five seconds), the world freezes into a **flat, still wireframe** of single strokes with one snap, and Yui only draws when something changes.
- **Everything is bindable.** Every action can live on a key, a mouse side button or a system-wide shortcut, ready for a macro pad.

### ⛏️ The Exit

There is no quit button inside the world. A small dark **notch** is cut into the foot of the trunk. Bring the pointer near it and the wind dies down while a cloud of grey dust gathers in your hand into a **stippled pickaxe**, with *hold to fell the tree* trembling beside it.

Hold, and it draws back with a spring's tension. Let go, and it swings: the screen shakes, a fissure of light runs up the trunk, and the tree leans, slowly, then falls. As it does, **every name and line on the screen breaks into falling dust**, the figure bows and sinks into the grass, a wind sweeps it all away, and the window fades out.

(A quick click at the foot opens **the roots** instead: the community's audit log, grown underground.)

---

## 🖼️ A Look Inside

<div align="center">

<img src="docs/screenshots/tree.png" alt="The home tree: every lobe a community, the figure watching from the meadow" width="900" />

<sub><b>Home.</b> Every lobe of the tree is a community; lanterns hang in its hollows where people are talking.</sub>

<br /><br />

<img src="docs/screenshots/nest.png" alt="A conversation with the Emoji Nest lowered over the input" width="900" />

<sub><b>The Emoji Nest.</b> Lowered over a conversation, with a thread of light to the message you are writing.</sub>

<br /><br />

<img src="docs/screenshots/felling.png" alt="Closing Yui: the tree falling, the names already turned to dust" width="900" />

<sub><b>The Exit.</b> The felled tree going over, every name already turned to dust.</sub>

</div>

---

## ⚙️ Under the Hood

- **Zero dependencies.** Rust 2021 on the standard library alone: no crates and no build scripts. `[dependencies]` in `Cargo.toml` is empty on purpose.
- **GPU-accelerated canvas renderer.** An **OpenGL 3.3** core-profile renderer with instanced pipelines for particles and UI. The tree's dust is animated entirely in the **vertex shader** (breathing, wind, reaching, partings and the sap), so the CPU only updates a handful of uniforms per frame while tens of thousands of dots move at 60 frames a second.
- **Its own platform layer.** Win32 with system libraries loaded at runtime on Windows; X11 and GLX through `dlopen` on Linux.
- **Its own typography.** A TrueType parser, glyph rasterizer, atlas and rich-text layout, written in-tree.
- **Audio.** The microphone and music (44.1 kHz stereo) go through the system's own wave audio, with compressed formats decoded by Windows on a worker thread.
- **Cryptography.** X25519, ChaCha20-Poly1305, SHA-256, HKDF and PBKDF2-HMAC-SHA256, implemented in-tree and checked against published test vectors.
- **Networking that stays small.** HTTPS (through the operating system's TLS) is used for one thing: GIFs from Tenor and GIPHY links, and GIPHY search when you add a key. The Web Tether runs a tiny HTTP server on your local network (ports 7790 to 7799) only while a tether is open.
- **Storage.** A hand-written JSON reader and writer; accounts and gardens live in `%APPDATA%\Yui` on Windows and `~/.local/share/yui` on Linux. A file that cannot be read is set aside, never overwritten.
- **Tested.** `cargo test` covers the cryptography vectors, password hashing, hostile input, search, text layout, GIF and WAV decoding, the 1080p and 30 fps capture cap, key bindings and more.

---

## 🏡 Building & Self-Hosting

### Prerequisites

- **Rust 1.77 or newer** ([rustup.rs](https://rustup.rs))
- **Windows 10 or 11** (the reference platform), or **Linux with X11** (experimental)
- A graphics driver with **OpenGL 3.3** (any GPU from the last ten years)
- The **Supreme** typeface by Indian Type Foundry, free from [Fontshare](https://www.fontshare.com/fonts/supreme). Its license does not allow the font files to be shared, so they are not in this repository.

### Build and run

```bash
# 1. Get the code
git clone https://github.com/saekq/Yui.app.git
cd Yui.app

# 2. Add the typeface: download Supreme from https://www.fontshare.com/fonts/supreme
#    and copy these five files from its TTF folder into assets/fonts/
#      Supreme-Light.ttf    Supreme-Regular.ttf    Supreme-Medium.ttf
#      Supreme-Bold.ttf     Supreme-Italic.ttf

# 3. Build the native client
cargo build --release

# 4. Run it
./target/release/yui          # on Windows: target\release\yui.exe
```

The finished binary carries everything it needs (the fonts and the icon are built into it), so you can copy it anywhere.

> **Windows without Visual Studio?** Use Rust's GNU toolchain, which needs nothing else:
> `rustup toolchain install stable-x86_64-pc-windows-gnu` and then `rustup default stable-x86_64-pc-windows-gnu`.

### First steps

Type a name at the glowing orb to plant a new garden (you choose its password twice), then answer the thorny gate's question about your age. A living demo world grows for you, with simulated people who talk, react and sit in voice rooms, so every part of Yui can be explored right away.

### Self-hosting

There is **no server to host yet**. Yui 1.0 keeps everything on your own computer: your accounts, your gardens and the demo world. The only thing that ever listens on the network is the **Web Tether**, and only while you hold one open. When the network layer arrives (see the roadmap), this section will cover running your own server.

---

## 🛤️ Roadmap

- **The network layer:** gardens shared between computers, real calls between people, and a server anyone can host.
- **End-to-end encrypted messages**, to match the calls.
- **Linux at full strength:** audio, screen sharing and the system clipboard.

---

## 🤝 Contributing

Contributions of every size are welcome, from a typo to a new kind of animation.

1. **Fork** the repository and create a branch: `git checkout -b my-idea`.
2. Make your change. Keep it **standard library only** (no new crates) and keep the world **monochrome and calm**.
3. Run the checks. **Both are required** before a pull request:
   ```bash
   cargo fmt
   cargo test
   ```
   Touching the Windows layer from another system? Also run `cargo check --features win32-typecheck`.
4. Open a **pull request** that explains what changed and, for anything visual, how it should *feel* (a short clip helps a lot).

**Found a bug?** Open an issue with the steps to reproduce it, what you expected, what happened, your OS, your GPU and driver version, and a screenshot or recording if it is visual.

### Where help is most wanted

- 🦀 **Rust system architecture:** the network layer, sync and real-time calls.
- 🎨 **UI/UX design:** motion, accessibility and reduced-motion alternatives.
- 🧪 **QA on low-end hardware:** old GPUs, integrated graphics and Dormant Vector Mode.

---

## 📜 License

Yui is released under the **MIT License**. See [LICENSE](LICENSE) for the full text.

Copyright (c) 2026 saekq

**Third-party material.** The Supreme typeface is the property of Indian Type Foundry, licensed under the ITF Free Font License, and is not included in this repository. GIFs found through Tenor and GIPHY belong to their owners; GIF search is powered by GIPHY.

<br />

<div align="center">

*Plant a seed. Watch it grow. Let the noise fade away.*

</div>
