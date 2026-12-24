//! `systems.modules.misc.Notifier`
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use crate::{chat, mobs, utils};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, EntityRef, SoundPlay, SoundSource, Text};
use std::collections::{HashMap, VecDeque};

crate::meteor_enum!(enum Event { Spawn => "Spawn", Despawn => "Despawn", Both => "Both" });
crate::meteor_enum!(enum JoinLeaveModes { None => "None", Joins => "Joins", Leaves => "Leaves", Both => "Both" });

struct Notifier {
    totem_pops: Setting<bool>,
    totems_distance_check: Setting<bool>,
    totems_distance: Setting<i32>,
    totems_ignore_own: Setting<bool>,
    totems_ignore_friends: Setting<bool>,
    totems_ignore_others: Setting<bool>,
    visual_range: Setting<bool>,
    event: Setting<Event>,
    entities: Setting<Vec<String>>,
    visual_range_ignore_friends: Setting<bool>,
    // Meteor's own fake players are no entities here, so none ever comes into range.
    visual_range_ignore_fakes: Setting<bool>,
    visual_make_sound: Setting<bool>,
    pearl: Setting<bool>,
    pearl_ignore_own: Setting<bool>,
    pearl_ignore_friends: Setting<bool>,
    joins_leaves_mode: Setting<JoinLeaveModes>,
    notification_delay: Setting<i32>,
    simple_notifications: Setting<bool>,

    timer: i32,
    login_packet: bool,
    totem_pop_map: HashMap<u128, i32>,
    chat_id_map: HashMap<u128, i32>,
    pearl_start_pos_map: HashMap<u32, [f64; 3]>,
    message_queue: VecDeque<String>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Misc, "notifier", "Notifies you of different events."), Notifier::new);
}

/// The entity with this network id, while the level holds it.
pub(super) fn level_entity(host: &dyn ClientHost, id: u32) -> Option<EntityRef> {
    utils::entities(host).into_iter().find(|e| e.id() == id)
}

/// A player's uuid: from its spawn packet, or for the own player from the tab list.
fn uuid(host: &dyn ClientHost, player: EntityRef) -> Option<u128> {
    mobs::spawn(player.id()).map(|s| s.uuid).or_else(|| {
        let (name, list) = (player.name(host)?.to_string(), host.client_session().client_tab_list()?);
        list.entries.into_iter().find(|e| e.name == name).map(|e| e.uuid)
    })
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    utils::squared_distance(a, b).sqrt()
}

fn totems(pops: i32) -> &'static str {
    if pops == 1 { "totem" } else { "totems" }
}

impl Notifier {
    fn new(settings: &Settings) -> Self {
        let pops = settings.group("Totem Pops");
        let range = settings.group("Visual Range");
        let pearls = settings.group("Pearl");
        let joins = settings.group("Joins/Leaves");

        let totem_pops = pops.add(boolean("totem-pops", "Notifies you when a player pops a totem.", true));
        let on = totem_pops.clone();
        let totems_distance_check = pops.add(
            boolean("distance-check", "Limits the distance in which the pops are recognized.", false)
                .visible(move || on.get()),
        );
        let (on, check) = (totem_pops.clone(), totems_distance_check.clone());
        let totems_distance = pops.add(
            int("player-radius", "The radius in which to log totem pops.", 30)
                .slider(1, 50)
                .range(1, 100)
                .visible(move || on.get() && check.get()),
        );
        Notifier {
            totem_pops,
            totems_distance_check,
            totems_distance,
            totems_ignore_own: pops.add(boolean("ignore-own", "Ignores your own totem pops.", false)),
            totems_ignore_friends: pops.add(boolean("ignore-friends", "Ignores friends totem pops.", false)),
            totems_ignore_others: pops.add(boolean("ignore-others", "Ignores other players totem pops.", false)),
            visual_range: range.add(boolean(
                "visual-range",
                "Notifies you when an entity enters your render distance.",
                false,
            )),
            event: range.add(Event::setting("event", "When to log the entities.", Event::Both)),
            entities: range.add(list(
                ListOf::EntityType,
                "entities",
                "Which entities to notify about.",
                &["minecraft:player"],
            )),
            visual_range_ignore_friends: range.add(boolean("ignore-friends", "Ignores friends.", true)),
            visual_range_ignore_fakes: range.add(boolean("ignore-fake-players", "Ignores fake players.", true)),
            visual_make_sound: range.add(boolean("sound", "Emits a sound effect on enter / leave", true)),
            pearl: pearls.add(boolean(
                "pearl",
                "Notifies you when a player is teleported using an ender pearl.",
                true,
            )),
            pearl_ignore_own: pearls.add(boolean("ignore-own", "Ignores your own pearls.", false)),
            pearl_ignore_friends: pearls.add(boolean("ignore-friends", "Ignores friends pearls.", false)),
            joins_leaves_mode: joins.add(JoinLeaveModes::setting(
                "player-joins-leaves",
                "How to handle player join/leave notifications.",
                JoinLeaveModes::None,
            )),
            notification_delay: joins.add(
                int(
                    "notification-delay",
                    "How long to wait in ticks before posting the next join/leave notification in your chat.",
                    0,
                )
                .range(0, 1000)
                .slider(0, 100),
            ),
            simple_notifications: joins.add(boolean(
                "simple-notifications",
                "Display join/leave notifications without a prefix, to reduce chat clutter.",
                true,
            )),
            timer: 0,
            login_packet: true,
            totem_pop_map: HashMap::new(),
            chat_id_map: HashMap::new(),
            pearl_start_pos_map: HashMap::new(),
            message_queue: VecDeque::new(),
        }
    }

