//! `systems.proxies`: `Proxies`, `Proxy`, `ProxyType` and `proxies.nbt`. Checking a proxy talks to
//! it over a socket on threads of its own, as Java does. [`dial`] is how the game reaches every server
//! while one is enabled (`mixin/misc/proxy_dial.rs`).
use crate::gui::textbox::ip_filter;
use crate::nbt::{Compound, Tag};
use crate::settings::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

crate::meteor_enum!(pub enum ProxyType { Socks4 => "Socks4", Socks5 => "Socks5" });

#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum Status {
    Unchecked,
    Checking,
    Dead,
    Alive,
}

/// What a check found; shared with the thread that does it.
#[derive(Default)]
pub struct State {
    status: AtomicU8,
    latency: AtomicI64,
}
impl State {
    pub fn status(&self) -> Status {
        [Status::Unchecked, Status::Checking, Status::Dead, Status::Alive][self.status.load(Relaxed) as usize & 3]
    }
    pub fn latency(&self) -> i64 {
        self.latency.load(Relaxed)
    }
}

pub struct Proxy {
    pub settings: Settings,
    pub name: Setting<String>,
    pub kind: Setting<ProxyType>,
    pub address: Setting<String>,
    pub port: Setting<i32>,
    pub enabled: Setting<bool>,
    pub username: Setting<String>,
    pub password: Setting<String>,
    pub state: Arc<State>,
}

impl Proxy {
    fn new() -> Rc<Proxy> {
        let settings = Settings::default();
        let g = settings.default_group();
        let optional = settings.group("Optional");
        let name = g.add(string("name", "The name of the proxy.", ""));
        let kind = g.add(ProxyType::setting("type", "The type of proxy.", ProxyType::Socks5));
        let address = g.add(string("address", "The ip address of the proxy.", "").text(|t| t.filter = Some(ip_filter)));
        let port = g.add(int("port", "The port of the proxy.", 0).range(0, 65535).slider_max(65535).no_slider());
        let enabled = g.add(boolean("enabled", "Whether the proxy is enabled.", true));
        let username = optional.add(string("username", "The username of the proxy.", ""));
        let shown = kind.clone();
        let password = optional
            .add(string("password", "The password of the proxy.", "").visible(move || shown.get() == ProxyType::Socks5));
        Rc::new(Proxy { settings, name, kind, address, port, enabled, username, password, state: Arc::default() })
    }
    /// `new Proxy.Builder().build()`: made switched off.
    pub fn built() -> Rc<Proxy> {
        let p = Proxy::new();
        p.enabled.set(false);
        p
    }
    pub fn resolves(&self) -> bool {
        super::profiles::resolves_at(&self.address.get(), self.port.get())
    }
    fn job(&self) -> Job {
        Job {
            address: self.address.get(),
            port: self.port.get(),
            username: self.username.get(),
            timeout: get().timeout.get().max(0) as u64,
            state: self.state.clone(),
        }
    }
    /// `MeteorExecutor.execute(proxy::checkStatus)`
    pub fn check(&self) {
        let job = self.job();
        std::thread::spawn(move || job.check());
    }
}

/// `Proxy.checkStatus` with what it needs of the proxy.
struct Job {
    address: String,
    port: i32,
    username: String,
    timeout: u64,
    state: Arc<State>,
}

