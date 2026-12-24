//! What `.settings` needs of a setting: `Setting.toString()`'s value, `getSuggestions` and
//! `getIdentifierSuggestions`, and the registries the id settings are read against.
use super::{AmplifierMap, AnySetting, BlockData, FontFace, Kind, ListOf, Setting, SettingColor};
use crate::commands::Candidates;
use crate::client as game;

/// Java's `Double.toString`.
pub fn java_double(v: f64) -> String {
    let a = v.abs();
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if a != 0.0 && !(1e-3..1e7).contains(&a) {
        let s = format!("{v:E}");
        let (digits, exponent) = s.split_once('E').unwrap_or((&s, "0"));
        let point = if digits.contains('.') { "" } else { ".0" };
        return format!("{digits}{point}E{exponent}");
    }
    format!("{v:?}")
}

/// The registry an id setting is over; None: names, not ids.
pub fn registry(of: ListOf) -> Option<&'static str> {
    Some(match of {
        ListOf::Block => "minecraft:block",
        ListOf::Item => "minecraft:item",
        ListOf::EntityType => "minecraft:entity_type",
        ListOf::Enchantment => "minecraft:enchantment",
        ListOf::ParticleType => "minecraft:particle_type",
        ListOf::ScreenHandler => "minecraft:menu",
        ListOf::SoundEvent => "minecraft:sound_event",
        ListOf::StatusEffect => "minecraft:mob_effect",
        ListOf::BlockEntityType => "minecraft:block_entity_type",
        ListOf::Module | ListOf::PacketType | ListOf::ClientPacket | ListOf::ServerPacket | ListOf::Potion | ListOf::Strings => return None,
    })
}

/// `parseId`: the id when the registry has it. A registry the game does not give keeps every id.
pub fn known_id(of: ListOf, name: &str) -> Option<String> {
    let id = super::namespaced(name);
    // a dynamic registry's key is made without looking
    if of == ListOf::Enchantment {
        return Some(id);
    }
    let ids = registry(of).map(game::registry_ids).unwrap_or_default();
    (ids.is_empty() || ids.contains(&id)).then_some(id)
}

/// `EntityTypeListSetting.groups`
pub const GROUPS: [&str; 5] = ["animal", "wateranimal", "monster", "ambient", "misc"];

/// The entity types of a group.
pub fn group(name: &str) -> Vec<String> {
    use mod_api::MobCategory as C;
    let wanted: &[C] = match name {
        "animal" => &[C::Creature],
        "wateranimal" => &[C::WaterAmbient, C::WaterCreature, C::UndergroundWaterCreature, C::Axolotls],
        "monster" => &[C::Monster],
        "ambient" => &[C::Ambient],
        "misc" => &[C::Misc],
        _ => return Vec::new(),
    };
    game::entity_categories().iter().filter(|(_, c)| wanted.contains(c)).map(|(id, _)| id.clone()).collect()
}

fn entry(of: ListOf, id: &str) -> String {
    match of {
        ListOf::Block => format!("Block{{{id}}}"),
        ListOf::EntityType => format!("entity.{}", id.replacen(':', ".", 1).replace('/', ".")),
        ListOf::Enchantment => format!("ResourceKey[minecraft:enchantment / {id}]"),
        ListOf::SoundEvent => format!("SoundEvent[location={id}, fixedRange=Optional.empty]"),
        _ => id.to_owned(),
    }
}

/// JOML's `Vector3d.toString()`.
fn joml(v: [f64; 3]) -> String {
    let part = |x: f64| {
        let s = format!("{:.3E}", x.abs());
        let (digits, exponent) = s.split_once('E').unwrap_or((&s, "0"));
        let sign = if exponent.starts_with('-') { "" } else { "+" };
        format!("{}{digits}E{sign}{exponent}", if x < 0.0 { "-" } else { " " })
    };
    format!("({} {} {})", part(v[0]), part(v[1]), part(v[2]))
}

