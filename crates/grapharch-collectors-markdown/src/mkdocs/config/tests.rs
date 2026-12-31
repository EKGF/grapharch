use super::Config;

#[test]
fn a_tag_left_after_tag_reading_is_an_error() {
    let error =
        Config::parse("site_name: Docs\nextra: {a: !one 1, b: !two 2}\n")
            .err()
            .expect("a second tag on one line is not read as data");
    assert!(
        error
            .to_string()
            .contains("MkDocs YAML tag !two remained after tag reading"),
        "{error}"
    );
}

#[test]
fn a_repeated_option_and_a_second_document_are_errors() {
    assert!(Config::parse("site_name: Docs\nsite_name: Other\n").is_err());
    assert!(Config::parse("site_name: Docs\n---\nsite_name: Other\n").is_err());
}

#[test]
fn only_a_yaml_1_2_boolean_enables_directory_urls() {
    for (value, warnings) in [("true", 0), ("false", 1), ("yes", 1)] {
        let config = Config::parse(&format!(
            "site_name: Docs\nuse_directory_urls: {value}\n"
        ))
        .unwrap();
        assert_eq!(config.warnings.len(), warnings, "{value}");
    }
}
