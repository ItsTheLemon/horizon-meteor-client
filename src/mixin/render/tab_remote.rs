// The same as `tab_local.rs`, on a server.
fn tab_remote(
    mut value: Option<(Vec<horizon_client::tab_list::TabPlayer>, bool, Vec<u128>)>,
) -> Option<(Vec<horizon_client::tab_list::TabPlayer>, bool, Vec<u128>)> {
    // `tablist-size` below the game's own 80
    let keep = |players: &mut Vec<horizon_client::tab_list::TabPlayer>| {
        let Some(size) = mod_meteor_client::tab::tab_size() else { return };
        if size < players.len().min(80) {
            let ids: Vec<u128> = horizon_client::tab_list::sorted_players(players, &Default::default())
                .iter()
                .take(size)
                .map(|p| p.uuid)
                .collect();
            players.retain(|p| ids.contains(&p.uuid));
        }
    };
    let change_name = |p: &mut horizon_client::tab_list::TabPlayer| {
        use mod_meteor_client::modules::player::name_protect::replace_name;
        let change = mod_meteor_client::tab::name(&p.name, p.game_mode);
        let shown = p.display_name.as_ref().map_or_else(|| p.name.clone(), |d| d.to_string());
        if change.is_none() && replace_name(&shown).is_none() {
            return;
        }
        let change = change.unwrap_or(mod_meteor_client::tab::Name { color: None, suffix: None });
        // Java replaces `getNameForDisplay`: the display name or the bare profile name
        let mut name = match p.display_name {
            Some(_) => {
                let mut bare = p.clone();
                bare.game_mode = 0;
                horizon_client::tab_list::name_for_display(&bare, &Default::default())
            }
            None => horizon_client::text::Text::literal(p.name.clone()),
        };
        if replace_name(&name.plain()).is_some() {
            let mut spans = name.spans.clone();
            for span in &mut spans {
                if let Some(text) = replace_name(&span.text) {
                    span.text = text;
                }
            }
            name = horizon_client::text::Text::from_spans(spans);
        }
        if let Some(color) = change.color {
            let mut style = name.spans.first().map(|s| s.style.clone()).unwrap_or_default();
            style.color = Some(color);
            name = horizon_client::text::Text::styled(mod_meteor_client::tab::strip_color_codes(&name.plain()), style);
        }
        if let Some(suffix) = change.suffix {
            name = horizon_client::text::Text::literal("").append(name).append(horizon_client::text::Text::literal(suffix));
        }
        let mut component = name.component();
        // spectators' names are italic at the root; this one says it is not
        if let Some(o) = component.as_object_mut() {
            o.entry("italic").or_insert(false.into());
        }
        let mut root = ::serde_json::Map::new();
        root.insert("text".to_owned(), "".into());
        root.insert("extra".to_owned(), ::serde_json::Value::Array(vec![component]));
        p.display_name = Some(::serde_json::Value::Object(root));
    };
    if let Some((players, _, _)) = value.as_mut() {
        keep(players);
        players.iter_mut().for_each(change_name);
    }
    value
}
