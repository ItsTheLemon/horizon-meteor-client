//! `systems.modules.misc.swarm`: one host sends its `.swarm` commands to up to 50 workers over TCP.
//! Java talks to the chat from the sockets' threads; here they leave what they say in [`SAID`], which
//! the client tick reads out.
use crate::gui::controls::button;
use crate::gui::widget::{Container, HList, VList};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, int, string};
use crate::{chat, pathing};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

crate::meteor_enum!(pub enum Mode { Host => "Host", Worker => "Worker" });

enum Said {
    Info(String),
    Error(String),
    /// A command line from the host.
    Command(String),
}

static SAID: Mutex<Vec<Said>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}
fn say(s: Said) {
    lock(&SAID).push(s);
}
fn trace(e: &std::io::Error) {
    eprintln!("[meteor-client] Swarm: {e}");
}

/// `InetAddress.getHostAddress`
fn host_address(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => ip.segments().map(|s| format!("{s:x}")).join(":"),
    }
}
/// `getIp`
fn shown_ip(ip: IpAddr) -> String {
    let ip = host_address(ip);
    if ip == "127.0.0.1" { "localhost".to_owned() } else { ip }
}

/// `DataOutputStream.writeUTF`
fn write_utf(s: &str) -> Result<Vec<u8>, String> {
    let mut out = vec![0, 0];
    for c in s.encode_utf16() {
        let c = u32::from(c);
        match c {
            1..=0x7F => out.push(c as u8),
            0 | 0x80..=0x7FF => out.extend([0xC0 | (c >> 6) as u8, 0x80 | (c & 0x3F) as u8]),
            _ => out.extend([0xE0 | (c >> 12) as u8, 0x80 | (c >> 6 & 0x3F) as u8, 0x80 | (c & 0x3F) as u8]),
        }
    }
    let length = u16::try_from(out.len() - 2).map_err(|_| "UTFDataFormatException: encoded string too long".to_owned())?;
    out[..2].copy_from_slice(&length.to_be_bytes());
    Ok(out)
}

/// `DataInputStream.readUTF`
fn read_utf(from: &mut impl Read) -> std::io::Result<String> {
    let mut length = [0; 2];
    from.read_exact(&mut length)?;
    let mut data = vec![0; usize::from(u16::from_be_bytes(length))];
    from.read_exact(&mut data)?;
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "malformed input");
    let mut units = Vec::with_capacity(data.len());
    let mut it = data.into_iter().map(u16::from);
    let mut more = |it: &mut dyn Iterator<Item = u16>| it.next().filter(|b| b & 0xC0 == 0x80).map(|b| b & 0x3F).ok_or_else(bad);
    while let Some(b) = it.next() {
        units.push(match b >> 4 {
            0..=7 => b,
            12 | 13 => (b & 0x1F) << 6 | more(&mut it)?,
            14 => {
                let high = (b & 0x0F) << 12 | more(&mut it)? << 6;
                high | more(&mut it)?
            }
            _ => return Err(bad()),
        });
    }
    Ok(String::from_utf16_lossy(&units))
}

/// `SwarmConnection`: a worker, as its host sees it.
pub struct Connection {
    socket: TcpStream,
    peer: SocketAddr,
    message: Mutex<Option<String>>,
    wake: Condvar,
    interrupted: AtomicBool,
}
impl Connection {
    fn new(socket: TcpStream, peer: SocketAddr) -> Arc<Connection> {
        let _ = socket.set_nonblocking(false);
        let c = Arc::new(Connection {
            socket,
            peer,
            message: Mutex::new(None),
            wake: Condvar::new(),
            interrupted: AtomicBool::new(false),
        });
        let me = c.clone();
        std::thread::spawn(move || me.run());
        c
    }
    fn run(&self) {
        say(Said::Info(format!("New worker connected on {}.", shown_ip(self.peer.ip()))));
        let mut message = lock(&self.message);
        while !self.interrupted.load(Ordering::Relaxed) {
            let Some(text) = message.take() else {
                message = self.wake.wait(message).unwrap_or_else(std::sync::PoisonError::into_inner);
                continue;
            };
            drop(message);
            let sent = write_utf(&text).and_then(|d| (&self.socket).write_all(&d).map_err(|e| e.to_string()));
            if let Err(e) = sent {
                say(Said::Error("Encountered error when sending command.".to_owned()));
                eprintln!("[meteor-client] Swarm: {e}");
            }
            message = lock(&self.message);
        }
    }
    fn send(&self, message: &str) {
        *lock(&self.message) = Some(message.to_owned());
        self.wake.notify_all();
    }
    fn disconnect(&self) {
        let _ = self.socket.shutdown(Shutdown::Both);
        say(Said::Info(format!("Worker disconnected on ip: {}.", host_address(self.peer.ip()))));
        self.interrupted.store(true, Ordering::Relaxed);
        self.wake.notify_all();
    }
    pub fn connection(&self) -> String {
        format!("{}:{}", shown_ip(self.peer.ip()), self.peer.port())
    }
}

