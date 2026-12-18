use super::*;

#[test]
fn known_tags_become_data_and_unknown_tags_are_diagnostics() {
    let body = "a: !!python/name:material.extensions.emoji.to_svg\nb: \
                !!python/object/apply:pymdownx.slugs.slugify\n  kwds:\n    \
                case: lower\nc: !!python/name:os.system\nd: \
                !!python/object/apply:subprocess.call [ls]\ne: \
                '!!python/name:quoted' # !!python/name:comment\n";
    let untagged = Untagged::read(body);
    let value: Value = grapharch_core::yaml::from_str(&untagged.body).unwrap();
    let map = value.as_mapping().unwrap();
    let entry = |key: &str| map.get(key).unwrap();
    assert!(
        PythonReference::EmojiToSvg.is(entry("a")),
        "{:?}",
        entry("a")
    );
    assert_eq!(
        entry("b").get("kwds").and_then(|kwds| kwds.get("case")),
        Some(&Value::from("lower"))
    );
    assert_eq!(entry("c"), &Value::Null);
    assert_eq!(
        entry("d").as_sequence(),
        Some([Value::from("ls")].as_slice())
    );
    assert_eq!(entry("e"), &Value::from("!!python/name:quoted"));
    assert_eq!(untagged.warnings.len(), 2);
    assert!(
        untagged
            .warnings
            .iter()
            .all(|w| w.code == WarningCode::UnknownYamlTag)
    );
}