impl Job {
    /// Whether it failed on a timeout, which is worth another try.
    fn check(&self) -> bool {
        if self.state.status.swap(Status::Checking as u8, Relaxed) == Status::Checking as u8 {
            return false;
        }
        let mut timeout = false;
        for try_it in [Job::is_socks4, Job::is_socks5] {
            let before = Instant::now();
            match try_it(self) {
                Ok(true) => {
                    self.state.latency.store(before.elapsed().as_millis() as i64, Relaxed);
                    self.state.status.store(Status::Alive as u8, Relaxed);
                    return false;
                }
                Ok(false) => {}
                Err(e) => timeout |= matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock),
            }
        }
        self.state.status.store(Status::Dead as u8, Relaxed);
        timeout
    }
    fn is_socks4(&self) -> std::io::Result<bool> {
        let mut data = vec![4, 1];
        data.extend((self.port as u16).to_be_bytes());
        match self.address.parse::<IpAddr>() {
            Ok(ip) => {
                // `InetAddress.hashCode`: an IPv4 address itself, the sum of an IPv6 one's parts
                let hash = match ip {
                    IpAddr::V4(ip) => u32::from(ip),
                    IpAddr::V6(ip) => {
                        ip.octets().chunks(4).fold(0u32, |a, b| a.wrapping_add(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
                    }
                };
                data.extend(hash.to_be_bytes());
                data.extend(self.username.as_bytes());
                data.push(0);
            }
            // SOCKS4a
            Err(_) => {
                data.extend([0, 0, 0, 1]);
                data.extend(self.username.as_bytes());
                data.push(0);
                data.extend(self.address.as_bytes());
                data.push(0);
            }
        }
        let answer = self.send(&data, 8)?;
        Ok(answer.len() >= 2 && answer[0] == 0 && answer[1] == 90)
    }
    fn is_socks5(&self) -> std::io::Result<bool> {
        let answer = self.send(&[5, 2, 0, 2], 2)?;
        Ok(answer.len() >= 2 && answer[0] == 5 && (answer[1] == 0 || answer[1] == 2))
    }
    fn send(&self, data: &[u8], read: u64) -> std::io::Result<Vec<u8>> {
        let to = (self.address.as_str(), self.port as u16).to_socket_addrs()?.next().ok_or(ErrorKind::NotFound)?;
        let timeout = (self.timeout > 0).then(|| Duration::from_millis(self.timeout));
        let mut s = match timeout {
            Some(t) => TcpStream::connect_timeout(&to, t)?,
            None => TcpStream::connect(to)?,
        };
        s.set_read_timeout(timeout)?;
        s.write_all(data)?;
        let mut answer = Vec::new();
        s.take(read).read_to_end(&mut answer)?;
        Ok(answer)
    }
}

/// The enabled proxy, for the threads that connect.
#[derive(Clone, PartialEq)]
struct Route {
    kind: ProxyType,
    address: String,
    port: u16,
    username: String,
    password: String,
}

static ROUTE: std::sync::RwLock<Option<Route>> = std::sync::RwLock::new(None);

/// Every frame.
pub fn sync() {
    let route = get().enabled().map(|p| Route {
        kind: p.kind.get(),
        address: p.address.get(),
        port: p.port.get() as u16,
        username: p.username.get(),
        password: p.password.get(),
    });
    if *ROUTE.read().unwrap_or_else(std::sync::PoisonError::into_inner) != route {
        *ROUTE.write().unwrap_or_else(std::sync::PoisonError::into_inner) = route;
    }
}

/// Whether connections go through a proxy, asked on the threads that connect.
pub fn enabled() -> bool {
    ROUTE.read().unwrap_or_else(std::sync::PoisonError::into_inner).is_some()
}

/// A connection to `to` through the enabled proxy (netty's `Socks4ProxyHandler` and `Socks5ProxyHandler`).
pub fn dial(to: std::net::SocketAddr, timeout: Duration) -> Option<std::io::Result<TcpStream>> {
    let route = ROUTE.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone()?;
    Some(route.dial(to, timeout))
}

fn refused(what: &str) -> std::io::Error {
    std::io::Error::new(ErrorKind::ConnectionRefused, format!("proxy: {what}"))
}

impl Route {
    fn dial(&self, to: std::net::SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
        let at = (self.address.as_str(), self.port).to_socket_addrs()?.next().ok_or(ErrorKind::NotFound)?;
        let mut s = TcpStream::connect_timeout(&at, timeout)?;
        // netty gives the proxy ten seconds
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.set_write_timeout(Some(Duration::from_secs(10)))?;
        match self.kind {
            ProxyType::Socks4 => self.socks4(&mut s, to)?,
            ProxyType::Socks5 => self.socks5(&mut s, to)?,
        }
        s.set_read_timeout(None)?;
        s.set_write_timeout(None)?;
        Ok(s)
    }

    fn socks4(&self, s: &mut TcpStream, to: std::net::SocketAddr) -> std::io::Result<()> {
        let mut data = vec![4, 1];
        data.extend(to.port().to_be_bytes());
        // an address SOCKS4 has no form for goes as a name (SOCKS4a)
        let name = match to.ip().to_canonical() {
            IpAddr::V4(ip) => {
                data.extend(ip.octets());
                None
            }
            IpAddr::V6(ip) => {
                data.extend([0, 0, 0, 1]);
                Some(ip.to_string())
            }
        };
        data.extend(self.username.as_bytes());
        data.push(0);
        if let Some(name) = name {
            data.extend(name.as_bytes());
            data.push(0);
        }
        s.write_all(&data)?;
        let mut answer = [0; 8];
        s.read_exact(&mut answer)?;
        if answer[1] == 90 { Ok(()) } else { Err(refused(&format!("status {}", answer[1]))) }
    }

    fn socks5(&self, s: &mut TcpStream, to: std::net::SocketAddr) -> std::io::Result<()> {
        let login = !(self.username.is_empty() && self.password.is_empty());
        s.write_all(if login { &[5, 2, 0, 2] } else { &[5, 1, 0] })?;
        let mut answer = [0; 2];
        s.read_exact(&mut answer)?;
        match answer {
            [5, 0] => {}
            [5, 2] if login => {
                let (name, word) = (self.username.as_bytes(), self.password.as_bytes());
                let (name, word) = (&name[..name.len().min(255)], &word[..word.len().min(255)]);
                let mut data = vec![1, name.len() as u8];
                data.extend(name);
                data.push(word.len() as u8);
                data.extend(word);
                s.write_all(&data)?;
                s.read_exact(&mut answer)?;
                if answer[1] != 0 {
                    return Err(refused("authStatus: FAILURE"));
                }
            }
            _ => return Err(refused("unexpected authMethod")),
        }
        let mut data = vec![5, 1, 0];
        match to.ip().to_canonical() {
            IpAddr::V4(ip) => {
                data.push(1);
                data.extend(ip.octets());
            }
            IpAddr::V6(ip) => {
                data.push(4);
                data.extend(ip.octets());
            }
        }
        data.extend(to.port().to_be_bytes());
        s.write_all(&data)?;
        let mut head = [0; 4];
        s.read_exact(&mut head)?;
        if head[1] != 0 {
            return Err(refused(&format!("status {}", head[1])));
        }
        let rest = match head[3] {
            1 => 4,
            4 => 16,
            _ => {
                let mut n = [0];
                s.read_exact(&mut n)?;
                usize::from(n[0])
            }
        };
        s.read_exact(&mut vec![0; rest + 2])
    }
}

pub struct Proxies {
    pub settings: Settings,
    threads: Setting<i32>,
    timeout: Setting<i32>,
    tries: Setting<i32>,
    sort: Setting<bool>,
    prune_dead: Setting<bool>,
    prune_latency: Setting<i32>,
    prune_excess: Setting<i32>,
    list: RefCell<Vec<Rc<Proxy>>>,
    refreshing: Arc<AtomicBool>,
}

thread_local! {
    static PROXIES: Rc<Proxies> = Rc::new(Proxies::new());
}
pub fn get() -> Rc<Proxies> {
    PROXIES.with(Clone::clone)
}

impl Proxies {
    fn new() -> Self {
        let settings = Settings::default();
        let refresh = settings.group("Refreshing");
        let cleanup = settings.group("Cleanup");
        Proxies {
            threads: refresh
                .add(int("threads", "The number of concurrent threads to check proxies with.", 8).min(0).slider(0, 32)),
            timeout: refresh
                .add(int("timeout", "The timeout in milliseconds for checking proxies.", 5000).min(0).slider(0, 15000)),
            tries: refresh.add(
                int("retries-on-timeout", "How many additional times to check a proxy if the check times out.", 1)
                    .min(0)
                    .slider(0, 5),
            ),
            sort: cleanup.add(boolean("sort-by-latency", "Whether to sort the proxy list by latency.", true)),
            prune_dead: cleanup.add(boolean("prune-dead", "Whether to prune dead proxies.", true)),
            prune_latency: cleanup.add(
                int("prune-by-latency", "Prune proxies at or above this latency in ms. 0 to disable.", 2000)
                    .min(0)
                    .slider(0, 10000),
            ),
            prune_excess: cleanup.add(
                int(
                    "prune-to-count",
                    "If in excess, prune the number of proxies to this count. 0 to disable. Prioritises by latency.",
                    0,
                )
                .slider(0, 25),
            ),
            settings,
            list: RefCell::default(),
            refreshing: Arc::default(),
        }
    }
    pub fn all(&self) -> Vec<Rc<Proxy>> {
        self.list.borrow().clone()
    }
    pub fn refreshing(&self) -> bool {
        self.refreshing.load(Relaxed)
    }
    /// `false` when there is one with this type, address and port.
    pub fn add(&self, proxy: &Rc<Proxy>) -> bool {
        let same = |p: &Rc<Proxy>| {
            p.kind.get() == proxy.kind.get() && p.address.get() == proxy.address.get() && p.port.get() == proxy.port.get()
        };
        if self.list.borrow().iter().any(same) {
            return false;
        }
        if self.list.borrow().is_empty() {
            proxy.enabled.set(true);
        }
        self.list.borrow_mut().push(proxy.clone());
        save();
        true
    }
    pub fn remove(&self, proxy: &Rc<Proxy>) {
        self.list.borrow_mut().retain(|p| !Rc::ptr_eq(p, proxy));
        save();
    }
    pub fn enabled(&self) -> Option<Rc<Proxy>> {
        self.list.borrow().iter().find(|p| p.enabled.get()).cloned()
    }
    pub fn set_enabled(&self, proxy: &Proxy, enabled: bool) {
        for p in self.all() {
            p.enabled.set(false);
        }
        proxy.enabled.set(enabled);
        save();
    }
    /// `checkProxies`: all of them, or the ones not checked yet.
    pub fn check(&self, all: bool) {
        if self.list.borrow().is_empty() || self.refreshing.swap(true, Relaxed) {
            return;
        }
        let jobs: VecDeque<(Job, i32)> = self
            .list
            .borrow()
            .iter()
            .filter(|p| all || p.state.status() == Status::Unchecked)
            .map(|p| (p.job(), 0))
            .collect();
        let (threads, tries, refreshing) = (self.threads.get(), self.tries.get(), self.refreshing.clone());
        std::thread::spawn(move || {
            let queue = Mutex::new(jobs);
            let next = || queue.lock().ok().and_then(|mut q| q.pop_front());
            std::thread::scope(|s| {
                for _ in 0..threads {
                    s.spawn(|| {
                        while let Some((job, checks)) = next() {
                            if job.check() && checks <= tries {
                                if let Ok(mut q) = queue.lock() {
                                    q.push_back((job, checks + 1));
                                }
                            }
                        }
                    });
                }
            });
            refreshing.store(false, Relaxed);
        });
    }
    pub fn clean(&self) {
        if self.refreshing() {
            return;
        }
        let latency = |p: &Rc<Proxy>| if p.state.status() == Status::Alive { p.state.latency() } else { i64::MAX };
        let mut list = self.list.borrow_mut();
        list.retain(|p| {
            let dead = self.prune_dead.get() && p.state.status() == Status::Dead;
            let slow = self.prune_latency.get() != 0
                && p.state.status() == Status::Alive
                && p.state.latency() >= self.prune_latency.get() as i64;
            !dead && !slow
        });
        let mut sorted = list.clone();
        sorted.sort_by_key(latency);
        let keep = self.prune_excess.get();
        if keep > 0 && (keep as usize) < sorted.len() {
            sorted.truncate(keep as usize);
            list.retain(|p| sorted.iter().any(|o| Rc::ptr_eq(o, p)));
        }
        if self.sort.get() {
            *list = sorted;
        }
    }
}

pub fn to_tag() -> Compound {
    let all = get();
    let mut t = Compound::new();
    t.put("settings", Tag::Compound(all.settings.to_tag()));
    let one = |p: &Rc<Proxy>| {
        let mut t = Compound::new();
        t.put("settings", Tag::Compound(p.settings.to_tag()));
        Tag::Compound(t)
    };
    t.put("proxies", Tag::list(all.all().iter().map(one).collect()));
    t
}

pub fn from_tag(t: &Compound) {
    let all = get();
    if t.contains("settings") {
        all.settings.from_tag(&t.compound("settings"));
    }
    let list = t.list("proxies").iter().filter_map(Tag::as_compound).map(|c| {
        let p = Proxy::new();
        if let Some(s) = c.get("settings").and_then(Tag::as_compound) {
            p.settings.from_tag(s);
        }
        p
    });
    all.list.replace(list.collect());
}

pub fn load() {
    if let Some(t) = super::read("proxies") {
        from_tag(&t);
    }
}
pub fn save() {
    super::write("proxies", &to_tag());
}

// ---------------------------------------------------------------- import

/// `ProxiesImportScreen`: a line as one of `PROXY_PATTERN`, `PROXY_PATTERN_WEBSHARE` and
/// `PROXY_PATTERN_URI`.
pub fn parse(line: &str) -> Option<Rc<Proxy>> {
    let make = |address: &str, port: i32, name: Option<&str>, kind: ProxyType, user: &str, pass: &str| {
        let address = strip_zeros(address);
        let p = Proxy::built();
        p.name.set(name.map_or_else(|| format!("{address}:{port}"), str::to_owned));
        p.address.set(address);
        p.port.set(port);
        p.kind.set(kind);
        p.username.set(user.to_owned());
        p.password.set(pass.to_owned());
        p
    };
    // name=address:port@socks4
    {
        let (rest, kind) = match line.rsplit_once('@') {
            Some((rest, k)) if k.eq_ignore_ascii_case("socks4") => (rest, ProxyType::Socks4),
            Some((rest, k)) if k.eq_ignore_ascii_case("socks5") => (rest, ProxyType::Socks5),
            _ => (line, ProxyType::Socks4),
        };
        let (name, rest) = match rest.split_once('=') {
            Some((name, rest)) => (Some(name), rest),
            None => (None, rest),
        };
        let name_ok = name.is_none_or(|n| !n.is_empty() && n.chars().all(|c| word(c) || space(c)));
        if let Some((address, port)) = endpoint(rest).filter(|_| name_ok) {
            return Some(make(address, port, name, kind, "", ""));
        }
    }
    // address:port:user:password
    {
        let mut parts = line.splitn(4, ':');
        if let (Some(address), Some(port), Some(user), pass) = (parts.next(), parts.next(), parts.next(), parts.next()) {
            let filled = !user.is_empty() && pass.is_none_or(|p| !p.is_empty());
            if let Some(port) = port_of(port).filter(|_| filled && is_address(address)) {
                return Some(make(address, port, None, ProxyType::Socks5, user, pass.unwrap_or("")));
            }
        }
    }
    // socks5://user:password@address:port
    let (scheme, rest) = match line.split_once("://") {
        Some((s @ ("socks" | "socks4" | "socks5"), rest)) => (Some(s), rest),
        Some(_) => return None,
        None => (None, line),
    };
    let (login, rest) = match rest.split_once('@') {
        Some((login, rest)) => (Some(login), rest),
        None => (None, rest),
    };
    let (user, pass) = match login.map(|l| l.split_once(':').map_or((l, None), |(u, p)| (u, Some(p)))) {
        Some((u, p)) => (Some(u), p),
        None => (None, None),
    };
    let part = |s: Option<&str>| s.is_none_or(|s| !s.is_empty() && s.chars().all(|c| word(c) || c == '~' || c == '-'));
    let (address, port) = endpoint(rest).filter(|_| part(user) && part(pass))?;
    let kind = match scheme {
        Some("socks4") => ProxyType::Socks4,
        Some(_) => ProxyType::Socks5,
        // if it has a password it's a socks5 proxy
        None if pass.is_some() => ProxyType::Socks5,
        None => ProxyType::Socks4,
    };
    Some(make(address, port, None, kind, user.unwrap_or(""), pass.unwrap_or("")))
}

fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
/// `\s`
fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

fn endpoint(s: &str) -> Option<(&str, i32)> {
    let (address, port) = s.split_once(':')?;
    let port = port_of(port)?;
    is_address(address).then_some((address, port))
}

/// `(?!0)` and up to 65535
fn port_of(s: &str) -> Option<i32> {
    let digits = (1..=5).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) && !s.starts_with('0');
    s.parse().ok().filter(|p| digits && *p <= 65535)
}

