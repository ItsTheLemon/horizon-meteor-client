//! `systems.modules.misc.BookBot`
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{FilePath, Setting, boolean, file, int, string};
use crate::{client, inv, utils};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, Compound, ItemStack, Tag, Text};

crate::meteor_enum!(enum Mode { File => "File", Random => "Random" });
crate::meteor_enum!(enum RandomType { Ascii => "Ascii", Utf8 => "Utf8", PaperMC => "PaperMC" });

struct BookBot {
    mode: Setting<Mode>,
    file: Setting<FilePath>,
    random_type: Setting<RandomType>,
    pages: Setting<i32>,
    characters: Setting<i32>,
    delay: Setting<i32>,
    sign: Setting<bool>,
    name: Setting<String>,
    count: Setting<bool>,
    word_wrap: Setting<bool>,

    delay_timer: i32,
    book_count: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Misc, "book-bot", "Automatically writes in books."), |settings| {
        let sg = settings.default_group();
        let mode = sg.add(Mode::setting("mode", "What kind of text to write.", Mode::Random));
        let m = mode.clone();
        let file = sg.add(
            file("file", "Which file to use.", "bookbot.txt", "txt").visible(move || m.get() == Mode::File),
        );
        let m = mode.clone();
        let random_type = sg.add(
            RandomType::setting("random-type", "What kind of random to use.", RandomType::Utf8).visible(move || m.get() == Mode::Random),
        );
        let (m, r) = (mode.clone(), random_type.clone());
        let pages = sg.add(
            int("pages", "The number of pages to write per book.", 50)
                .range(1, 100)
                .slider(1, 100)
                .visible(move || m.get() != Mode::File && r.get() != RandomType::PaperMC),
        );
        let (m, r) = (mode.clone(), random_type.clone());
        let characters = sg.add(
            int("characters", "How many characters to write per page.", 128)
                .range(1, 1024)
                .slider(1, 1024)
                .visible(move || m.get() == Mode::Random && r.get() != RandomType::PaperMC),
        );
        let delay = sg.add(int("delay", "The amount of delay between writing books.", 20).min(1).slider(1, 200));
        let sign = sg.add(boolean("sign", "Whether to sign the book.", true));
        let s = sign.clone();
        let name = sg.add(
            string("name", "The name you want to give your books.", "Meteor on Crack!").visible(move || s.get()),
        );
        let s = sign.clone();
        let count = sg.add(
            boolean("append-count", "Whether to append the number of the book to the title.", true)
                .visible(move || s.get()),
        );
        let m = mode.clone();
        let word_wrap = sg.add(
            boolean("word-wrap", "Prevents words from being cut in the middle of lines.", true)
                .visible(move || m.get() == Mode::File),
        );
        BookBot {
            mode,
            file,
            random_type,
            pages,
            characters,
            delay,
            sign,
            name,
            count,
            word_wrap,
            delay_timer: 0,
            book_count: 0,
        }
    });
}

/// `Character.isWhitespace` from 0x21 on: the no-break spaces are none.
fn is_whitespace(c: u32) -> bool {
    matches!(c, 0x1680 | 0x2000..=0x2006 | 0x2008..=0x200A | 0x2028 | 0x2029 | 0x205F | 0x3000)
}

/// `Random.ints(from, to)`: one of them.
fn random(from: u32, to: u32) -> u32 {
    from + (utils::random() * f64::from(to - from)) as u32
}

/// UTF-16 as the network writes it: half a pair is a `?`.
fn text(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied()).map(|c| c.unwrap_or('?')).collect()
}

