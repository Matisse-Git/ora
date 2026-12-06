//! A silent, looping clip: ffmpeg decodes it in real time to raw RGBA frames on its standard
//! output, a thread keeps the newest, and the UI uploads it to a texture when it changes.
//! Without ffmpeg (or with a broken file) there are simply no frames.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use sdl2::render::Texture;

use crate::gfx::Gfx;

/// The newest frame and its number.
type Latest = Arc<Mutex<(u64, Vec<u8>)>>;

pub struct Player {
    child: Child,
    latest: Latest,
    seen: u64,
    w: u32,
    h: u32,
    tex: Option<Texture>,
}

impl Player {
    /// Plays `clip` scaled and cropped to fill w×h, looping, without sound.
    pub fn start(clip: &Path, w: u32, h: u32) -> Option<Player> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-loglevel", "error", "-threads", "2"])
            .args(["-re", "-stream_loop", "-1", "-i"])
            .arg(clip)
            .args(["-an", "-vf"])
            .arg(format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps=30"
            ))
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // no console window
        }
        let mut child = cmd.spawn().map_err(|e| eprintln!("ora: video: ffmpeg: {e}")).ok()?;
        let mut out = child.stdout.take()?;
        let latest: Latest = Arc::new(Mutex::new((0, Vec::new())));
        let l = latest.clone();
        let size = (w * h * 4) as usize;
        std::thread::spawn(move || {
            let mut buf = vec![0u8; size];
            let mut n = 0;
            while out.read_exact(&mut buf).is_ok() {
                n += 1;
                let mut s = l.lock().unwrap_or_else(|e| e.into_inner());
                s.0 = n;
                std::mem::swap(&mut s.1, &mut buf);
                if buf.len() != size {
                    buf = vec![0u8; size];
                }
            }
        });
        Some(Player {
            child,
            latest,
            seen: 0,
            w,
            h,
            tex: None,
        })
    }

    /// Uploads a new frame if there is one. Returns true if there was.
    pub fn poll(&mut self, g: &Gfx) -> bool {
        let s = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        if s.0 == self.seen || s.1.len() != (self.w * self.h * 4) as usize {
            return false;
        }
        self.seen = s.0;
        match &mut self.tex {
            Some(t) => {
                let _ = t.update(None, &s.1, (self.w * 4) as usize);
            }
            None => self.tex = Some(g.texture(self.w, self.h, &s.1)),
        }
        true
    }

    /// The newest frame, once there is one.
    pub fn frame(&self) -> Option<&Texture> {
        self.tex.as_ref()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(t) = self.tex.take() {
            // Textures aren't freed when dropped; the renderer is still alive here.
            unsafe { t.destroy() };
        }
    }
}
