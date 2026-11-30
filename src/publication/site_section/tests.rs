use super::SectionRoute;

#[test]
fn section_routes_are_relative_directories() {
    for valid in ["", "code/", "data/sets/"] {
        assert!(SectionRoute::try_new(valid).is_ok(), "{valid}");
    }
    for invalid in ["/code/", "code", "../data/", "data//", "a b/"] {
        assert!(
            SectionRoute::try_new(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn landing_links_are_relative_to_the_landing_page() {
    let code = SectionRoute::try_new("code/").unwrap();
    assert_eq!(
        code.link_to("code/modules/"),
        "../code/modules/index.md"
    );
    assert_eq!(code.index_path(), "code/index.md");
    let home = SectionRoute::try_new("").unwrap();
    assert_eq!(home.link_to("docs/"), "docs/index.md");
}
