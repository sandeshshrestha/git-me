use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use eframe::egui;

use crate::worker::Msg;

const VAR: &str = "GITME_ASKPASS";

pub struct Request {
    pub prompt: String,
    pub reply: Sender<Option<String>>,
}

struct Server {
    address: String,
    exe: PathBuf,
}

static SERVER: OnceLock<Server> = OnceLock::new();

fn random_token() -> String {
    (0..4)
        .map(|_| format!("{:016x}", RandomState::new().build_hasher().finish()))
        .collect()
}

pub fn start(messages: Sender<Msg>, ctx: egui::Context) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
        return;
    };
    let Ok(local) = listener.local_addr() else { return };
    let token = random_token();
    let address = format!("{}:{token}", local.port());
    if SERVER.set(Server { address, exe }).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (messages, ctx, token) = (messages.clone(), ctx.clone(), token.clone());
            std::thread::spawn(move || serve(stream, &token, &messages, &ctx));
        }
    });
}

fn serve(stream: TcpStream, token: &str, messages: &Sender<Msg>, ctx: &egui::Context) -> Option<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?.take(4096));
    let mut presented = String::new();
    reader.read_line(&mut presented).ok()?;
    if presented.trim_end() != token {
        return None;
    }
    let mut prompt = String::new();
    reader.read_line(&mut prompt).ok()?;
    let (reply, answer) = channel();
    messages
        .send(Msg::Askpass(Request {
            prompt: prompt.trim_end().to_string(),
            reply,
        }))
        .ok()?;
    ctx.request_repaint();
    let mut answer = answer.recv().ok()??;
    answer.push('\n');
    let mut stream = stream;
    stream.write_all(answer.as_bytes()).ok()
}

pub fn env() -> Vec<(&'static str, std::ffi::OsString)> {
    let Some(server) = SERVER.get() else { return Vec::new() };
    vec![
        ("GIT_ASKPASS", server.exe.clone().into_os_string()),
        ("SSH_ASKPASS", server.exe.clone().into_os_string()),
        ("SSH_ASKPASS_REQUIRE", "force".into()),
        (VAR, server.address.clone().into()),
    ]
}

pub fn helper() -> Option<i32> {
    let address = std::env::var(VAR).ok()?;
    let (port, token) = address.split_once(':')?;
    let prompt = std::env::args().nth(1).unwrap_or_default().replace(['\r', '\n'], " ");
    let answer = (|| {
        let mut stream = TcpStream::connect(("127.0.0.1", port.parse::<u16>().ok()?)).ok()?;
        stream.write_all(format!("{token}\n{prompt}\n").as_bytes()).ok()?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).ok()?;
        answer.ends_with('\n').then_some(answer)
    })();
    match answer {
        Some(answer) => {
            print!("{answer}");
            Some(0)
        }
        None => Some(1),
    }
}