const MOST: usize = 50;

struct Serving {
    /// Gone once closed.
    listener: Mutex<Option<TcpListener>>,
    connections: Mutex<Vec<Arc<Connection>>>,
}

/// `SwarmHost`. Without a socket (its port was taken) it stays as Java's does: neither listening nor
/// ever closed, until another takes its place.
pub struct SwarmHost {
    port: u16,
    socket: Option<Arc<Serving>>,
}
impl SwarmHost {
    fn new(host: &mut dyn ClientHost, port: u16) -> Self {
        // `new ServerSocket(port)`: every address
        match TcpListener::bind(("::", port)).or_else(|_| TcpListener::bind(("0.0.0.0", port))) {
            Ok(listener) => Self::on(listener),
            Err(e) => {
                chat::error_prefix(host, "Swarm", &format!("Couldn't start a server on port {port}."));
                trace(&e);
                SwarmHost { port, socket: None }
            }
        }
    }
    fn on(listener: TcpListener) -> Self {
        let port = listener.local_addr().map_or(0, |a| a.port());
        // the thread looks for its end between two connections
        let _ = listener.set_nonblocking(true);
        let serving = Arc::new(Serving { listener: Mutex::new(Some(listener)), connections: Mutex::default() });
        let s = serving.clone();
        std::thread::spawn(move || s.run(port));
        SwarmHost { port, socket: Some(serving) }
    }
    /// False: `disconnect()` failed on the missing socket.
    fn disconnect(&self) -> bool {
        let Some(s) = &self.socket else { return false };
        for c in lock(&s.connections).iter() {
            c.disconnect();
        }
        *lock(&s.listener) = None;
        say(Said::Info(format!("Server closed on port {}.", self.port)));
        true
    }
    pub fn send_message(&self, message: &str) {
        for c in self.connections() {
            c.send(message);
        }
    }
    /// The workers, by the index Java gives them: none is ever taken off the list.
    pub fn connections(&self) -> Vec<Arc<Connection>> {
        self.socket.as_ref().map_or_else(Vec::new, |s| lock(&s.connections).clone())
    }
    pub fn most(&self) -> usize {
        MOST
    }
}
impl Serving {
    fn run(&self, port: u16) {
        say(Said::Info(format!("Listening for incoming connections on port {port}.")));
        // beyond the fiftieth: open, but of no use
        let mut idle = Vec::new();
        loop {
            let accepted = lock(&self.listener).as_ref().map(TcpListener::accept);
            match accepted {
                Some(Ok((socket, peer))) => {
                    let mut all = lock(&self.connections);
                    if all.len() < MOST { all.push(Connection::new(socket, peer)) } else { idle.push(socket) }
                }
                Some(Err(e)) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
                Some(Err(e)) => {
                    say(Said::Error("Error making a connection to worker.".to_owned()));
                    trace(&e);
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => {
                    // closing the socket fails the `accept()` that waits on it
                    say(Said::Error("Error making a connection to worker.".to_owned()));
                    return;
                }
            }
        }
    }
}

struct Joined {
    socket: TcpStream,
    peer: SocketAddr,
    interrupted: AtomicBool,
}
impl Joined {
    fn run(&self) {
        say(Said::Info(format!("Connected to Swarm host on at {} on port {}.", shown_ip(self.peer.ip()), self.peer.port())));
        let mut from = &self.socket;
        while !self.interrupted.load(Ordering::Relaxed) {
            match read_utf(&mut from) {
                Ok(read) if read.starts_with("swarm") => {
                    say(Said::Info(format!("Received command: (highlight){read}")));
                    say(Said::Command(read));
                }
                Ok(_) => {}
                Err(e) => {
                    // also what closing it from this side comes to
                    say(Said::Error("Error in connection to host.".to_owned()));
                    trace(&e);
                    self.disconnect();
                    return;
                }
            }
        }
    }
    fn disconnect(&self) {
        let _ = self.socket.shutdown(Shutdown::Both);
        say(Said::Info("Disconnected from host.".to_owned()));
        self.interrupted.store(true, Ordering::Relaxed);
    }
}

/// `SwarmWorker`; without a socket like [`SwarmHost`].
pub struct SwarmWorker {
    socket: Option<Arc<Joined>>,
    /// The block to mine.
    pub target: RefCell<Option<String>>,
}
impl SwarmWorker {
    pub fn new(host: &mut dyn ClientHost, ip: &str, port: u16) -> Self {
        let socket = match Self::connect(ip, port) {
            Ok(s) => Some(s),
            Err(e) => {
                chat::warning_prefix(host, "Swarm", &format!("Server not found at {ip} on port {port}."));
                trace(&e);
                None
            }
        };
        SwarmWorker { socket, target: RefCell::default() }
    }
    /// `new Socket(ip, port)`: the name's first address, IPv4 before IPv6.
    fn connect(ip: &str, port: u16) -> std::io::Result<Arc<Joined>> {
        let mut all: Vec<SocketAddr> = (ip, port).to_socket_addrs()?.collect();
        all.sort_by_key(SocketAddr::is_ipv6);
        let peer = *all.first().ok_or(std::io::ErrorKind::NotFound)?;
        let joined = Arc::new(Joined { socket: TcpStream::connect(peer)?, peer, interrupted: AtomicBool::new(false) });
        let j = joined.clone();
        std::thread::spawn(move || j.run());
        Ok(joined)
    }
    fn disconnect(&self) -> bool {
        let Some(s) = &self.socket else { return false };
        s.disconnect();
        crate::gui::later_quietly(|host| pathing::stop(host));
        true
    }
    fn tick(&self, host: &dyn ClientHost) {
        if let Some(target) = self.target.take() {
            pathing::stop(host);
            pathing::mine(host, &[&target]);
        }
    }
    /// None where Java's fails: there is no connection.
    pub fn connection(&self) -> Option<String> {
        self.socket.as_ref().map(|s| format!("{}:{}", shown_ip(s.peer.ip()), s.peer.port()))
    }
}

pub struct Swarm {
    pub mode: Setting<Mode>,
    ip_address: Setting<String>,
    server_port: Setting<i32>,
    pub host: RefCell<Option<Rc<SwarmHost>>>,
    pub worker: RefCell<Option<Rc<SwarmWorker>>>,
}

thread_local! {
    static SWARM: RefCell<Option<Rc<Swarm>>> = const { RefCell::new(None) };
}

/// `Modules.get().get(Swarm.class)`
pub fn get() -> Option<Rc<Swarm>> {
    SWARM.with_borrow(Clone::clone)
}

struct Events(Rc<Swarm>);

pub fn register() {
    let info = Info::new(
        Category::Misc,
        "swarm",
        "Allows you to control multiple instances of Meteor from one central host.",
    );
    crate::modules::add(info, |settings| {
        let sg = settings.default_group();
        let mode = sg.add(Mode::setting("mode", "What type of client to run.", Mode::Host));
        let m = mode.clone();
        let ip_address = sg.add(
            string("ip", "The IP address of the host server.", "localhost").visible(move || m.get() == Mode::Worker),
        );
        let server_port = sg.add(int("port", "The port used for connections.", 6969).range(1, 65535).no_slider());
        let swarm =
            Rc::new(Swarm { mode, ip_address, server_port, host: RefCell::default(), worker: RefCell::default() });
        SWARM.set(Some(swarm.clone()));
        Events(swarm)
    });
}

impl Swarm {
    pub fn close(&self) {
        // a failure leaves the rest as it is
        let host = self.host.borrow().clone();
        if let Some(h) = host {
            if !h.disconnect() {
                return;
            }
            self.host.replace(None);
        }
        let worker = self.worker.borrow().clone();
        if let Some(w) = worker {
            if !w.disconnect() {
                return;
            }
            self.worker.replace(None);
        }
    }

