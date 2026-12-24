//! `systems.modules.combat.AutoLog`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use crate::{damage, mobs, modules, player, utils};
use mod_api::{ClientHost, Text};
use std::cell::RefCell;

struct AutoLog {
    health: Setting<i32>,
    smart: Setting<bool>,
    totem_pops: Setting<i32>,
    only_trusted: Setting<bool>,
    instant_death: Setting<bool>,
    smart_toggle: Setting<bool>,
    toggle_off: Setting<bool>,
    toggle_auto_reconnect: Setting<bool>,
    entities: Setting<Vec<String>>,
    use_total_count: Setting<bool>,
    combined_threshold: Setting<i32>,
    individual_threshold: Setting<i32>,
    range: Setting<i32>,
    pops: i32,
}

thread_local! {
    /// `StaticListener`: the health to wait for while a low-health logout keeps the module off.
    static LISTENER: RefCell<Option<Setting<i32>>> = const { RefCell::new(None) };
}

pub fn register() {
    modules::add(
        Info::new(
            Category::Combat,
            "auto-log",
            "Automatically disconnects you when certain requirements are met.",
        ),
        AutoLog::new,
    );
}

/// `healthListener`, on every `TickEvent.Post`.
pub(crate) fn health_listener(host: &mut dyn ClientHost) {
    let Some(health) = LISTENER.with_borrow(Clone::clone) else { return };
    let Some(m) = modules::get("auto-log") else { return };
    if m.is_active() || health.get() <= 0 {
        LISTENER.set(None);
        return;
    }
    let Some(me) = utils::me(host) else { return };
    let now = mobs::health(host, me).unwrap_or(0.0);
    if now > 0.0 && now > health.get() as f32 {
        m.info(host, "Player health greater than minimum, re-enabling module.");
        modules::toggle(&m, host);
        LISTENER.set(None);
    }
}

impl AutoLog {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let e = settings.group("Entities");
        let health = g.add(
            int(
                "health",
                "Automatically disconnects when health is lower or equal to this value. Set to 0 to disable.",
                6,
            )
            .range(0, 19)
            .slider_max(19),
        );
        let enabled = {
            let health = health.clone();
            move || health.get() > 0
        };
        let entities = e.add(list(
            ListOf::EntityType,
            "entities",
            "Disconnects when a specified entity is present within a specified range.",
            &["minecraft:end_crystal"],
        ));
        let some = {
            let entities = entities.clone();
            move || entities.with(|e| !e.is_empty())
        };
        let use_total_count = e.add(
            boolean(
                "use-total-count",
                "Toggle between counting the total number of all selected entities or each entity individually.",
                true,
            )
            .visible(some.clone()),
        );
        let (total, one, some2, some3) = (use_total_count.clone(), use_total_count.clone(), some.clone(), some.clone());
        AutoLog {
            smart: g.add(
                boolean(
                    "predict-incoming-damage",
                    "Disconnects when it detects you're about to take enough damage to set you under the 'health' setting.",
                    true,
                )
                .visible(enabled.clone()),
            ),
            totem_pops: g.add(
                int("totem-pops", "Disconnects when you have popped this many totems. Set to 0 to disable.", 0).min(0),
            ),
            only_trusted: g.add(boolean(
                "only-trusted",
                "Disconnects when a player not on your friends list appears in render distance.",
                false,
            )),
            instant_death: g.add(boolean("32K", "Disconnects when a player near you can instantly kill you.", false)),
            smart_toggle: g.add(
                boolean(
                    "smart-toggle",
                    "Disables Auto Log after a low-health logout. WILL re-enable once you heal.",
                    false,
                )
                .visible(enabled),
            ),
            toggle_off: g.add(boolean("toggle-off", "Disables Auto Log after usage.", true)),
            toggle_auto_reconnect: g.add(boolean(
                "toggle-auto-reconnect",
                "Whether to disable Auto Reconnect after a logout.",
                true,
            )),
            combined_threshold: e.add(
                int(
                    "combined-entity-threshold",
                    "The minimum total number of selected entities that must be near you before disconnection occurs.",
                    10,
                )
                .min(1)
                .slider_max(32)
                .visible(move || total.get() && some2()),
            ),
            individual_threshold: e.add(
                int(
                    "individual-entity-threshold",
                    "The minimum number of entities individually that must be near you before disconnection occurs.",
                    2,
                )
                .min(1)
                .slider_max(16)
                .visible(move || !one.get() && some3()),
            ),
            range: e.add(
                int("range", "How close an entity has to be to you before you disconnect.", 5)
                    .min(1)
                    .slider_max(16)
                    .visible(some),
            ),
            health,
            entities,
            use_total_count,
            pops: 0,
        }
    }

    fn disconnect(&self, host: &mut dyn ClientHost, reason: &str) {
        let mut text = Text::literal(format!("[AutoLog] {reason}"));
        if let Some(m) = modules::get("auto-reconnect") {
            if m.is_active() && self.toggle_auto_reconnect.get() {
                let mut gray = mod_api::text::TextStyle::default();
                gray.color = Some("#808080".to_owned());
                text = text.append(Text::literal("\n\nINFO - AutoReconnect was disabled").with_style(gray));
                modules::toggle(&m, host);
            }
        }
        let _ = host.disconnect(Some(text));
    }

    fn off(&self, m: &Module) {
        if self.toggle_off.get() {
            m.queue_toggle();
        }
    }
}