    /// What `onEntityAdded` and `onEntityRemoved` say of an entity's coming and going.
    fn seen(&self, m: &Module, host: &mut dyn ClientHost, e: EntityRef, kind: &str, player: &str, other: &str) {
        if kind == "minecraft:player" {
            if self.visual_range_ignore_fakes.get() && crate::fakes::get(e.id()).is_some() {
                return;
            }
            if self.visual_range_ignore_friends.get() && utils::is_friend(host, e) {
                return;
            }
            let name = e.name(host).unwrap_or_default();
            let message = format!("(highlight){name}(default) {player} your visual range!");
            chat::send_msg(host, &(i64::from(e.id()) + 100).to_string(), None, "gray", &message);
            if self.visual_make_sound.get()
                && let Some(at) = utils::player_entity(host).and_then(|p| p.position(host))
            {
                let mut sound = SoundPlay::at("minecraft:entity.experience_orb.pickup", SoundSource::Ambient, at);
                sound.volume = 3.0;
                host.play_local_sound(&sound, 0);
            }
            return;
        }
        let colored = |text: String, color: &str| {
            let mut style = TextStyle::default();
            style.color = Some(color.to_owned());
            Text::literal(text).with_style(style)
        };
        let key = format!("entity.{}", kind.replacen(':', ".", 1));
        let description = host.translate(&key).unwrap_or(key);
        // the parts are the white description's siblings
        let text = colored(description, "white")
            .append(colored(format!(" {other} at "), "gray"))
            .append(chat::format_coords(e.position(host).unwrap_or_default()))
            .append(colored(".".to_owned(), "gray"));
        m.info_text(host, text);
    }

    fn chat_id(&mut self, uuid: u128) -> String {
        self.chat_id_map.entry(uuid).or_insert_with(|| (utils::random() * 4294967296.0) as u32 as i32).to_string()
    }

    /// `createJoinNotifications` and `createLeaveNotification`
    fn queue(&mut self, name: &str, sign: &str, verb: &str) {
        self.message_queue.push_back(if self.simple_notifications.get() {
            format!("§7[{sign}§7] {name}")
        } else {
            format!("§f{name}§7 {verb}.")
        });
    }
}

