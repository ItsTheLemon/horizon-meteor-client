//! `commands`: Meteor's commands behind the config's prefix. A command describes its tree with [`lit`] and
//! [`arg`] as Java does with Brigadier; `src/native/misc.rs` makes the game's own dispatcher of it, which parses,
//! colours and completes (`mixin/misc/command_info.rs`), and [`dispatch`] runs what was typed.
pub mod args;
pub mod info;
pub mod items;
pub mod notebot;
pub mod player;
pub mod swarm;
pub mod systems;

use crate::chat;
use mod_api::{ClientHost, Text};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// `CommandSyntaxException.getMessage()`.
pub type Run = Result<(), String>;
type Exec = Rc<dyn Fn(&Ctx, &mut dyn ClientHost) -> Run>;

/// An argument type.
#[derive(Clone, Copy)]
pub enum Ty {
    Int(i32, i32),
    Double,
    Float(f32, f32),
    Bool,
    Word,
    /// `StringArgumentType.string()`
    Quoted,
    Greedy,
    /// `ItemArgument`
    Item,
    /// `TimeArgument.time()`
    Time,
    /// `ComponentMapArgumentType`
    Components,
    /// `BlockPosArgumentType`
    BlockPos,
    /// `BlockStateArgument`
    Block,
    /// `DirectionArgumentType`
    Direction,
    /// `RegistryEntryReferenceArgumentType` over a registry
    Entry(&'static str),
    Custom(&'static Custom),
}

/// How much of the line one of Meteor's own argument types reads.
#[derive(Clone, Copy, PartialEq)]
pub enum Reads {
    /// `reader.readString()`
    String,
    /// `reader.getRemaining()`
    Rest,
    /// `Identifier.read(reader)`
    Id,
}

/// One of Meteor's own argument types.
pub struct Custom {
    pub id: &'static str,
    pub reads: Reads,
    /// The canonical value, or the exception's message.
    pub parse: fn(&str) -> Result<String, String>,
    /// All candidates; the game's `SharedSuggestionProvider` filters them. `typed` gives the arguments before it.
    pub suggest: fn(&Typed) -> Candidates,
}

pub enum Candidates {
    /// `SharedSuggestionProvider.suggest`
    Names(Vec<String>),
    /// `suggestResource`
    Ids(Vec<String>),
}

/// The text of the arguments parsed before the one being completed.
#[derive(Default)]
pub struct Typed(pub Vec<(String, String)>);

impl Typed {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// A parsed argument.
#[derive(Clone, Debug)]
pub enum Value {
    Int(i32),
    Float(f32),
    Double(f64),
    Bool(bool),
    /// Also a block: its id.
    Str(String),
    Pos([i32; 3]),
    /// Item id and its `[..]` components as typed.
    Item(String, Option<String>),
    Components(mod_api::Compound),
}

pub struct Node {
    pub name: String,
    /// None: a literal.
    pub ty: Option<Ty>,
    pub run: Option<usize>,
    pub then: Vec<Node>,
}

thread_local! {
    static RUNS: RefCell<Vec<Exec>> = RefCell::default();
    static ALL: RefCell<Vec<&'static Command>> = RefCell::default();
    /// The game's `Dispatcher` made of the tree, for the mixins.
    static TREE: RefCell<Option<Rc<dyn Any>>> = RefCell::default();
    static TYPED: RefCell<Typed> = RefCell::default();
}

/// `literal(name)`
pub fn lit(name: impl Into<String>) -> Node {
    Node { name: name.into(), ty: None, run: None, then: Vec::new() }
}
/// `argument(name, type)`
pub fn arg(name: &str, ty: Ty) -> Node {
    Node { name: name.to_owned(), ty: Some(ty), run: None, then: Vec::new() }
}

impl Node {
    pub fn then(mut self, child: Node) -> Self {
        self.then.push(child);
        self
    }
    pub fn executes(mut self, f: impl Fn(&Ctx, &mut dyn ClientHost) -> Run + 'static) -> Self {
        self.run = Some(RUNS.with_borrow_mut(|r| {
            r.push(Rc::new(f));
            r.len() - 1
        }));
        self
    }
}

pub struct Command {
    pub name: &'static str,
    pub description: &'static str,
    pub aliases: &'static [&'static str],
    /// `build(builder)`: gets the literal for the name or an alias.
    pub build: fn(Node) -> Node,
}

impl Command {
    pub const fn new(name: &'static str, description: &'static str, aliases: &'static [&'static str], build: fn(Node) -> Node) -> Self {
        Command { name, description, aliases, build }
    }
    /// `toString()`
    pub fn text(&self) -> String {
        format!("{}{}", prefix(), self.name)
    }
    pub fn title(&self) -> String {
        crate::settings::name_to_title(self.name)
    }
    pub fn info(&self, host: &mut dyn ClientHost, message: &str) {
        chat::info_prefix(host, &self.title(), message);
    }
    pub fn info_text(&self, host: &mut dyn ClientHost, message: Text) {
        chat::send_text(host, "", Some((&self.title(), "light_purple")), message);
    }
    pub fn warning(&self, host: &mut dyn ClientHost, message: &str) {
        chat::warning_prefix(host, &self.title(), message);
    }
    pub fn error(&self, host: &mut dyn ClientHost, message: &str) {
        chat::error_prefix(host, &self.title(), message);
    }
}

/// `CommandContext`
pub struct Ctx {
    /// `getInput()`
    pub input: String,
    args: Vec<(String, Value)>,
}

impl Ctx {
    fn get(&self, name: &str) -> Option<&Value> {
        self.args.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v)
    }
    pub fn int(&self, name: &str) -> i32 {
        match self.get(name) {
            Some(Value::Int(v)) => *v,
            _ => 0,
        }
    }
    pub fn float(&self, name: &str) -> f32 {
        match self.get(name) {
            Some(Value::Float(v)) => *v,
            _ => 0.0,
        }
    }
    pub fn double(&self, name: &str) -> f64 {
        match self.get(name) {
            Some(Value::Double(v)) => *v,
            _ => 0.0,
        }
    }
    pub fn bool(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Bool(true)))
    }
    pub fn str(&self, name: &str) -> &str {
        match self.get(name) {
            Some(Value::Str(v)) => v,
            _ => "",
        }
    }
    pub fn pos(&self, name: &str) -> [i32; 3] {
        match self.get(name) {
            Some(Value::Pos(v)) => *v,
            _ => [0; 3],
        }
    }
    pub fn components(&self, name: &str) -> mod_api::Compound {
        match self.get(name) {
            Some(Value::Components(v)) => v.clone(),
            _ => Default::default(),
        }
    }
    pub fn item(&self, name: &str) -> (String, Option<String>) {
        match self.get(name) {
            Some(Value::Item(id, components)) => (id.clone(), components.clone()),
            _ => ("minecraft:air".to_owned(), None),
        }
    }
}

