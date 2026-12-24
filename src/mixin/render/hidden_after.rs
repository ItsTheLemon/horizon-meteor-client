fn hidden_after(value: (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,), game: &mut Game<'_>) -> (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,) {
    crate::game::remote::meteor_hidden::after(game);
    value
}