/// `(?:0*(?:\d|[1-9]\d|1\d\d|2[0-4]\d|25[0-5])(?:\.(?!:)|)){4}`: four numbers up to 255 with any
/// zeros before them. As in the pattern, the dots between them may be left out.
fn is_address(s: &str) -> bool {
    fn numbers(s: &[u8], left: usize) -> bool {
        if left == 0 {
            return s.is_empty();
        }
        let zeros = s.iter().take_while(|b| **b == b'0').count();
        (0..=zeros).any(|skip| {
            let s = &s[skip..];
            (1..=3.min(s.len())).any(|n| {
                let number = &s[..n];
                let fits = number.iter().all(u8::is_ascii_digit)
                    && (n == 1 || number[0] != b'0')
                    && number.iter().fold(0u32, |a, b| a * 10 + (b - b'0') as u32) <= 255;
                let rest = &s[n..];
                fits && (numbers(rest, left - 1)
                    // a dot with nothing after it is right before the `:`
                    || (rest.len() > 1 && rest[0] == b'.' && numbers(&rest[1..], left - 1)))
            })
        })
    }
    // more than any address needs, and no line can keep the search busy
    s.len() <= 64 && numbers(s.as_bytes(), 4)
}

/// `replaceAll("\\b0+\\B", "")`
fn strip_zeros(address: &str) -> String {
    let number = |n: &str| {
        let short = n.trim_start_matches('0');
        if short.is_empty() { n[n.len().saturating_sub(1)..].to_owned() } else { short.to_owned() }
    };
    address.split('.').map(number).collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(line: &str) -> Option<(String, String, i32, ProxyType, String, String)> {
        parse(line).map(|p| (p.name.get(), p.address.get(), p.port.get(), p.kind.get(), p.username.get(), p.password.get()))
    }

    #[test]
    fn lines_as_the_patterns_take_them() {
        use ProxyType::*;
        let is = |line: &str, name: &str, address: &str, port, kind, user: &str, pass: &str| {
            assert_eq!(all(line), Some((name.into(), address.into(), port, kind, user.into(), pass.into())), "{line}");
        };
        is("1.2.3.4:1080", "1.2.3.4:1080", "1.2.3.4", 1080, Socks4, "", "");
        is("my proxy=010.0.000.255:80@SOCKS5", "my proxy", "10.0.0.255", 80, Socks5, "", "");
        is("1.2.3.4:1080:me:pa:ss", "1.2.3.4:1080", "1.2.3.4", 1080, Socks5, "me", "pa:ss");
        is("socks://1.2.3.4:1", "1.2.3.4:1", "1.2.3.4", 1, Socks5, "", "");
        is("socks4://me@1.2.3.4:1", "1.2.3.4:1", "1.2.3.4", 1, Socks4, "me", "");
        is("me:pw@1.2.3.4:65535", "1.2.3.4:65535", "1.2.3.4", 65535, Socks5, "me", "pw");
        for bad in ["", "1.2.3:80", "1.2.3.256:80", "1.2.3.4:0", "1.2.3.4:65536", "1.2.3.4.:80", "1.2.3.4", "http://1.2.3.4:80", "a-b=1.2.3.4:80"] {
            assert_eq!(all(bad), None, "{bad}");
        }
    }
}

