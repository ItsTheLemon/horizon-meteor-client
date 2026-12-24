// Dropped items in this client's own world: each ticked item passes through here.
fn swept_tags(item: &mut horizon_client::entities::ItemEntity) {
    use mod_meteor_client::mobs::Gear;
    let i = &item.stack;
    mod_meteor_client::mobs::put_item(item.id, Gear {
        id: i.item.to_string(),
        count: i.count,
        damage: i.damage,
        enchantments: Vec::new(),
        custom_name: i.custom_name(),
    });
}
