// LocalPlayerMixin.onUpdateTargetedEntity (NoMiningTrace).
fn meteor_trace_entity(value: Option<EntityPick>, game: &Game<'_>) -> Option<EntityPick> {
    value.filter(|p| game.entity_reach_override.get().is_some() || !crate::game::remote::meteor_player::gives_way(game, p.id))
}
