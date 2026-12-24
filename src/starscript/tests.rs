//! `mod_api::testing` needs the SDK's `testing` feature, which a native build refuses: add it as a dev-dependency to run these.
use super::*;
use mod_api::testing::FakeHost;

fn run_text(source: &str) -> Result<String, String> {
    let ss = ValueMap::default();
    standard_library(&ss);
    let player = ValueMap::default();
    player.set("_toString", "Steve").set("health", 19.5).set("x", 10.0);
    ss.set("player", player).set("name", "world");
    ss.function("two", |_, _| Ok(2.0.into()));
    let parsed = parse(source);
    if let Some(e) = parsed.errors.first() {
        return Err(e.to_string());
    }
    let host = FakeHost::default();
    run(&compile(&parsed), &ss, &host)
        .map(|s| s.iter().map(|s| if s.index == 0 { s.text.clone() } else { format!("#{}<{}>", s.index, s.text) }).collect())
}

/// `expected.tsv` is what Starscript 0.2.5 on Java answers: source, output or error, colour tokens.
#[test]
fn same_as_java() {
    for line in include_str!("expected.tsv").lines() {
        let mut parts = line.split('\t');
        let (source, output, tokens) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        let got = run_text(source).unwrap_or_else(|e| format!("ERR {e}"));
        assert_eq!(got, output, "{source}");
        let got: Vec<String> = semantic_tokens(source).iter().map(|(k, a, b)| format!("{k:?}:{a}-{b}")).collect();
        assert_eq!(got.join(" "), tokens, "{source}");
    }
}

#[test]
fn completes_names() {
    let ss = ValueMap::default();
    let player = ValueMap::default();
    player.set("_toString", "Steve").set("health", 1.0).set("hunger", 1.0);
    ss.set("player", player).set("ping", 1.0);
    ss.function("pad", |_, _| Ok(Value::Null));
    let at = |source: &str| {
        let mut out = Vec::new();
        completions(source, source.chars().count(), &ss, &FakeHost::default(), &mut |n, f| out.push(format!("{n}{f}")));
        out
    };
    assert_eq!(at("{p"), ["padtrue", "pingfalse", "playerfalse"]);
    assert_eq!(at("{player.h"), ["healthfalse", "hungerfalse"]);
    assert_eq!(at("{player."), ["healthfalse", "hungerfalse"]);
    assert_eq!(at("text"), [""; 0]);
}