impl Behaviour for Notifier {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        // onGameJoin's too: joining a world subscribes the module again
        self.totem_pop_map.clear();
        self.chat_id_map.clear();
        self.pearl_start_pos_map.clear();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.timer = 0;
        self.message_queue.clear();
    }

    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.login_packet = true;
    }

    fn entity_added(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) {
        let Some(e) = level_entity(host, id) else { return };
        let kind = utils::kind(host, e);
        if utils::player_entity(host) != Some(e)
            && self.entities.with(|l| l.contains(&kind))
            && self.visual_range.get()
            && self.event.get() != Event::Despawn
        {
            self.seen(m, host, e, &kind, "has entered", "has spawned");
        }
        if self.pearl.get()
            && kind == "minecraft:ender_pearl"
            && let Some(at) = e.position(host)
        {
            self.pearl_start_pos_map.insert(id, at);
        }
    }

    fn entity_removed(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32) {
        let Some(e) = level_entity(host, id) else { return };
        let kind = utils::kind(host, e);
        if utils::player_entity(host) != Some(e)
            && self.entities.with(|l| l.contains(&kind))
            && self.visual_range.get()
            && self.event.get() != Event::Spawn
        {
            self.seen(m, host, e, &kind, "has left", "has despawned");
        }
        if !self.pearl.get() {
            return;
        }
        let Some(thrown) = self.pearl_start_pos_map.remove(&id) else { return };
        // the spawn packet's data is the owner's id
        let owner = mobs::spawn(id).and_then(|s| level_entity(host, s.data as u32));
        let Some(owner) = owner.filter(|o| utils::kind(host, *o) == "minecraft:player") else { return };
        let me = utils::player_entity(host);
        if (utils::is_friend(host, owner) && self.pearl_ignore_friends.get())
            || (me == Some(owner) && self.pearl_ignore_own.get())
        {
            return;
        }
        let (Some(at), Some(mine)) = (e.position(host), me.and_then(|p| p.position(host))) else { return };
        let [x, y, z] = at.map(|v| v.floor() as i32);
        let name = owner.name(host).unwrap_or_default();
        m.info(
            host,
            &format!(
                "(highlight){name}'s(default) pearl landed at {x}, {y}, {z} (highlight)({}m away, travelled {}m)(default).",
                utils::fixed(distance(at, mine), 1),
                utils::fixed(distance(thrown, at), 1)
            ),
        );
    }

    fn players_updated(&mut self, _: &Module, _: &mut dyn ClientHost, added: Option<&[String]>) {
        if !matches!(self.joins_leaves_mode.get(), JoinLeaveModes::Both | JoinLeaveModes::Joins) {
            return;
        }
        if std::mem::take(&mut self.login_packet) {
            return;
        }
        for name in added.into_iter().flatten() {
            self.queue(name, "§a+", "joined");
        }
    }

    fn players_removed(&mut self, _: &Module, host: &mut dyn ClientHost, ids: &[u128]) {
        if !matches!(self.joins_leaves_mode.get(), JoinLeaveModes::Both | JoinLeaveModes::Leaves) {
            return;
        }
        let Some(list) = host.client_session().client_tab_list() else { return };
        for id in ids {
            if let Some(entry) = list.entries.iter().find(|e| e.uuid == *id) {
                self.queue(&entry.name, "§c-", "left");
            }
        }
    }

    fn entity_event(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32, event: i8) {
        // EntityEvent.PROTECTED_FROM_DEATH
        if !self.totem_pops.get() || event != 35 {
            return;
        }
        let Some(e) = level_entity(host, id) else { return };
        if utils::kind(host, e) != "minecraft:player" {
            return;
        }
        let me = utils::player_entity(host);
        let friend = utils::is_friend(host, e);
        // friends and others the wrong way round, as in Meteor
        if (me == Some(e) && self.totems_ignore_own.get())
            || (friend && self.totems_ignore_others.get())
            || (!friend && self.totems_ignore_friends.get())
        {
            return;
        }
        let Some(uuid) = uuid(host, e) else { return };
        let pops = self.totem_pop_map.entry(uuid).or_insert(0);
        *pops += 1;
        let pops = *pops;
        let (at, mine) = (e.position(host), me.and_then(|p| p.position(host)));
        let away = at.zip(mine).map_or(0.0, |(a, b)| distance(a, b));
        if self.totems_distance_check.get() && away > f64::from(self.totems_distance.get()) {
            return;
        }
        let name = e.name(host).unwrap_or_default();
        let message = format!("(highlight){name} (default)popped (highlight){pops} (default){}.", totems(pops));
        chat::send_msg(host, &self.chat_id(uuid), None, "gray", &message);
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.joins_leaves_mode.get() != JoinLeaveModes::None {
            self.timer += 1;
            while self.timer >= self.notification_delay.get()
                && let Some(message) = self.message_queue.pop_front()
            {
                self.timer = 0;
                if self.simple_notifications.get() {
                    let _ = host.chat_line(Text::literal(message));
                } else {
                    chat::send_text(host, "", None, Text::literal(message));
                }
            }
        }
        if !self.totem_pops.get() || self.totem_pop_map.is_empty() {
            return;
        }
        for e in utils::entities(host) {
            if utils::kind(host, e) != "minecraft:player" {
                continue;
            }
            let Some(uuid) = uuid(host, e).filter(|u| self.totem_pop_map.contains_key(u)) else { continue };
            if mobs::health(host, e).is_some_and(|h| h <= 0.0) {
                let pops = self.totem_pop_map.remove(&uuid).unwrap_or(0);
                let name = e.name(host).unwrap_or_default();
                let message = format!(
                    "(highlight){name} (default)died after popping (highlight){pops} (default){}.",
                    totems(pops)
                );
                chat::send_msg(host, &self.chat_id(uuid), None, "gray", &message);
                self.chat_id_map.remove(&uuid);
            }
        }
    }
}