pub fn prefix() -> String {
    crate::systems::config::get().prefix.get()
}

/// `Commands.COMMANDS`, sorted by name.
pub fn all() -> Vec<&'static Command> {
    ALL.with_borrow(Clone::clone)
}
/// `Commands.get(name)`
pub fn get(name: &str) -> Option<&'static Command> {
    ALL.with_borrow(|a| a.iter().find(|c| c.name == name).copied())
}

/// `Commands.init`
pub fn init() {
    let mut all: Vec<&'static Command> = Vec::new();
    for list in [player::COMMANDS, systems::COMMANDS, info::COMMANDS, items::COMMANDS, notebot::COMMANDS, swarm::COMMANDS] {
        all.extend(list.iter());
    }
    all.sort_by_key(|c| c.name);
    ALL.set(all);
}

/// The whole tree, a node per name and alias, for the game's dispatcher.
pub fn build() -> Vec<Node> {
    RUNS.with_borrow_mut(Vec::clear);
    let mut out = Vec::new();
    for c in all() {
        out.push((c.build)(lit(c.name)));
        for alias in c.aliases {
            out.push((c.build)(lit(*alias)));
        }
    }
    out
}

pub fn tree() -> Option<Rc<dyn Any>> {
    TREE.with_borrow(Clone::clone)
}
/// Another world has other registries.
pub fn forget_tree() {
    TREE.set(None);
}
/// Makes the game's dispatcher once a world, when the game is first at hand.
pub fn build_tree(make: impl FnOnce(Vec<Node>) -> Rc<dyn Any>) {
    if TREE.with_borrow(Option::is_none) && !ALL.with_borrow(Vec::is_empty) {
        let tree = make(build());
        TREE.set(Some(tree));
    }
}
/// What was typed before the argument that is about to be completed.
pub fn set_typed(args: Vec<(String, String)>) {
    TYPED.set(Typed(args));
}
pub fn candidates(custom: &Custom) -> Candidates {
    TYPED.with_borrow(|t| (custom.suggest)(t))
}

