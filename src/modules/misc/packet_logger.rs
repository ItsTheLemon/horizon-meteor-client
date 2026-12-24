//! `systems.modules.misc.PacketLogger`. A packet's data is what Horizon prints of it, not Java's
//! `toString()`.
use super::packet_canceller::has;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, boolean, int, list};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::time::SystemTime;

struct PacketLogger {
    s2c_packets: Setting<Vec<String>>,
    c2s_packets: Setting<Vec<String>>,

    show_timestamp: Setting<bool>,
    show_packet_data: Setting<bool>,
    show_count: Setting<bool>,
    show_summary: Setting<bool>,
    log_to_chat: Setting<bool>,
    log_to_file: Setting<bool>,
    flush_interval: Setting<i32>,
    max_file_size_mb: Setting<i32>,
    max_total_logs_mb: Setting<i32>,

    packet_counts: Vec<(String, i32)>,
    file_writer: Option<BufWriter<fs::File>>,
    last_flush_ms: i64,
    current_file_size_bytes: i64,
    current_file_index: i32,
    session_start_time: Option<String>,
}

enum Line {
    Info(String),
    Error(String),
}

thread_local! {
    /// Chat lines of packets seen where the chat cannot be written to; the next frame has them.
    static LINES: RefCell<Vec<Line>> = const { RefCell::new(Vec::new()) };
}

pub fn register() {
    let mut info = Info::new(Category::Misc, "packet-logger", "Allows you to log certain packets.");
    info.run_in_main_menu = true;
    crate::modules::add(info, |settings| {
        let general = settings.default_group();
        let output = settings.group("Output");
        let s2c_packets = general.add(list(ListOf::ClientPacket, "S2C-packets", "Server-to-client packets to log.", &[]));
        let c2s_packets = general.add(list(ListOf::ServerPacket, "C2S-packets", "Client-to-server packets to log.", &[]));
        let show_timestamp = output.add(boolean("show-timestamp", "Show timestamp for each logged packet.", true));
        let show_packet_data =
            output.add(boolean("show-packet-data", "Show the packet's toString() data for debugging.", false));
        let show_count =
            output.add(boolean("show-count", "Show how many times each packet type has been logged.", true));
        let show_summary =
            output.add(boolean("show-summary", "Show final packet count summary when module is deactivated.", true));
        let log_to_chat = output.add(boolean("log-to-chat", "Log packets to chat.", true));
        let log_to_file =
            output.add(boolean("log-to-file", "Save packet logs to a file in the meteor-client folder.", false));
        let on = |s: &Setting<bool>| {
            let s = s.clone();
            move || s.get()
        };
        let flush_interval = output.add(
            int("flush-interval", "How often to flush logs to disk (in seconds).", 1)
                .min(1)
                .slider_max(10)
                .visible(on(&log_to_file)),
        );
        let max_file_size_mb = output.add(
            int("max-file-size-mb", "Maximum size per log file in MB. Creates new file when exceeded.", 10)
                .min(1)
                .slider_max(100)
                .visible(on(&log_to_file)),
        );
        let max_total_logs_mb = output.add(
            int(
                "max-total-logs-mb",
                "Maximum total disk space for all packet logs in MB. Deletes oldest when exceeded.",
                50,
            )
            .min(1)
            .slider_max(500)
            .visible(on(&log_to_file)),
        );
        PacketLogger {
            s2c_packets,
            c2s_packets,
            show_timestamp,
            show_packet_data,
            show_count,
            show_summary,
            log_to_chat,
            log_to_file,
            flush_interval,
            max_file_size_mb,
            max_total_logs_mb,
            packet_counts: Vec::new(),
            file_writer: None,
            last_flush_ms: 0,
            current_file_size_bytes: 0,
            current_file_index: 0,
            session_start_time: None,
        }
    });
}

fn dir() -> PathBuf {
    PathBuf::from(crate::systems::FOLDER).join("packet-logs")
}