/// `String.valueOf(setting.get())`. Classes Java prints as `Name@hash` show their id.
pub fn show(s: &dyn AnySetting) -> String {
    let any = s.as_any();
    let value = |t: &str| s.to_tag().str_or(t, "").to_owned();
    macro_rules! get {
        ($t:ty) => {
            any.downcast_ref::<Setting<$t>>().map(|s| s.get()).unwrap_or_default()
        };
    }
    let color = |c: SettingColor| format!("{} {} {} {}", c.r, c.g, c.b, c.a);
    match *s.kind() {
        Kind::Bool => get!(bool).to_string(),
        Kind::Int { .. } => match any.downcast_ref::<Setting<i64>>() {
            Some(s) => s.get().to_string(),
            None => get!(i32).to_string(),
        },
        Kind::Double { .. } => java_double(get!(f64)),
        Kind::Enum(_) | Kind::String => value("value"),
        Kind::Id(of) => entry(of, &get!(String)),
        Kind::Color => any.downcast_ref::<Setting<SettingColor>>().map(|s| color(s.get())).unwrap_or_default(),
        Kind::ColorList => format!("[{}]", get!(Vec<SettingColor>).into_iter().map(color).collect::<Vec<_>>().join(", ")),
        Kind::Keybind => get!(super::Keybind).to_string(),
        Kind::BlockPos => {
            let [x, y, z] = get!([i32; 3]);
            format!("BlockPos{{x={x}, y={y}, z={z}}}")
        }
        Kind::Vector3d { .. } => joml(get!([f64; 3])),
        Kind::List(of) => format!("[{}]", get!(Vec<String>).iter().map(|v| entry(of, v)).collect::<Vec<_>>().join(", ")),
        Kind::File(_) => get!(super::FilePath).0,
        Kind::FontFace => any
            .downcast_ref::<Setting<FontFace>>()
            .map(|s| s.get())
            .map(|f| format!("{} {}", f.family, if f.style == "BoldItalic" { "Bold Italic" } else { &f.style }))
            .unwrap_or_default(),
        Kind::AmplifierMap => {
            let map = get!(AmplifierMap);
            format!("{{{}}}", map.0.iter().map(|(k, v)| format!("{k}=>{v}")).collect::<Vec<_>>().join(", "))
        }
        Kind::BlockData => {
            let map = get!(BlockData);
            format!("{{{}}}", map.0.0.iter().map(|(k, v)| format!("{}={v:?}", entry(ListOf::Block, k))).collect::<Vec<_>>().join(", "))
        }
        // `Key` has no text of its own
        Kind::Keys => format!("{:?}", s.to_tag().list("value")),
        Kind::Generic => format!("{:?}", get!(super::Generic).0),
    }
}

/// `getIdentifierSuggestions`, or else `getSuggestions`.
pub fn suggestions(s: &dyn AnySetting) -> Candidates {
    let names = |v: &[&str]| Candidates::Names(v.iter().map(|s| (*s).to_owned()).collect());
    match *s.kind() {
        Kind::Bool => names(&["true", "false", "toggle"]),
        Kind::Color => names(&["0 0 0 255", "225 25 25 255", "25 225 25 255", "25 25 225 255", "255 255 255 255"]),
        Kind::FontFace => names(&["JetBrainsMono-Regular", "Arial-Bold"]),
        Kind::Enum(all) => names(all),
        Kind::List(ListOf::Module) => Candidates::Names(crate::modules::all().iter().map(|m| m.info.name.to_owned()).collect()),
        Kind::List(of @ (ListOf::PacketType | ListOf::ClientPacket | ListOf::ServerPacket)) => {
            Candidates::Names(game::packet_names().into_iter().filter(|p| of.has_packet(p)).collect())
        }
        Kind::List(ListOf::EntityType) => {
            let ids = game::registry_ids("minecraft:entity_type");
            Candidates::Names(GROUPS.iter().map(|s| (*s).to_owned()).chain(ids.iter().cloned()).collect())
        }
        Kind::List(of) | Kind::Id(of) => match registry(of) {
            Some(r) => Candidates::Ids(game::registry_ids(r).to_vec()),
            None => names(&[]),
        },
        _ => names(&[]),
    }
}
