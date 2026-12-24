// `.server plugins`: the completions of the version command's argument.
fn meteor_suggestions(data: &[u8]) {
    let mut r = horizon_protocol::buf::Reader::new(data);
    let names = (|| {
        r.varint()?;
        r.varint()?;
        r.varint()?;
        let n = r.count(usize::MAX)?;
        let mut names = Vec::new();
        for _ in 0..n {
            names.push(r.string(32767)?);
            if r.bool()? {
                r.nbt()?;
            }
        }
        horizon_protocol::Result::Ok(names)
    })();
    if let Ok(names) = names {
        mod_meteor_client::commands::info::suggestions(names);
    }
}
