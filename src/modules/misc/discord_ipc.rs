//! `meteordevelopment.discordipc`: the Discord app's local socket, or its named pipe on Windows.
use crate::json::{self, Json, quote};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream as Connection;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

#[cfg(windows)]
use pipe::Connection;

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;

struct State {
    connection: Option<Connection>,
    /// Which `start` the connection is of: an earlier one's thread has no say in it.
    number: u64,
    received_dispatch: bool,
    queued_activity: Option<String>,
}

static STATE: Mutex<State> =
    Mutex::new(State { connection: None, number: 0, received_dispatch: false, queued_activity: None });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Clone, Debug, Default)]
pub struct RichPresence {
    pub details: Option<String>,
    pub state: Option<String>,
    /// Key and text.
    pub large_image: Option<(String, String)>,
    pub small_image: Option<(String, String)>,
    pub start: Option<i64>,
}
impl RichPresence {
    fn to_json(&self) -> String {
        let mut o = Vec::new();
        let mut add = |name: &str, v: &Option<String>| o.extend(v.as_ref().map(|v| format!("\"{name}\":{}", quote(v))));
        add("details", &self.details);
        add("state", &self.state);
        let mut assets = Vec::new();
        for (name, image) in [("large", &self.large_image), ("small", &self.small_image)] {
            if let Some((key, text)) = image {
                assets.push(format!("\"{name}_image\":{},\"{name}_text\":{}", quote(key), quote(text)));
            }
        }
        if !assets.is_empty() {
            o.push(format!("\"assets\":{{{}}}", assets.join(",")));
        }
        if let Some(start) = self.start {
            o.push(format!("\"timestamps\":{{\"start\":{start}}}"));
        }
        format!("{{{}}}", o.join(","))
    }
}

/// `UUID.randomUUID()`
fn uuid() -> String {
    let mut b: [u8; 16] = std::array::from_fn(|_| (crate::utils::random() * 256.0) as u8);
    b[6] = b[6] & 0x0F | 0x40;
    b[8] = b[8] & 0x3F | 0x80;
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

impl State {
    /// `members`: the object's, without its braces.
    fn write(&self, opcode: u32, members: &str) {
        let Some(mut c) = self.connection.as_ref() else { return };
        let data = format!("{{{members},\"nonce\":\"{}\"}}", uuid());
        let mut packet = Vec::with_capacity(data.len() + 8);
        packet.extend(opcode.to_le_bytes());
        packet.extend((data.len() as u32).to_le_bytes());
        packet.extend(data.as_bytes());
        if let Err(e) = c.write_all(&packet) {
            eprintln!("[meteor-client] Discord IPC: {e}");
        }
    }
    fn send_activity(&mut self) {
        if let Some(activity) = self.queued_activity.take() {
            let pid = std::process::id();
            self.write(FRAME, &format!("\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{pid},\"activity\":{activity}}}"));
        }
    }
    fn stop(&mut self) {
        if let Some(c) = self.connection.take() {
            let _ = c.shutdown(std::net::Shutdown::Both);
            self.received_dispatch = false;
            self.queued_activity = None;
        }
    }
    /// None ends the reading, as an exception does.
    fn on_packet(&mut self, opcode: u32, data: &Json) -> Option<()> {
        let error = |d: &Json| {
            let Some(Json::Number(code)) = d.get("code") else { return None };
            let message = d.get("message")?.str()?;
            eprintln!("Discord IPC error {} with message: {message}", *code as i32);
            Some(())
        };
        match opcode {
            CLOSE => {
                error(data)?;
                self.stop();
            }
            FRAME if data.get("evt").and_then(Json::str) == Some("ERROR") => error(data.get("data")?)?,
            FRAME if data.get("cmd").and_then(Json::str) == Some("DISPATCH") => {
                self.received_dispatch = true;
                self.send_activity();
            }
            _ => {}
        }
        Some(())
    }
}

fn read(mut from: Connection, number: u64) {
    let mut packet = move || {
        let mut head = [0; 8];
        from.read_exact(&mut head).ok()?;
        let [a, b, c, d, e, f, g, h] = head;
        let mut data = Vec::new();
        let length = u32::from_le_bytes([e, f, g, h]);
        (&mut from).take(u64::from(length)).read_to_end(&mut data).ok()?;
        (data.len() == length as usize).then_some(())?;
        Some((u32::from_le_bytes([a, b, c, d]), json::parse(&String::from_utf8_lossy(&data))?))
    };
    while let Some((opcode, data)) = packet() {
        let mut state = state();
        if state.number != number || state.connection.is_none() || state.on_packet(opcode, &data).is_none() {
            return;
        }
    }
}

/// `Connection.open`
#[cfg(windows)]
fn open() -> Option<Connection> {
    (0..10).find_map(|i| Connection::connect(&format!(r"\\?\pipe\discord-ipc-{i}")).ok())
}
#[cfg(unix)]
fn open() -> Option<Connection> {
    let folder = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os);
    let folder = std::path::PathBuf::from(folder.unwrap_or_else(|| "/tmp".into()));
    (0..10).find_map(|i| Connection::connect(folder.join(format!("discord-ipc-{i}"))).ok())
}

