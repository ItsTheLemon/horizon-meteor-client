//! `systems.modules.misc.Spam`. The example to copy for a module port.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int, strings};
use mod_api::ClientHost;

struct Spam {
    messages: Setting<Vec<String>>,
    delay: Setting<i32>,
    disable_on_leave: Setting<bool>,
    disable_on_disconnect: Setting<bool>,
    random: Setting<bool>,
    auto_split_messages: Setting<bool>,
    split_length: Setting<i32>,
    auto_split_delay: Setting<i32>,
    bypass: Setting<bool>,
    uppercase: Setting<bool>,
    length: Setting<i32>,
    message_i: usize,
    timer: i32,
    split_num: usize,
    text: Option<Vec<u16>>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Misc, "spam", "Spams specified messages in chat."), Spam::new);
}

impl Spam {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let messages = sg.add(strings("messages", "Messages to use for spam.", &["Meteor on Crack!"]));
        let delay = sg.add(int("delay", "The delay between specified messages in ticks.", 20).min(0).slider_max(200));
        let disable_on_leave = sg.add(boolean("disable-on-leave", "Disables spam when you leave a server.", true));
        let disable_on_disconnect =
            sg.add(boolean("disable-on-disconnect", "Disables spam when you are disconnected from a server.", true));
        let random = sg.add(boolean("randomise", "Selects a random message from your spam message list.", false));
        let auto_split_messages = sg.add(boolean(
            "auto-split-messages",
            "Automatically split up large messages after a certain length",
            false,
        ));
        let split = auto_split_messages.clone();
        let split_length = sg.add(
            int("split-length", "The length after which to split messages in chat", 256)
                .visible(move || split.get())
                .min(1)
                .slider_max(256),
        );
        let split = auto_split_messages.clone();
        let auto_split_delay = sg.add(
            int("split-delay", "The delay between split messages in ticks.", 20)
                .visible(move || split.get())
                .min(0)
                .slider_max(200),
        );
        let bypass = sg.add(boolean(
            "bypass",
            "Add random text at the end of the message to try to bypass anti spams.",
            false,
        ));
        let on = bypass.clone();
        let uppercase = sg.add(
            boolean(
                "include-uppercase-characters",
                "Whether the bypass text should include uppercase characters.",
                true,
            )
            .visible(move || on.get()),
        );
        let on = bypass.clone();
        let length = sg.add(
            int("length", "Number of characters used to bypass anti spam.", 16).visible(move || on.get()).slider(1, 256),
        );
        Spam {
            messages,
            delay,
            disable_on_leave,
            disable_on_disconnect,
            random,
            auto_split_messages,
            split_length,
            auto_split_delay,
            bypass,
            uppercase,
            length,
            message_i: 0,
            timer: 0,
            split_num: 0,
            text: None,
        }
    }

    fn next(&self, bound: usize) -> usize {
        crate::utils::random_int(0, bound as i32) as usize
    }
}

impl Behaviour for Spam {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.timer = self.delay.get();
        self.message_i = 0;
        self.split_num = 0;
    }

    fn screen_opened(&mut self, m: &Module, _: &mut dyn ClientHost, id: &str) {
        if self.disable_on_disconnect.get() && id == "disconnected" {
            m.queue_toggle();
        }
    }

    fn game_left(&mut self, m: &Module, _: &mut dyn ClientHost) {
        if self.disable_on_leave.get() {
            m.queue_toggle();
        }
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let messages = self.messages.get();
        if messages.is_empty() {
            return;
        }
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        let text = match self.text.take() {
            Some(t) => t,
            None => {
                let i = if self.random.get() {
                    self.next(messages.len())
                } else {
                    if self.message_i >= messages.len() {
                        self.message_i = 0;
                    }
                    self.message_i += 1;
                    self.message_i - 1
                };
                let mut text = messages[i].clone();
                if self.bypass.get() {
                    let mut extra: String = (0..self.length.get())
                        .map(|_| {
                            let n = self.next(52) as u8;
                            (if n < 26 { b'A' + n } else { b'a' + n - 26 }) as char
                        })
                        .collect();
                    if !self.uppercase.get() {
                        extra = extra.to_lowercase();
                    }
                    text = format!("{text} {extra}");
                }
                text.encode_utf16().collect()
            }
        };
        // Java lengths are UTF-16 units.
        let split = self.split_length.get() as usize;
        if self.auto_split_messages.get() && text.len() > split {
            let splits = text.len().div_ceil(split);
            let start = (self.split_num * split).min(text.len());
            let end = (start + split).min(text.len());
            crate::chat::send_player_msg(host, &String::from_utf16_lossy(&text[start..end]), true);
            self.split_num = (self.split_num + 1) % splits;
            self.timer = self.auto_split_delay.get();
            if self.split_num == 0 {
                self.timer = self.delay.get();
            } else {
                self.text = Some(text);
            }
        } else {
            crate::chat::send_player_msg(host, &String::from_utf16_lossy(&text[..text.len().min(256)]), true);
            self.timer = self.delay.get();
        }
    }
}
