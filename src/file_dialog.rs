//! `utils.misc.FileDialogs`: the system's file dialogs, and a PNG writer for what is saved.
use mod_api::ClientHost;
use std::cell::RefCell;
use std::io::Write;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};

type Selected = Box<dyn FnOnce(&mut dyn ClientHost, String)>;
thread_local! {
    static OPEN: RefCell<Vec<(Receiver<Option<String>>, Selected)>> = RefCell::default();
}

fn ask(script: String, on_selected: Selected) {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let out = Command::new("/usr/bin/osascript").args(["-e", &script]).output();
        // not picked: osascript fails
        let path = out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim_end_matches('\n').to_owned());
        let _ = tx.send(path.filter(|p| !p.is_empty()));
    });
    OPEN.with_borrow_mut(|o| o.push((rx, on_selected)));
}

/// `openFile(extensions, onSelected)`, extensions like `txt;json` or `*`.
pub fn open(extensions: &str, on_selected: impl FnOnce(&mut dyn ClientHost, String) + 'static) {
    let types: Vec<String> = extensions.split(';').filter(|e| *e != "*").map(|e| format!("\"{e}\"")).collect();
    let of = if types.is_empty() { String::new() } else { format!(" of type {{{}}}", types.join(", ")) };
    ask(format!("POSIX path of (choose file{of})"), Box::new(on_selected));
}

/// `saveFile(extensions, onSelected)`
pub fn save(extensions: &str, on_selected: impl FnOnce(&mut dyn ClientHost, String) + 'static) {
    let first = extensions.split(';').next().unwrap_or("*");
    let name = if first == "*" { "untitled".to_owned() } else { format!("untitled.{first}") };
    ask(format!("POSIX path of (choose file name default name \"{name}\")"), Box::new(on_selected));
}

/// Hands the picked files over on the client thread.
pub fn tick(host: &mut dyn ClientHost) {
    let mut waiting = OPEN.take();
    let mut done = Vec::new();
    let mut i = 0;
    while i < waiting.len() {
        match waiting[i].0.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => i += 1,
            answer => done.push((answer.ok().flatten(), waiting.remove(i).1)),
        }
    }
    OPEN.with_borrow_mut(|o| o.extend(waiting));
    for (path, f) in done {
        if let Some(path) = path {
            f(host, path);
        }
    }
}

/// A PNG of RGBA pixels.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for row in rgba.chunks_exact((width as usize * 4).max(1)) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = zip.write_all(&raw);
    let data = zip.finish().unwrap_or_default();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(body);
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(body);
        out.extend(crc.sum().to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    out
}
