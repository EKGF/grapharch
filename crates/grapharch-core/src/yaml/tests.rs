use {
    super::{Mapping, Number, Value, first_local_tag, from_slice, from_str},
    serde::{Deserialize, Serialize},
    std::collections::BTreeMap,
};

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Page {
    title:   String,
    summary: Option<String>,
    tags:    Vec<String>,
    labels:  BTreeMap<String, String>,
    draft:   bool,
    order:   u32,
}

fn value(text: &str) -> Value { from_str(text).unwrap() }

fn entry<'a>(value: &'a Value, key: &str) -> &'a Value {
    value
        .get(key)
        .unwrap_or_else(|| panic!("no key {key} in {value:?}"))
}

#[test]
fn only_true_and_false_are_booleans() {
    let read = value("a: yes\nb: no\nc: on\nd: off\ne: True\nf: FALSE\n");
    for key in ["a", "b", "c", "d"] {
        assert!(entry(&read, key).is_string(), "{key}");
    }
    assert_eq!(entry(&read, "e"), &Value::Bool(true));
    assert_eq!(entry(&read, "f"), &Value::Bool(false));
    assert!(from_str::<Page>("draft: yes\n").is_err());
    assert!(from_str::<Page>("draft: true\n").unwrap().draft);
}

#[test]
fn leading_zeros_and_underscores_are_text() {
    let read = value("a: 0755\nb: 1_000\nc: 0X1F\nd: 0x1F\ne: 0o17\nf: -3\n");
    assert_eq!(entry(&read, "a"), &Value::from("0755"));
    assert_eq!(entry(&read, "b"), &Value::from("1_000"));
    assert_eq!(entry(&read, "c"), &Value::from("0X1F"));
    assert_eq!(
        entry(&read, "d"),
        &Value::Number(Number::Unsigned(31))
    );
    assert_eq!(
        entry(&read, "e"),
        &Value::Number(Number::Unsigned(15))
    );
    assert_eq!(
        entry(&read, "f"),
        &Value::Number(Number::Negative(-3))
    );
    assert!(from_str::<Page>("order: 017\n").is_err());
    assert_eq!(
        from_str::<Page>("title: 0755\n").unwrap().title,
        "0755"
    );
}

#[test]
fn a_number_beyond_64_bits_is_refused_in_a_tree() {
    assert!(from_str::<Value>("a: 18446744073709551616\n").is_err());
}

#[test]
fn null_spellings_fill_text_and_empty_values_fill_collections() {
    let page: Page =
        from_str("title: ~\nsummary: ~\ntags:\nlabels:\n").unwrap();
    assert_eq!(page.title, "~");
    assert_eq!(page.summary, None);
    assert!(page.tags.is_empty() && page.labels.is_empty());
    assert_eq!(from_str::<Page>("title:\n").unwrap().title, "");
    assert!(from_str::<Page>("tags: ~\n").is_err());
    let read = value("a: ~\nb: null\nc:\nd: ''\n");
    for key in ["a", "b", "c"] {
        assert!(entry(&read, key).is_null(), "{key}");
    }
    assert_eq!(entry(&read, "d"), &Value::from(""));
}

#[test]
fn a_merge_key_is_an_ordinary_key() {
    let read = value("base: &base {x: 1}\nuse:\n  <<: *base\n  y: 2\n");
    let merged = entry(&read, "use");
    assert!(merged.get("x").is_none());
    assert_eq!(
        entry(merged, "<<").get("x"),
        Some(&Value::Number(Number::Unsigned(1)))
    );
}

#[test]
fn a_repeated_key_is_refused_by_a_tree_and_a_struct() {
    let error = from_str::<Value>("a: 1\na: 2\n").unwrap_err();
    assert!(
        error.to_string().contains("duplicate entry with key \"a\""),
        "{error}"
    );
    assert!(from_str::<Value>("0xB: a\n11: b\n").is_err());
    let error = from_str::<Page>("title: a\ntitle: b\n").unwrap_err();
    assert!(
        error.to_string().contains("duplicate field `title`"),
        "{error}"
    );
    let page: Page = from_str("labels: {a: x, a: y}\n").unwrap();
    assert_eq!(page.labels["a"], "y");
}

#[test]
fn one_input_holds_one_document() {
    assert!(from_str::<Value>("a: 1\n---\nb: 2\n").is_err());
    assert_eq!(
        from_str::<Page>("---\ntitle: a\n...\n").unwrap().title,
        "a"
    );
}

#[test]
fn an_empty_document_is_null_or_a_struct_of_defaults() {
    for text in ["", "  \n", "# comment\n", "---\n"] {
        assert!(value(text).is_null(), "{text:?}");
        assert_eq!(
            from_str::<Page>(text).unwrap(),
            Page::default(),
            "{text:?}"
        );
    }
    assert!(from_str::<Page>("~\n").is_err());
}

