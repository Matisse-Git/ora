//! Clips and pictures through ffmpeg: it decodes in real time to raw RGBA frames on its standard
//! output, a thread keeps the newest, and the UI uploads it to a texture when it changes.
//! Without ffmpeg (or with a broken file) there are simply no frames.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use sdl2::audio::{AudioQueue, AudioSpecDesired};
use sdl2::render::Texture;
use sdl2::AudioSubsystem;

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
    sound: Option<Sound>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Loop,
    Once,
    Still,
}

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let _ = cmd;
}

/// The clip's sound: a second ffmpeg decodes it to 48 kHz stereo, a thread hands it over,
/// and `feed` keeps a quarter second queued. Both run in real time, so they stay together.
struct Sound {
    child: Child,
    buf: Arc<Mutex<(Vec<i16>, bool)>>,
    queue: AudioQueue<i16>,
}

impl Sound {
    fn start(clip: &Path, a: &AudioSubsystem) -> Option<Sound> {
        let want = AudioSpecDesired {
            freq: Some(48_000),
            channels: Some(2),
            samples: Some(1024),
        };
        let queue = a.open_queue::<i16, _>(None, &want).ok()?;
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-loglevel", "error", "-i"])
            .arg(clip)
            .args(["-vn", "-ac", "2", "-ar", "48000", "-f", "s16le", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        no_window(&mut cmd);
        let mut child = cmd.spawn().ok()?;
        let mut out = child.stdout.take()?;
        let buf: Arc<Mutex<(Vec<i16>, bool)>> = Arc::new(Mutex::new((Vec::new(), false)));
        let b = buf.clone();
        std::thread::spawn(move || {
            let mut chunk = vec![0u8; 8192];
            loop {
                // Wait while a second is already waiting.
                while b.lock().unwrap_or_else(|e| e.into_inner()).0.len() > 96_000 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                match out.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut s = b.lock().unwrap_or_else(|e| e.into_inner());
                        s.0.extend(
                            chunk[..n & !1]
                                .chunks_exact(2)
                                .map(|c| i16::from_le_bytes([c[0], c[1]])),
                        );
                    }
                }
            }
            b.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        });
        queue.resume();
        Some(Sound { child, buf, queue })
    }

    fn feed(&mut self) {
        // A quarter second of 48 kHz stereo 16-bit is 48 000 bytes.
        if self.queue.size() >= 48_000 {
            return;
        }
        let mut s = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        if !s.0.is_empty() {
            let _ = self.queue.queue_audio(&s.0);
            s.0.clear();
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Player {
    /// Plays `clip` scaled and cropped to fill w×h, looping, without sound.
    pub fn start(clip: &Path, w: u32, h: u32) -> Option<Player> {
        Player::open(clip, w, h, How::Loop, None)
    }

    /// Plays `clip` once, whole inside w×h, with its sound on `audio`.
    pub fn full(clip: &Path, w: u32, h: u32, audio: Option<&AudioSubsystem>) -> Option<Player> {
        Player::open(clip, w, h, How::Once, audio)
    }

    /// The first frame of `pic` (a picture ffmpeg can read), whole inside w×h.
    pub fn still(pic: &Path, w: u32, h: u32) -> Option<Player> {
        Player::open(pic, w, h, How::Still, None)
    }

    fn open(clip: &Path, w: u32, h: u32, how: How, audio: Option<&AudioSubsystem>) -> Option<Player> {
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-loglevel", "error", "-threads", "2"]);
        match how {
            How::Loop => cmd.args(["-re", "-stream_loop", "-1"]),
            How::Once => cmd.args(["-re"]),
            How::Still => &mut cmd,
        };
        let vf = match how {
            How::Loop => format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps=30"
            ),
            // Fit inside, the rest see-through.
            _ => format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,format=rgba,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=0x00000000{}",
                if how == How::Once { ",fps=30" } else { "" }
            ),
        };
        cmd.arg("-i").arg(clip).args(["-an", "-vf"]).arg(vf);
        if how == How::Still {
            cmd.args(["-frames:v", "1"]);
        }
        cmd.args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        no_window(&mut cmd);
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
        let sound = audio.and_then(|a| Sound::start(clip, a));
        Some(Player {
            child,
            latest,
            seen: 0,
            w,
            h,
            tex: None,
            sound,
        })
    }

    /// Uploads a new frame if there is one. Returns true if there was.
    pub fn poll(&mut self, g: &Gfx) -> bool {
        if let Some(snd) = &mut self.sound {
            snd.feed();
        }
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

    /// True once a clip played once has come to its end.
    pub fn ended(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
            && self.sound.as_ref().is_none_or(|s| {
                s.queue.size() == 0 && s.buf.lock().map_or(true, |b| b.1 && b.0.is_empty())
            })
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
