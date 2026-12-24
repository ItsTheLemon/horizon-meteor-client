//! `utils.misc.FileDialogs`: the system's own open and save windows. Java asks SDL for them; Horizon
//! has no function for it, so on macOS `osascript` shows the same window from its own process. It
//! runs on a thread, and the answer is handed over on a later frame.
use mod_api::ClientHost;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

type Then = Box<dyn FnOnce(&mut dyn ClientHost, PathBuf)>;

thread_local! {
    static OPEN: RefCell<Option<(Receiver<Option<PathBuf>>, Then)>> = const { RefCell::new(None) };
}

/// `openFile(extension, onSelected)`.
pub fn open(extension: &str, then: impl FnOnce(&mut dyn ClientHost, PathBuf) + 'static) {
    show(format!("POSIX path of (choose file of type {{\"{extension}\"}})"), Box::new(then));
}

/// `saveFile(extension, onSelected)`.
pub fn save(then: impl FnOnce(&mut dyn ClientHost, PathBuf) + 'static) {
    show("POSIX path of (choose file name)".to_owned(), Box::new(then));
}

fn show(script: String, then: Then) {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let out = std::process::Command::new("osascript").args(["-e", "activate", "-e", &script]).output();
        let path = match out {
            // closing the window is a failure too
            Ok(out) => out.status.success().then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim_end_matches('\n'))),
            Err(e) => {
                eprintln!("[meteor-client] File dialog error: {e}");
                None
            }
        };
        let _ = send.send(path);
    });
    OPEN.set(Some((receive, then)));
}

/// Every frame: `mc.execute(() -> onSelected.accept(file))`.
pub fn poll(host: &mut dyn ClientHost) {
    let answer = OPEN.with_borrow(|o| o.as_ref().and_then(|(r, _)| r.try_recv().ok()));
    if let Some(path) = answer {
        let then = OPEN.take();
        if let (Some(path), Some((_, then))) = (path, then) {
            then(host, path);
        }
    }
}
