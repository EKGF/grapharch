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
    assert!(
        Config::parse("site_name: Docs\nuse_directory_urls: true\n").is_ok()
    );
    let error = Config::parse("site_name: Docs\nuse_directory_urls: yes\n")
        .err()
        .expect("`yes` is text, not true");
    assert!(
        error
            .to_string()
            .contains("use_directory_urls must be true"),
        "{error}"
    );
}