pub fn start(app_id: u64) -> bool {
    begin(open(), app_id)
}
fn begin(stream: Option<Connection>, app_id: u64) -> bool {
    let mut state = state();
    state.connection = stream;
    let Some(reader) = state.connection.as_ref().and_then(|c| c.try_clone().ok()) else {
        state.connection = None;
        return false;
    };
    // Java's socket never waits for a reader; this one hardly does
    let _ = reader.set_write_timeout(Some(Duration::from_millis(50)));
    state.number += 1;
    let number = state.number;
    std::thread::spawn(move || read(reader, number));
    state.write(HANDSHAKE, &format!("\"v\":1,\"client_id\":\"{app_id}\""));
    true
}

pub fn set_activity(presence: &RichPresence) {
    let mut state = state();
    if state.connection.is_some() {
        state.queued_activity = Some(presence.to_json());
        if state.received_dispatch {
            state.send_activity();
        }
    }
}

pub fn stop() {
    state().stop();
}

/// `WinConnection`: a named pipe opened as a file.
#[cfg(windows)]
mod pipe {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::{Error, Read, Result, Write};
    use std::os::windows::io::AsRawHandle;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            pipe: *mut c_void,
            buffer: *mut c_void,
            size: u32,
            read: *mut u32,
            available: *mut u32,
            left: *mut u32,
        ) -> i32;
    }

    pub struct Connection {
        file: File,
        closed: Arc<AtomicBool>,
    }

    impl Connection {
        pub fn connect(path: &str) -> Result<Self> {
            let file = File::options().read(true).write(true).open(path)?;
            Ok(Self { file, closed: Arc::default() })
        }
        pub fn try_clone(&self) -> Result<Self> {
            Ok(Self { file: self.file.try_clone()?, closed: self.closed.clone() })
        }
        /// Ends the reader too, whose handle is the pipe's last one then.
        pub fn shutdown(&self, _how: std::net::Shutdown) -> Result<()> {
            self.closed.store(true, Ordering::Relaxed);
            Ok(())
        }
        /// A pipe opened as a file has no time limit.
        pub fn set_write_timeout(&self, _limit: Option<Duration>) -> Result<()> {
            Ok(())
        }
    }

    impl Read for Connection {
        /// Waits as the original does, by asking every 100 ms: a read that waits in the pipe itself
        /// would hold up every write to it.
        fn read(&mut self, to: &mut [u8]) -> Result<usize> {
            if to.is_empty() {
                return Ok(0);
            }
            loop {
                if self.closed.load(Ordering::Relaxed) {
                    return Ok(0);
                }
                let mut available = 0;
                // SAFETY: the handle is open while `self` lives; only `available` is written.
                let ok = unsafe {
                    PeekNamedPipe(
                        self.file.as_raw_handle(),
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut available,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Err(Error::last_os_error());
                }
                if available > 0 {
                    let n = to.len().min(available as usize);
                    return self.file.read(&mut to[..n]);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    impl Write for &Connection {
        fn write(&mut self, from: &[u8]) -> Result<usize> {
            (&self.file).write(from)
        }
        fn flush(&mut self) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn next(s: &mut UnixStream) -> (u32, Json) {
        let mut head = [0; 8];
        s.read_exact(&mut head).unwrap();
        let mut data = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
        s.read_exact(&mut data).unwrap();
        (u32::from_le_bytes(head[..4].try_into().unwrap()), json::parse(std::str::from_utf8(&data).unwrap()).unwrap())
    }

    /// Against a stand-in for Discord, over a pair of sockets of its own.
    #[test]
    fn protocol() {
        let (ours, mut discord) = UnixStream::pair().unwrap();
        discord.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        assert!(begin(Some(ours), 835_240_968_533_049_424));
        let (opcode, hello) = next(&mut discord);
        assert_eq!((opcode, hello.get("v")), (HANDSHAKE, Some(&Json::Number(1.0))));
        assert_eq!(hello.get("client_id").and_then(Json::str), Some("835240968533049424"));
        assert_eq!(hello.get("nonce").and_then(Json::str).unwrap().len(), 36);

        let mut p = RichPresence { details: Some("a \"b\"\n".to_owned()), start: Some(12), ..Default::default() };
        p.small_image = Some(("seasnail".to_owned(), "seasnail8169".to_owned()));
        // waits for the dispatch
        set_activity(&p);
        let ready = br#"{"cmd":"DISPATCH","evt":"READY","data":{"user":{"id":"1"}}}"#;
        discord.write_all(&[&FRAME.to_le_bytes()[..], &(ready.len() as u32).to_le_bytes(), ready].concat()).unwrap();
        let (opcode, o) = next(&mut discord);
        assert_eq!((opcode, o.get("cmd").and_then(Json::str)), (FRAME, Some("SET_ACTIVITY")));
        let args = o.get("args").unwrap();
        assert_eq!(args.get("pid"), Some(&Json::Number(f64::from(std::process::id()))));
        let activity = args.get("activity").unwrap();
        assert_eq!(activity.get("details").and_then(Json::str), Some("a \"b\"\n"));
        assert_eq!(activity.get("state"), None);
        assert_eq!(activity.get("assets").unwrap().get("small_text").and_then(Json::str), Some("seasnail8169"));
        assert_eq!(activity.get("timestamps").unwrap().get("start"), Some(&Json::Number(12.0)));

        // then goes out at once
        p.state = Some("in".to_owned());
        set_activity(&p);
        assert_eq!(next(&mut discord).1.get("args").unwrap().get("activity").unwrap().get("state").and_then(Json::str), Some("in"));

        stop();
        assert_eq!(discord.read(&mut [0; 1]).unwrap(), 0);
    }
}
