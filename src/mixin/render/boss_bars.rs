fn meteor_boss_bars(value: Vec<horizon_client::hud_overlays::BossBar>) -> Vec<horizon_client::hud_overlays::BossBar> {
    let Some((hide_name, stack)) = mod_meteor_client::modules::render::boss_stack::config() else { return value };
    let mut kept: Vec<(horizon_client::hud_overlays::BossBar, String, u32)> = Vec::new();
    for bar in value {
        let name = bar.name.plain();
        match kept.iter_mut().find(|k| stack && k.1 == name) {
            Some(k) => k.2 += 1,
            None => kept.push((bar, name, 1)),
        }
    }
    kept.into_iter()
        .map(|(mut bar, _, count)| {
            if hide_name {
                bar.name = horizon_client::text::Text::empty();
            } else if count > 1 {
                bar.name = bar.name.append(horizon_client::text::Text::literal(format!(" x{count}")));
            }
            bar
        })
        .collect()
}
