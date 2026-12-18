use super::Frontmatter;

fn read(text: &str) -> anyhow::Result<Frontmatter> {
    Ok(grapharch_core::yaml::from_str(text)?)
}

#[test]
fn frontmatter_text_keeps_yaml_1_1_words_and_number_spellings() {
    let page =
        read("title: yes\ndescription: ~\nletter_prefix: 007\nicon: on\n")
            .unwrap();
    assert_eq!(page.title.as_deref(), Some("yes"));
    assert_eq!(page.description, None);
    assert_eq!(page.letter_prefix.as_deref(), Some("007"));
    assert_eq!(page.icon.as_deref(), Some("on"));
}

#[test]
fn frontmatter_refuses_a_repeated_key_and_a_second_document() {
    assert!(read("title: a\ntitle: b\n").is_err());
    assert!(read("title: a\n---\ntitle: b\n").is_err());
    assert!(read("title: Hello: World\n").is_err());
}

#[test]
fn empty_frontmatter_is_a_page_without_hints() {
    let page = read("").unwrap();
    assert!(page.title.is_none() && page.hide.is_empty());
}

#[test]
fn a_block_description_cut_before_the_closing_rule_keeps_its_line_break() {
    // The collector reads the text between the `---` lines without the
    // line break that ends its last line.
    let page = read("title: a\ndescription: |\n  one\n  two").unwrap();
    assert_eq!(page.description.as_deref(), Some("one\ntwo\n"));
}