#[cfg(test)]
mod dial_tests {
    use super::*;
    use std::net::TcpListener;

    /// A proxy that expects each of `script`'s questions, gives its answer, and then greets.
    fn proxy(script: Vec<(Vec<u8>, Vec<u8>)>) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            for (question, answer) in script {
                let mut got = vec![0; question.len()];
                s.read_exact(&mut got).unwrap();
                assert_eq!(got, question);
                s.write_all(&answer).unwrap();
            }
            s.write_all(b"hi").ok();
        });
        (port, thread)
    }

    fn route(kind: ProxyType, port: u16, username: &str, password: &str) -> Route {
        Route { kind, address: "127.0.0.1".into(), port, username: username.into(), password: password.into() }
    }

    fn greeting(route: &Route) -> std::io::Result<[u8; 2]> {
        let mut s = route.dial("1.2.3.4:25565".parse().unwrap(), Duration::from_secs(5))?;
        let mut hi = [0; 2];
        s.read_exact(&mut hi)?;
        Ok(hi)
    }

    #[test]
    fn socks4_and_socks5() {
        let (port, t) = proxy(vec![(b"\x04\x01\x63\xdd\x01\x02\x03\x04me\0".to_vec(), vec![0, 90, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(greeting(&route(ProxyType::Socks4, port, "me", "")).unwrap(), *b"hi");
        t.join().unwrap();
        let connect = vec![5, 1, 0, 1, 1, 2, 3, 4, 0x63, 0xdd];
        let done = vec![5, 0, 0, 1, 9, 9, 9, 9, 0, 1];
        let (port, t) = proxy(vec![(vec![5, 1, 0], vec![5, 0]), (connect.clone(), done.clone())]);
        assert_eq!(greeting(&route(ProxyType::Socks5, port, "", "")).unwrap(), *b"hi");
        t.join().unwrap();
        let login = b"\x01\x02me\x02pw".to_vec();
        let (port, t) = proxy(vec![(vec![5, 2, 0, 2], vec![5, 2]), (login.clone(), vec![1, 0]), (connect, done)]);
        assert_eq!(greeting(&route(ProxyType::Socks5, port, "me", "pw")).unwrap(), *b"hi");
        t.join().unwrap();
        let (port, t) = proxy(vec![(vec![5, 2, 0, 2], vec![5, 2]), (login, vec![1, 1])]);
        assert!(greeting(&route(ProxyType::Socks5, port, "me", "pw")).is_err());
        t.join().unwrap();
    }
}