impl Behaviour for AutoLog {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.pops = 0;
    }

    fn entity_event(&mut self, m: &Module, host: &mut dyn ClientHost, id: u32, event: i8) {
        if event != 35 || utils::me(host).is_none_or(|e| e.id() != id) {
            return;
        }
        self.pops += 1;
        if self.totem_pops.get() > 0 && self.pops >= self.totem_pops.get() {
            self.disconnect(host, &format!("Popped {} totems.", self.pops));
            self.off(m);
        }
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = utils::me(host) else { return };
        let health = mobs::health(host, me).unwrap_or(0.0);
        if health <= 0.0 {
            m.queue_toggle();
            return;
        }
        let minimum = self.health.get();
        if minimum > 0 {
            if health <= minimum as f32 {
                self.disconnect(host, &format!("Health was lower than {minimum}."));
                if self.smart_toggle.get() {
                    m.queue_toggle();
                    LISTENER.set(Some(self.health.clone()));
                } else {
                    self.off(m);
                }
                return;
            }
            if self.smart.get()
                && player::total_health(host) - player::possible_health_reductions(host, true, true) < minimum as f32
            {
                self.disconnect(host, &format!("Health was going to be lower than {minimum}."));
                self.off(m);
                return;
            }
        }
        let wanted = self.entities.get();
        if !self.only_trusted.get() && !self.instant_death.get() && wanted.is_empty() {
            return;
        }
        let all = utils::entities(host);
        for &e in all.iter().filter(|e| **e != me && utils::is_player(host, **e)) {
            if self.only_trusted.get() && !utils::is_friend(host, e) {
                let name = utils::entity_name(host, e);
                self.disconnect(host, &format!("Non-trusted player '§c{name}§f' appeared in your render distance."));
                self.off(m);
                return;
            }
            if self.instant_death.get()
                && utils::is_within(host, e, 8.0)
                && damage::attack(host, e, me) > player::total_health(host)
            {
                self.disconnect(host, "Anti-32k measures.");
                self.off(m);
                return;
            }
        }
        if wanted.is_empty() {
            return;
        }
        let range = f64::from(self.range.get());
        let mut counts: Vec<(String, i32)> = Vec::new();
        for e in all.into_iter().filter(|&e| utils::is_within(host, e, range)) {
            let kind = utils::kind(host, e);
            if !wanted.contains(&kind) {
                continue;
            }
            match counts.iter_mut().find(|c| c.0 == kind) {
                Some(c) => c.1 += 1,
                None => counts.push((kind, 1)),
            }
        }
        if self.use_total_count.get() {
            if counts.iter().map(|c| c.1).sum::<i32>() >= self.combined_threshold.get() {
                self.disconnect(host, "Total number of selected entities within range exceeded the limit.");
                self.off(m);
            }
        } else if let Some((kind, _)) = counts.iter().find(|c| c.1 >= self.individual_threshold.get()) {
            let name = host.translate(&format!("entity.{}", kind.replace(':', "."))).unwrap_or_else(|| kind.clone());
            self.disconnect(host, &format!("Number of {name} within range exceeded the limit."));
            self.off(m);
        }
    }
}
