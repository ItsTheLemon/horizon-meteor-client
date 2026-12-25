//! A small JSON reader for the web answers some commands and modules use, and Gson's dates.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// A member that is there and not null.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(o) => o.iter().find(|(k, v)| k == key && *v != Json::Null).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn items(&self) -> Vec<Json> {
        match self {
            Json::Array(a) => a.clone(),
            _ => Vec::new(),
        }
    }
    pub fn truthy(&self) -> bool {
        *self == Json::Bool(true)
    }
}

/// `text` as a JSON string, as Gson's writer escapes it.
pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' || matches!(c, '\u{2028}' | '\u{2029}') => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn parse(text: &str) -> Option<Json> {
    let mut p = Parser { s: text.as_bytes(), i: 0, depth: 0 };
    let v = p.value()?;
    p.space();
    (p.i == p.s.len()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let hit = self.s.get(self.i) == Some(&c);
        self.i += usize::from(hit);
        hit
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.s[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self) -> Option<Json> {
        self.space();
        self.depth += 1;
        if self.depth > 128 {
            return None;
        }
        let v = match self.s.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut out = Vec::new();
                while !self.eat(b'}') {
                    if !out.is_empty() && !self.eat(b',') {
                        return None;
                    }
                    self.space();
                    let key = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    out.push((key, self.value()?));
                }
                Json::Object(out)
            }
            b'[' => {
                self.i += 1;
                let mut out = Vec::new();
                while !self.eat(b']') {
                    if !out.is_empty() && !self.eat(b',') {
                        return None;
                    }
                    out.push(self.value()?);
                }
                Json::Array(out)
            }
            b'"' => Json::String(self.string()?),
            b't' => self.word("true", Json::Bool(true))?,
            b'f' => self.word("false", Json::Bool(false))?,
            b'n' => self.word("null", Json::Null)?,
            _ => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                Json::Number(std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()?)
            }
        };
        self.depth -= 1;
        Some(v)
    }
    fn hex(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut u = self.hex()?;
                            if (0xD800..0xDC00).contains(&u) && self.s[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                u = 0x10000 + ((u - 0xD800) << 10) + self.hex()?.wrapping_sub(0xDC00);
                            }
                            char::from_u32(u).unwrap_or('\u{fffd}')
                        }
                        e => e as char,
                    };
                    out.extend(ch.encode_utf8(&mut [0; 4]).bytes());
                }
                c => out.push(c),
            }
        }
    }
}

/// Days since 1970-01-01 of a civil date.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// An ISO 8601 date and time in milliseconds since 1970.
pub fn parse_date(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (date, clock) = (days(n(0, 4)?, n(5, 7)?, n(8, 10)?), s.get(11..).unwrap_or(""));
    let time = if clock.is_empty() { 0 } else { n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19).unwrap_or(0) };
    let zone = match clock.rfind(['+', '-']) {
        Some(i) => {
            let z: String = clock[i + 1..].chars().filter(char::is_ascii_digit).collect();
            let minutes = z.get(0..2)?.parse::<i64>().ok()? * 60 + z.get(2..4).and_then(|m| m.parse().ok()).unwrap_or(0);
            if clock.as_bytes()[i] == b'-' { -minutes * 60 } else { minutes * 60 }
        }
        None => 0,
    };
    Some((date * 86400 + time - zone) * 1000)
}

#[cfg(not(windows))]
unsafe extern "C" {
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}
// Windows has the same call with the arguments the other way round; it fills the nine numbers at the start of `Tm`.
#[cfg(windows)]
unsafe extern "C" {
    fn _localtime64_s(out: *mut Tm, time: *const i64) -> i32;
}
#[cfg(windows)]
unsafe fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm {
    // SAFETY: the caller passes valid pointers.
    if unsafe { _localtime64_s(out, time) } == 0 { out } else { std::ptr::null_mut() }
}
#[repr(C)]
#[derive(Default)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    day: i32,
    month: i32,
    year: i32,
    /// `tm_wday`, `tm_yday`, `tm_isdst`, `tm_gmtoff` and `tm_zone`, with room to spare.
    rest: [i64; 8],
}

/// `SimpleDateFormat("HH:mm:ss")` or `("HH:mm")` of now.
pub fn local_clock(seconds: bool) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut t = Tm::default();
    // as below
    unsafe { localtime_r(&now, &mut t) };
    if seconds { format!("{:02}:{:02}:{:02}", t.hour, t.min, t.sec) } else { format!("{:02}:{:02}", t.hour, t.min) }
}

/// `SimpleDateFormat("hh:mm:ss, dd/MM/yyyy")` in the computer's time zone.
pub fn local_date(millis: i64) -> String {
    let mut t = Tm::default();
    // localtime_r fills `t`, which is at least as large as the C library's struct
    unsafe { localtime_r(&millis.div_euclid(1000), &mut t) };
    let hour = if t.hour % 12 == 0 { 12 } else { t.hour % 12 };
    format!("{hour:02}:{:02}:{:02}, {:02}/{:02}/{:04}", t.min, t.sec, t.day, t.month + 1, t.year + 1900)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads() {
        let j = parse(r#"{"username_history":[{"name":"a\u00e9","changed_at":"2020-02-29T12:00:00+01:00","accurate":true}],"x":-1.5e2}"#).unwrap();
        let first = &j.get("username_history").unwrap().items()[0];
        assert_eq!(first.get("name").unwrap().str(), Some("aé"));
        assert_eq!(parse_date(first.get("changed_at").unwrap().str().unwrap()), Some(1_582_974_000_000));
        assert_eq!(parse_date("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(j.get("x"), Some(&Json::Number(-150.0)));
        assert_eq!(parse("[1,]"), None);
    }
}
