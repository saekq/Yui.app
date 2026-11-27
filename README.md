<div align="center">

<img src="icon.png" alt="Yui" width="150" />

# Yui

### a digital terrarium for conversation

*Talk, call and share inside a living world of stippled dust.*

<br />

<a href="https://github.com/saekq/Yui.app/releases/latest"><img src="https://img.shields.io/badge/download-v1.0.1-e8e8ee?style=for-the-badge&labelColor=121113" alt="Download Yui 1.0.1" /></a>

<br />

[![Rust](https://img.shields.io/badge/built%20with-Rust-2a282c?style=flat-square&logo=rust&logoColor=e8e8ee&labelColor=121113)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-2a282c?style=flat-square&labelColor=121113)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux-2a282c?style=flat-square&labelColor=121113)](#-get-yui)
[![Status](https://img.shields.io/badge/status-in%20development-2a282c?style=flat-square&labelColor=121113)](#-get-yui)

<br />

<img src="docs/screenshots/tree.png" alt="Yui's home: every community a lobe of a stippled tree, your figure standing in the meadow" width="880" />

</div>

<br />

> *Most places we talk online are loud. They glow, they blink, they count everything.*
>
> **Yui is the opposite.** Your communities grow as a tree of light, the people you talk to hang from it as lanterns, and nothing moves unless it means something.

---

## 🍃 Why Yui

<table>
<tr>
<td align="center" width="33%"><h3>🪶</h3><b>Ruthlessly lightweight</b><br /><sub>One native Rust binary.<br />Zero dependencies. A few megabytes.</sub></td>
<td align="center" width="33%"><h3>🌑</h3><b>Intentionally calm</b><br /><sub>Monochrome and soft.<br />No badges, no red dots, no neon.</sub></td>
<td align="center" width="33%"><h3>✋</h3><b>Tactile</b><br /><sub>Things bloom, shatter and<br />spring back, on real physics.</sub></td>
</tr>
<tr>
<td align="center"><h3>🔒</h3><b>Private by design</b><br /><sub>Kept on your machine. Visible call<br />encryption. Portable Fossil archives.</sub></td>
<td align="center"><h3>🌿</h3><b>Zero noise</b><br /><sub>No algorithms, no feeds,<br />no endless server lists.</sub></td>
<td align="center"><h3>🧩</h3><b>Yours</b><br /><sub>Every action bindable.<br />Open source, MIT licensed.</sub></td>
</tr>
</table>

---

## ✨ Features

| | |
|:--|:--|
| 🌳 **The Tree** | Every community grows as a lobe of a stippled tree that breathes, leans toward your hand and sheds leaves when you swipe through it. Mentions arrive as pulses of light. |
| 🧍 **The Familiar** | You, as a figure of dust in the meadow. Mute, and a vine of grey dots crosses its face. Deafen, and a dark dome closes over it. |
| 🏮 **Resonance Lanterns** | People in voice glow from the branches and ignite when they speak. Crowded rooms swirl into a single **Chorus Node**. |
| 🎵 **Echo Chamber** | Play music from your own files into a call, for everyone at once. |
| 🎨 **Prismatic Infusion** | The world is monochrome; photos, GIFs and shared screens keep their full colour. |
| 🍄 **Spore Vine** | 25 sticker buds beside your figure. Drop a GIF on it, pull a bud into a chat, pluck your friends' stickers. |
| 🪺 **Emoji Nest** | A glowing nest of emoji, stickers and GIFs, searched through a vortex of dust. |
| 🖥️ **Lucid Screen Share** | Up to 1080p at 30 frames a second, in full colour, framed in moss. |
| 🔍 **Pollen Cloud & Echo Pool** | Search without a box: a swirl of dust, a pebble dropped into a pool. |
| 🧵 **The Weaver** | Your own automations, woven on a loom. No code. |
| 📱 **Web Tether** | A temporary link for a phone on your own network. Nothing to install. |
| 🕸️ **Dormant Vector Mode** | On a struggling GPU the world freezes into a still, quiet wireframe. |
| 🪟 **Its own title bar** | Where you are on the left, your voice room in the middle, down to the tray on the right. No close button. |

<br />

<table>
<tr>
<td width="50%" valign="top" align="center"><img src="docs/screenshots/nest.png" alt="The Emoji Nest lowered over a conversation" width="420" /><br /><sub><b>The Emoji Nest</b>, lowered over a conversation</sub></td>
<td width="50%" valign="top" align="center"><img src="docs/screenshots/felling.gif" alt="Felling the tree to close Yui" width="420" /><br /><sub><b>The Exit</b>: hold the pickaxe, fell the tree</sub></td>
</tr>
</table>

---

## ⛏️ The Exit

There is no quit button. A dark notch waits at the foot of the trunk: bring your pointer near it and a **stippled pickaxe** gathers out of dust in your hand. Hold it, let go, and the tree falls, every name on the screen breaking into dust as it goes.

---

## 🚀 Get Yui

**Download** the latest build from [**Releases**](https://github.com/saekq/Yui.app/releases/latest), unzip it and run `yui.exe`. One file, nothing to install.

| | |
|:--|:--|
| **Windows** | 10 or 11, 64-bit |
| **Linux** | X11, experimental |
| **Graphics** | OpenGL 3.3, any GPU from the last decade |

<details>
<summary><b>🛠️ Build from source</b></summary>

<br />

```bash
git clone https://github.com/saekq/Yui.app.git
cd Yui.app

# Add the typeface (free, but not redistributable): download Supreme from
# https://www.fontshare.com/fonts/supreme and copy Supreme-Light, -Regular,
# -Medium, -Bold and -Italic .ttf from its TTF folder into assets/fonts/

cargo build --release        # Rust 1.77 or newer
./target/release/yui         # on Windows: target\release\yui.exe
```

No Visual Studio on Windows? `rustup default stable-x86_64-pc-windows-gnu` builds without it.

</details>

<details>
<summary><b>⚙️ Under the hood</b></summary>

<br />

| | |
|:--|:--|
| **Language** | Rust 2021, standard library only: zero crates, zero build scripts |
| **Rendering** | OpenGL 3.3, instanced particles, the whole tree animated in the vertex shader |
| **Platform** | Win32 loaded at runtime; X11 and GLX through `dlopen` |
| **Text** | Its own TrueType parser, rasterizer and glyph atlas |
| **Crypto** | X25519, ChaCha20-Poly1305, SHA-256, HKDF and PBKDF2, tested against published vectors |
| **Network** | HTTPS only for GIFs (Tenor, GIPHY); the Web Tether serves your own network, only while open |
| **Storage** | Local JSON in `%APPDATA%\Yui` or `~/.local/share/yui`, and Fossil archives to take anywhere |

</details>

<details>
<summary><b>🏡 Self-hosting</b></summary>

<br />

There is no server to host yet: Yui 1.0 keeps everything on your own computer, with a living demo world of simulated people to explore. The network layer that connects gardens across computers is next on the roadmap.

</details>

---

## 🤝 Contributing

Fork it, make it calmer, open a pull request. Before you do, both of these must pass:

```bash
cargo fmt
cargo test
```

Help is especially welcome with 🦀 **Rust systems architecture** (the network layer), 🎨 **UI/UX and motion design**, and 🧪 **testing on low-end hardware**. Found a bug? [Open an issue](https://github.com/saekq/Yui.app/issues) with your OS, your GPU and the steps to reproduce it.

---

## 📜 License & Copyright

<div align="center">

**Copyright © 2026 saekq**

Yui is free and open-source software, released under the [**MIT License**](LICENSE).

</div>

| Component | Copyright | License |
|:--|:--|:--|
| Yui source code | © 2026 saekq | [MIT](LICENSE) |
| Yui logo and screenshots | © 2026 saekq | [MIT](LICENSE) |
| Supreme typeface (not included) | © Indian Type Foundry | [ITF Free Font License](https://www.fontshare.com/fonts/supreme) |
| GIFs from Tenor and GIPHY | their respective owners | search powered by GIPHY |

<br />

<div align="center">

<sub>Built with care, one dot at a time.</sub>

### *Plant a seed. Watch it grow. Let the noise fade away.*

</div>
