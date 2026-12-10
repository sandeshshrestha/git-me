use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::worker::Msg;

const SIZE: u32 = 64;
const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);

pub struct Avatars {
    pub enabled: bool,
    textures: HashMap<String, Option<TextureHandle>>,
    pending: RefCell<HashSet<String>>,
    requests: Sender<String>,
}

impl Avatars {
    pub fn new(messages: Sender<Msg>, ctx: egui::Context, enabled: bool) -> Self {
        let (requests, wanted) = channel::<String>();
        std::thread::spawn(move || {
            for email in wanted {
                let image = fetch(&email);
                if messages.send(Msg::Avatar(email, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            enabled,
            textures: HashMap::new(),
            pending: RefCell::default(),
            requests,
        }
    }

    pub fn get(&self, email: &str) -> Option<&TextureHandle> {
        if !self.enabled || email.is_empty() {
            return None;
        }
        let key = email.trim().to_lowercase();
        if let Some(texture) = self.textures.get(&key) {
            return texture.as_ref();
        }
        if self.pending.borrow_mut().insert(key.clone()) {
            let _ = self.requests.send(key);
        }
        None
    }

    pub fn loaded(&mut self, ctx: &egui::Context, email: String, image: Option<ColorImage>) {
        self.pending.borrow_mut().remove(&email);
        let texture = image.map(|image| ctx.load_texture(format!("avatar-{email}"), image, TextureOptions::LINEAR));
        self.textures.insert(email, texture);
    }
}

fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("gitme").join("avatars"))
}

fn fresh(path: &std::path::Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .is_ok_and(|time| time.elapsed().is_ok_and(|age| age < KEEP))
}

pub fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let image = reader.decode().ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn fetch(email: &str) -> Option<ColorImage> {
    let hash = sha256_hex(email.as_bytes());
    let dir = cache_dir()?;
    let picture = dir.join(format!("{hash}.img"));
    let missing = dir.join(format!("{hash}.none"));
    if fresh(&missing) {
        return None;
    }
    if fresh(&picture) {
        return std::fs::read(&picture).ok().and_then(|bytes| decode(&bytes));
    }
    std::fs::create_dir_all(&dir).ok()?;
    let url = format!("https://gravatar.com/avatar/{hash}?s={SIZE}&d=404");
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--silent",
        "--max-time",
        "15",
        "--proto",
        "=https",
        "--write-out",
        "%{http_code}",
        "-o",
    ])
    .arg(&picture)
    .arg(&url)
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = String::from_utf8(cmd.output().ok()?.stdout).ok()?;
    match status.trim() {
        "200" => std::fs::read(&picture).ok().and_then(|bytes| decode(&bytes)),
        "404" => {
            let _ = std::fs::remove_file(&picture);
            let _ = std::fs::write(&missing, b"");
            None
        }
        _ => {
            let _ = std::fs::remove_file(&picture);
            None
        }
    }
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::{decode, sha256_hex};

    #[test]
    fn decodes_png_jpeg_and_gif_pictures() {
        let mut picture = image::RgbImage::new(4, 4);
        picture.put_pixel(0, 0, image::Rgb([200, 30, 30]));
        for format in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::Gif,
        ] {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(picture.clone())
                .write_to(&mut bytes, format)
                .unwrap();
            let decoded = decode(bytes.get_ref()).unwrap_or_else(|| panic!("{format:?} was not decoded"));
            assert_eq!(decoded.resolution(), [4, 4]);
        }
    }

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&[b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }
}
