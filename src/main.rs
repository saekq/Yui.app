#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(dead_code, unused_assignments)]

mod accounts;
mod anim;
mod app;
mod audio;
mod autotest;
mod binds;
mod crypto;
mod demo;
mod e2ee;
mod figure;
mod font;
mod gif;
mod gl;
mod image;
mod json;
mod markdown;
mod model;
mod persist;
mod platform;
mod render;
#[cfg(test)]
mod tests;
mod tether;
mod text;
mod textedit;
mod timefmt;
mod ui;
mod world;

fn fatal(msg: &str) -> ! {
    eprintln!("yui: {msg}");
    #[cfg(windows)]
    platform::win32::message_box("Yui", msg);
    std::process::exit(1);
}

fn main() {
    platform::run("Yui", |loader, host, w, h, scale| {
        let gl = unsafe { gl::Gl::load(loader) }.unwrap_or_else(|e| fatal(&e));
        let renderer = unsafe { render::Renderer::new(gl) }.unwrap_or_else(|e| fatal(&format!("could not start the renderer: {e}")));
        Box::new(app::App::new(renderer, host, w, h, scale))
    });
}