/// `yyyy-MM-dd_HH-mm-ss`
fn file_time() -> String {
    let t = crate::utils::local_time();
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

/// The lines waiting for a chat to go to.
pub fn frame(host: &mut dyn ClientHost) {
    if LINES.with_borrow(Vec::is_empty) {
        return;
    }
    let Some(m) = crate::modules::get("packet-logger") else { return };
    for line in LINES.take() {
        match line {
            Line::Info(s) => m.info(host, &s),
            Line::Error(s) => m.error(host, &s),
        }
    }
}

impl PacketLogger {
    fn log_packet(&mut self, direction: &str, packet: &str, data: &dyn Fn() -> String) {
        if !self.log_to_chat.get() && !self.log_to_file.get() {
            return;
        }

        let count = match self.packet_counts.iter_mut().find(|(name, _)| name == packet) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                self.packet_counts.push((packet.to_owned(), 1));
                1
            }
        };

        let mut msg = String::with_capacity(128);
        if self.show_timestamp.get() {
            let t = crate::utils::local_time();
            let ms = crate::utils::millis().rem_euclid(1000);
            msg += &format!("[{:02}:{:02}:{:02}.{ms:03}] ", t.hour, t.minute, t.second);
        }
        msg += direction;
        msg += " ";
        msg += packet;
        if self.show_count.get() {
            msg += &format!(" (#{count})");
        }
        if self.show_packet_data.get() {
            msg += "\n  Data: ";
            msg += &data();
        }

        self.log(msg);
    }

    fn log(&mut self, line: String) {
        if self.log_to_file.get() {
            self.write_line(&line);
        }
        if self.log_to_chat.get() {
            LINES.with_borrow_mut(|l| l.push(Line::Info(line)));
        }
    }

    fn log_summary(&mut self) {
        let total: i32 = self.packet_counts.iter().map(|(_, n)| n).sum();
        let mut lines = vec!["--- SUMMARY ---".to_owned(), format!("Final packet counts (total {total}):")];
        let mut counts = self.packet_counts.clone();
        counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        lines.extend(counts.iter().map(|(name, n)| format!("  {name}: {n}")));
        for line in lines {
            self.log(line);
        }
    }

    fn write_line(&mut self, line: &str) {
        if let Err(e) = self.try_write_line(line) {
            let message = format!("Failed to write to packet log file: {e}. File logging disabled.");
            LINES.with_borrow_mut(|l| l.push(Line::Error(message)));
            self.close_file_writer();
        }
    }
    fn try_write_line(&mut self, line: &str) -> io::Result<()> {
        if self.file_writer.is_none() {
            return Ok(());
        }
        let line_bytes = line.len() as i64 + 1;
        if self.current_file_size_bytes + line_bytes > i64::from(self.max_file_size_mb.get()) * 1024 * 1024 {
            self.open_new_log_file()?;
        }
        let Some(writer) = &mut self.file_writer else { return Ok(()) };
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
        self.current_file_size_bytes += line_bytes;

        let now = crate::utils::millis();
        if now - self.last_flush_ms >= i64::from(self.flush_interval.get()) * 1000 {
            writer.flush()?;
            self.last_flush_ms = now;
        }
        Ok(())
    }

    fn open_new_log_file(&mut self) -> io::Result<()> {
        if let Some(mut writer) = self.file_writer.take() {
            writer.flush()?;
        }
        let start = self.session_start_time.get_or_insert_with(file_time);
        let name = format!("packets-{start}-{}.log", self.current_file_index);
        self.current_file_index += 1;
        let file = fs::OpenOptions::new().create(true).write(true).truncate(false).open(dir().join(name))?;
        self.file_writer = Some(BufWriter::new(file));
        self.current_file_size_bytes = 0;
        self.cleanup_old_logs()
    }

    fn close_file_writer(&mut self) {
        if let Some(mut writer) = self.file_writer.take() {
            let _ = writer.flush();
        }
    }

    /// As the Java does it: from the oldest on, every file past the limit goes.
    fn cleanup_old_logs(&self) -> io::Result<()> {
        let max = self.max_total_logs_mb.get() as u64 * 1024 * 1024;
        let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        for entry in fs::read_dir(dir())? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("packets-") || !name.ends_with(".log") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(modified) = meta.modified() else { continue };
            files.push((entry.path(), meta.len(), modified));
        }
        files.sort_by_key(|(_, _, modified)| *modified);
        let mut total = 0;
        for (path, size, _) in files {
            total += size;
            if total > max {
                match fs::remove_file(path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

impl Behaviour for PacketLogger {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.close_file_writer();
        self.packet_counts.clear();
        self.last_flush_ms = crate::utils::millis();
        self.session_start_time = Some(file_time());
        self.current_file_index = 0;
        self.current_file_size_bytes = 0;

        if self.log_to_file.get() {
            let opened = fs::create_dir_all(dir()).and_then(|()| self.cleanup_old_logs()).and_then(|()| self.open_new_log_file());
            if let Err(e) = opened {
                m.error(host, &format!("Failed to initialize packet logging: {e}"));
                self.file_writer = None;
            }
        }
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.show_summary.get() && !self.packet_counts.is_empty() {
            self.log_summary();
        }
        frame(host);
        self.close_file_writer();
    }

    fn packet_arrives(&mut self, _: &Module, name: &str, data: &dyn Fn() -> String) -> bool {
        if has(&self.s2c_packets, name) {
            self.log_packet("<- S2C", name, data);
        }
        false
    }
    fn packet_leaves(&mut self, _: &Module, name: &str, data: &dyn Fn() -> String) -> bool {
        if has(&self.c2s_packets, name) {
            self.log_packet("-> C2S", name, data);
        }
        false
    }
}
