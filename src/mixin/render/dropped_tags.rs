// Dropped items on a server: the client's item tick hands the whole list back through here.
fn dropped_tags(items: &horizon_client::join_seq::JoinList<horizon_client::entities::ItemEntity>) {
    use mod_meteor_client::mobs::Gear;
    for item in items.iter() {
        let i = &item.stack;
        mod_meteor_client::mobs::put_item(item.id, Gear {
            id: i.item.to_string(),
            count: i.count,
            damage: i.damage,
            enchantments: Vec::new(),
            custom_name: i.custom_name(),
        });
    }
}
