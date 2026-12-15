//! Developer screenshot mode for the settings window.
//!
//! `MOUSEHELPER_SHOT=out.png mousehelper-settings.exe` renders a few frames, saves the
//! window to a PNG and exits. `MOUSEHELPER_PAGE=mouse` or `=1` picks the page.
//! Not used in normal runs.

use eframe::egui;
use std::path::PathBuf;

pub struct Shot {
    path: PathBuf,
    frames: u32,
    requested: bool,
}

impl Shot {
    pub fn from_env() -> Option<Shot> {
        let path = std::env::var_os("MOUSEHELPER_SHOT")?;
        Some(Shot {
            path: path.into(),
            frames: 0,
            requested: false,
        })
    }

    /// Page requested with MOUSEHELPER_PAGE: None = default, Some(None) = mouse page,
    /// Some(Some(i)) = profile i.
    pub fn page() -> Option<Option<usize>> {
        let v = std::env::var("MOUSEHELPER_PAGE").ok()?;
        if v == "mouse" {
            Some(None)
        } else {
            v.parse().ok().map(Some)
        }
    }

    /// Call once per frame.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        ctx.request_repaint();
        // Let layout and fonts settle first.
        if self.frames == 8 && !self.requested {
            self.requested = true;
            let path = self.path.clone();
            ctx.request_screenshot(move |img| {
                let _ = std::fs::write(&path, encode_png(&img));
                std::process::exit(0);
            });
        }
    }
}

/// Minimal PNG (RGBA, stored deflate blocks). Big files, zero dependencies.
fn encode_png(img: &egui::ColorImage) -> Vec<u8> {
    let [w, h] = img.resolution();
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for y in 0..h {
        raw.push(0); // filter: none
        for p in &img.pixels()[y * w..(y + 1) * w] {
            raw.extend_from_slice(&p.to_array());
        }
    }

    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(chunks.peek().is_none() as u8);
        let len = c.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in kind.iter().chain(data) {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