#[test]
fn a_byte_order_mark_is_not_content() {
    let page: Page = from_slice("\u{feff}title: a\n".as_bytes()).unwrap();
    assert_eq!(page.title, "a");
    assert!(from_slice::<Value>(&[b'a', b':', b' ', 0xff]).is_err());
}

#[test]
fn a_block_scalar_that_ends_the_input_keeps_its_line_break() {
    // YAML 1.2 clips a literal block to one final line break, also when the
    // input ends without one, as front matter cut before its `---` does.
    let page: Page = from_str("summary: |\n  one\n  two").unwrap();
    assert_eq!(page.summary.as_deref(), Some("one\ntwo\n"));
    let page: Page = from_str("summary: |-\n  one\n  two").unwrap();
    assert_eq!(page.summary.as_deref(), Some("one\ntwo"));
}

#[test]
fn an_application_tag_is_read_as_untagged_data_and_can_be_found() {
    let text = "a: !secret text\nb: !!str 12\nc: [!list 1]\n";
    let read = value(text);
    assert_eq!(entry(&read, "a"), &Value::from("text"));
    assert_eq!(entry(&read, "b"), &Value::from("12"));
    assert_eq!(first_local_tag(text).as_deref(), Some("!secret"));
    assert_eq!(
        first_local_tag("a: !!str 12\nb: '!quoted'\nc: |\n  !text\n"),
        None
    );
    assert_eq!(first_local_tag("a: [!list 1"), None);
}

#[test]
fn syntax_errors_name_their_line_and_column_on_one_line() {
    let error = from_str::<Value>("title: Hello: World\n").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("line 1, column 13"), "{message}");
    assert!(!message.contains('\n'), "{message}");
}

#[test]
fn a_mapping_keeps_source_order_and_any_key() {
    let read = value("b: 1\na: 2\n3: c\n");
    let mapping = read.as_mapping().unwrap();
    let keys: Vec<_> = mapping.keys().collect();
    assert_eq!(keys, [
        &Value::from("b"),
        &Value::from("a"),
        &Value::Number(Number::Unsigned(3))
    ]);
    assert!(mapping.contains_key("a") && !mapping.contains_key("3"));
    let mut mapping = mapping.clone();
    mapping.insert("b", Value::Bool(true));
    mapping.insert("z", Value::Null);
    assert_eq!(
        mapping.remove("a"),
        Some(Value::Number(Number::Unsigned(2)))
    );
    assert_eq!(mapping.len(), 3);
    assert_eq!(
        super::to_string(&mapping).unwrap(),
        "b: true\n3: c\nz: null\n"
    );
}

#[derive(Serialize)]
struct Written {
    title:  String,
    long:   String,
    words:  Vec<String>,
    empty:  Vec<String>,
    body:   String,
    count:  Option<u32>,
    nested: BTreeMap<String, Vec<u32>>,
}

#[test]
fn a_document_is_written_in_block_style_with_text_on_one_line() {
    let long = "word ".repeat(40);
    let written = Written {
        title:  "A: title".into(),
        long:   long.trim_end().to_owned(),
        words:  ["plain", "yes", "12", "", "it's"].map(String::from).into(),
        empty:  Vec::new(),
        body:   "one\ntwo\n".into(),
        count:  None,
        nested: [("k".to_owned(), vec![1, 2])].into(),
    };
    let text = super::to_string(&written).unwrap();
    assert_eq!(
        text,
        format!(
            "title: \"A: title\"\nlong: {}\nwords:\n- plain\n- \"yes\"\n- \
             \"12\"\n- \"\"\n- it's\nempty: []\nbody: |\n  one\n  two\ncount: \
             null\nnested:\n  k:\n  - 1\n  - 2\n",
            long.trim_end()
        )
    );
    let read = value(&text);
    assert_eq!(entry(&read, "title"), &Value::from("A: title"));
    assert_eq!(
        entry(&read, "words").as_sequence().map(<[Value]>::len),
        Some(5)
    );
    assert_eq!(entry(&read, "body"), &Value::from("one\ntwo\n"));
}

#[test]
fn a_tree_is_written_as_it_was_read() {
    let text = "a: text\nb:\n- 1\n- -2\n- 1.5\n- true\n- null\nc:\n  d: []\n";
    assert_eq!(super::to_string(&value(text)).unwrap(), text);
    let mut mapping = Mapping::new();
    mapping.insert("title", Value::from("x"));
    assert_eq!(super::to_string(&mapping).unwrap(), "title: x\n");
}