/// What the game's dispatcher made of a line: the node to run and its arguments, or the exception's message.
pub type Parsed = Result<(usize, Vec<(String, Value)>), String>;

/// `Commands.dispatch`
pub fn dispatch(host: &mut dyn ClientHost, message: &str) -> Run {
    args::note_players(host);
    let Some(parsed) = tree().and_then(|t| crate::client::parse_command(&*t, message)) else {
        return Ok(());
    };
    let (id, args) = parsed?;
    let run = RUNS.with_borrow(|r| r.get(id).cloned());
    run.map_or(Ok(()), |run| run(&Ctx { input: message.to_owned(), args }, host))
}

/// The command half of `ClientPacketListenerMixin.onSendChatMessage`. False: not a command.
pub fn from_chat(host: &mut dyn ClientHost, message: &str) -> bool {
    let prefix = prefix();
    let Some(command) = message.strip_prefix(prefix.as_str()) else {
        return false;
    };
    if let Err(e) = dispatch(host, command) {
        chat::error(host, &e);
    }
    crate::client::add_recent(message);
    true
}

thread_local! {
    static MARK: String = {
        use std::hash::{BuildHasher, RandomState};
        format!("\u{1}meteor{:016x}{:016x}:", RandomState::new().hash_one(1), RandomState::new().hash_one(2))
    };
    static CLICKED: RefCell<Vec<String>> = RefCell::default();
    static RUNNABLES: RefCell<Vec<Rc<dyn Fn(&mut dyn ClientHost)>>> = RefCell::default();
}
pub(crate) fn click_mark() -> String {
    MARK.with(Clone::clone)
}
/// What a click runs, as the command of its text.
pub(crate) fn runnable(f: impl Fn(&mut dyn ClientHost) + 'static) -> String {
    RUNNABLES.with_borrow_mut(|r| {
        r.push(Rc::new(f));
        format!("\u{1}{}", r.len() - 1)
    })
}
/// A clicked text's command. True: it was one of ours, and runs with the next tick.
pub fn clicked(command: &str) -> bool {
    let ours = MARK.with(|m| command.strip_prefix(m.as_str()).map(str::to_owned));
    let hit = ours.is_some();
    CLICKED.with_borrow_mut(|c| c.extend(ours));
    hit
}

/// `TickEvent.Post` for the commands that listen to it.
pub fn tick_post(host: &mut dyn ClientHost) {
    systems::tick_post(host);
    player::tick_post(host);
    info::tick_post(host);
    items::tick_post(host);
    notebot::tick_post(host);
    crate::modules::misc::swarm::tick_post(host);
    for command in CLICKED.take() {
        if let Some(n) = command.strip_prefix('\u{1}') {
            let run = RUNNABLES.with_borrow(|r| r.get(n.parse::<usize>().ok()?).cloned());
            if let Some(run) = run {
                run(host);
            }
            continue;
        }
        if let Some(command) = command.strip_prefix(prefix().as_str()) {
            if let Err(e) = dispatch(host, command) {
                eprintln!("[meteor-client] Failed to run command: {e}");
            }
        }
    }
}

/// `TickEvent.Pre`
pub fn tick_pre(host: &mut dyn ClientHost) {
    args::note_players(host);
    items::note_held(host);
}