    /// `isHost()`, and the host.
    pub fn as_host(&self) -> Option<Rc<SwarmHost>> {
        self.host.borrow().clone().filter(|_| self.mode.get() == Mode::Host)
    }

    /// `isWorker()`, and the worker.
    pub fn as_worker(&self) -> Option<Rc<SwarmWorker>> {
        let interrupted = |w: &SwarmWorker| w.socket.as_ref().is_some_and(|s| s.interrupted.load(Ordering::Relaxed));
        self.worker.borrow().clone().filter(|w| self.mode.get() == Mode::Worker && !interrupted(w))
    }

    /// The "Start" button.
    fn start(&self, host: &mut dyn ClientHost) {
        if !crate::modules::is_active("swarm") {
            return;
        }
        self.close();
        let port = self.server_port.get() as u16;
        if self.mode.get() == Mode::Host {
            let new = Rc::new(SwarmHost::new(host, port));
            self.host.replace(Some(new));
        } else {
            let new = Rc::new(SwarmWorker::new(host, &self.ip_address.get(), port));
            self.worker.replace(Some(new));
        }
    }
}

/// `TickEvent.Post`, whether the module is on or not: what the sockets had to say.
pub fn tick_post(host: &mut dyn ClientHost) {
    let said = std::mem::take(&mut *lock(&SAID));
    for s in said {
        match s {
            Said::Info(m) => chat::info_prefix(host, "Swarm", &m),
            Said::Error(m) => chat::error_prefix(host, "Swarm", &m),
            Said::Command(line) => {
                if let Err(e) = crate::commands::dispatch(host, &line) {
                    chat::error(host, "Error fetching command.");
                    eprintln!("[meteor-client] {e}");
                }
            }
        }
    }
}

impl Behaviour for Events {
    fn info_string(&self) -> Option<String> {
        Some(self.0.mode.get().text().to_owned())
    }
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.0.close();
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.0.close();
    }
    // `onGameJoin` toggles too, but Java subscribes a module only once that event is on its way: it never runs
    fn game_left(&mut self, m: &Module, _: &mut dyn ClientHost) {
        self.0.close();
        m.queue_toggle();
    }
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if let Some(w) = self.0.as_worker() {
            w.tick(host);
        }
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        let mut b = HList::default();
        let me = self.0.clone();
        b.add(button("Start", move |cx, _| {
            let me = me.clone();
            cx.later(move |host| me.start(host));
        }))
        .expand_x();
        let me = self.0.clone();
        b.add(button("Stop", move |_, _| me.close())).expand_x();
        list.add(b).expand_x();
        list.add(button("Guide", |_, _| {
            let url = "https://github.com/MeteorDevelopment/meteor-client/wiki/Swarm-Guide";
            let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
        }))
        .expand_x();
        Some(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modified_utf8() {
        let text = "swarm exec é\0€𝄞";
        let data = write_utf(text).unwrap();
        assert_eq!(&data[2..14], b"swarm exec \xC3");
        assert_eq!(data[15..17], [0xC0, 0x80]);
        assert_eq!(read_utf(&mut &data[..]).unwrap(), text);
        assert!(write_utf(&"x".repeat(65536)).is_err());
        assert!(read_utf(&mut &data[..data.len() - 1]).is_err());
        assert!(read_utf(&mut &[0u8, 1, 0x80][..]).is_err());
    }

    #[test]
    fn addresses() {
        assert_eq!(shown_ip("::ffff:127.0.0.1".parse().unwrap()), "localhost");
        assert_eq!(shown_ip("::1".parse().unwrap()), "0:0:0:0:0:0:0:1");
    }

    /// A host and a worker of it on this machine.
    #[test]
    fn commands_travel() {
        let wait = |done: &dyn Fn(&[Said]) -> bool| {
            for _ in 0..200 {
                if done(&lock(&SAID)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("nothing came");
        };
        let host = SwarmHost::on(TcpListener::bind("127.0.0.1:0").unwrap());
        let worker = SwarmWorker::connect("localhost", host.port).unwrap();
        wait(&|s| s.iter().any(|s| matches!(s, Said::Info(m) if m == "New worker connected on localhost.")));
        assert_eq!(host.connections().len(), 1);
        host.send_message("hello");
        std::thread::sleep(Duration::from_millis(50));
        host.send_message("swarm stop");
        wait(&|s| s.iter().any(|s| matches!(s, Said::Command(c) if c == "swarm stop")));
        assert!(!lock(&SAID).iter().any(|s| matches!(s, Said::Command(c) if c == "hello")));
        assert!(host.disconnect());
        wait(&|s| s.iter().any(|s| matches!(s, Said::Info(m) if m == "Disconnected from host.")));
        assert!(worker.interrupted.load(Ordering::Relaxed));
        // the port is free again at once
        assert!(TcpListener::bind(("127.0.0.1", host.port)).is_ok());
        wait(&|s| s.iter().any(|s| matches!(s, Said::Error(m) if m == "Error making a connection to worker.")));
    }
}