/// `BufferedReader.readLine`: up to `\n`, `\r` or `\r\n`, each line ended by a `\n` here.
fn lines(content: &str) -> String {
    let mut out = content.replace("\r\n", "\n").replace('\r', "\n");
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn good(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack.filter(|s| inv::is(host, Some(s), "minecraft:writable_book")) else { return false };
    match inv::component(host, stack, "minecraft:writable_book_content") {
        Some(Tag::Compound(content)) => !matches!(content.get(&"pages".into()), Some(Tag::List(pages)) if !pages.is_empty()),
        _ => true,
    }
}

impl BookBot {
    fn no_file(&self, m: &Module, host: &mut dyn ClientHost) {
        m.info(host, "No file selected, please select a file in the GUI.");
        m.queue_toggle();
    }

    fn write_random(&self, host: &dyn ClientHost, to: u32) -> Vec<String> {
        let _ = host;
        let characters = self.characters.get();
        (0..self.pages.get())
            .map(|_| {
                let mut page = String::new();
                for _ in 0..characters {
                    let c = loop {
                        let c = random(0x21, to);
                        if !is_whitespace(c) {
                            break c;
                        }
                    };
                    page.extend(char::from_u32(c));
                }
                page
            })
            .collect()
    }

    fn write_file(&self, content: &str) -> Vec<String> {
        const MAX_PAGES: usize = 100;
        if self.word_wrap.get() {
            // Minecraft's own word wrapping
            let wrapped = client::split_text(content, 114);
            let pages = wrapped.chunks(14).map(|lines| {
                let mut page = String::new();
                for line in lines {
                    if !page.is_empty() {
                        page.push('\n');
                    }
                    page.push_str(line);
                }
                page
            });
            let mut out: Vec<String> = pages.take(MAX_PAGES).collect();
            // a last page that never filled up is left out when nothing is on it
            if wrapped.len() % 14 != 0 && wrapped.len() / 14 < MAX_PAGES && out.last().is_some_and(String::is_empty) {
                out.pop();
            }
            return out;
        }
        let units: Vec<u16> = content.encode_utf16().collect();
        units.chunks(self.characters.get() as usize).take(MAX_PAGES).map(text).collect()
    }

    fn create_book(&mut self, host: &mut dyn ClientHost, pages: Vec<String>) {
        // Get the title with count
        let mut title = self.name.get();
        if self.count.get() && self.book_count != 0 {
            title += &format!(" #{}", self.book_count);
        }

        // Write data to book
        let raw = |s: &str| {
            let mut t = Compound::new();
            t.insert("raw".into(), Tag::String(s.into()));
            Tag::Compound(t)
        };
        let author = utils::me(host).and_then(|e| e.name(host)).unwrap_or_default();
        let mut content = Compound::new();
        content.insert("title".into(), raw(&title));
        content.insert("author".into(), Tag::String(author.as_str().into()));
        content.insert("generation".into(), Tag::Int(0));
        content.insert("pages".into(), Tag::List(pages.iter().map(|p| raw(p)).collect()));
        content.insert("resolved".into(), Tag::Byte(1));
        crate::commands::items::set_held_component(host, "minecraft:written_book_content", Tag::Compound(content));

        // Send book update to server
        client::edit_book(inv::selected(host), pages, self.sign.get().then_some(title));

        self.book_count += 1;
    }
}

/// `writePaperMcBook`, by S
fn paper_mc_book() -> Vec<String> {
    let one = || random(0x21, 0x80);
    let two = || random(0x80, 0x800);
    let three = || random(0x800, 0xD800);
    (0..100)
        .map(|page| {
            let units: Vec<u32> = if page < 50 {
                std::iter::once(three()).chain((1..1024).map(|_| one())).collect()
            } else if page == 50 {
                (0..110).map(|_| three()).chain([two()]).chain((0..913).map(|_| one())).collect()
            } else {
                (0..1024).map(|_| three()).collect()
            };
            units.into_iter().filter_map(char::from_u32).collect()
        })
        .collect()
}

impl Behaviour for BookBot {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if !self.file.get().exists() && self.mode.get() == Mode::File {
            self.no_file(m, host);
            return;
        }
        self.delay_timer = self.delay.get();
        self.book_count = 0;
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let book = inv::find(host, &|s| good(host, s));

        // Check if there is a book to write
        if !book.found() {
            m.queue_toggle();
            return;
        }

        // Move the book into hand
        if !good(host, inv::main_hand(host).as_ref()) {
            let selected = inv::selected(host);
            inv::move_(host, book.slot, selected);
            return;
        }

        // Check delay
        if self.delay_timer > 0 {
            self.delay_timer -= 1;
            return;
        }

        // Reset delay
        self.delay_timer = self.delay.get();

        // Write book
        let pages = if self.mode.get() == Mode::Random {
            match self.random_type.get() {
                RandomType::Ascii => self.write_random(host, 0x80),
                RandomType::Utf8 => self.write_random(host, 0xD800),
                RandomType::PaperMC => paper_mc_book(),
            }
        } else {
            let file = self.file.get();
            // Ignore if somehow the file got deleted
            if !file.exists() {
                self.no_file(m, host);
                return;
            }

            // Handle the file being empty
            if std::fs::metadata(file.path()).is_ok_and(|f| f.len() == 0) {
                let mut red = TextStyle::default();
                red.color = Some("red".to_owned());
                let mut link = red.clone();
                link.underlined = Some(true);
                let path = file.0.clone();
                link.click = Some(crate::chat::run_click(move |_| {
                    let _ = std::process::Command::new("/usr/bin/open").arg(&path).spawn();
                }));
                let message = Text::literal("")
                    .append(Text::literal("The bookbot file is empty! ").with_style(red))
                    .append(Text::literal("Click here to edit it.").with_style(link));
                m.info_text(host, message);
                m.queue_toggle();
                return;
            }

            match std::fs::read_to_string(file.path()) {
                Ok(content) => self.write_file(&lines(&content)),
                Err(_) => {
                    m.error(host, "Failed to read the file.");
                    return;
                }
            }
        };
        self.create_book(host, pages);
    }
}
