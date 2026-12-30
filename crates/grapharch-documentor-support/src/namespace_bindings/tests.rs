use {
    super::NamespaceBindings,
    crate::source_prefixes::{PrefixConflict, SourcePrefixes},
};

#[test]
fn well_known_vocabularies_include_dublin_core_elements() {
    let map = NamespaceBindings::well_known().into_map();
    for (namespace, prefix) in [
        ("http://purl.org/dc/elements/1.1/", "dc"),
        ("http://purl.org/dc/terms/", "dct"),
        ("http://www.w3.org/ns/dcat#", "dcat"),
        ("http://www.w3.org/ns/prov#", "prov"),
        ("http://purl.org/vocab/vann/", "vann"),
        ("http://xmlns.com/foaf/0.1/", "foaf"),
        ("https://schema.org/", "schema"),
        ("http://www.w3.org/2006/time#", "time"),
    ] {
        assert_eq!(
            map.get(namespace).map(String::as_str),
            Some(prefix)
        );
    }
    let prefixes: std::collections::BTreeSet<_> = map.values().collect();
    assert_eq!(
        prefixes.len(),
        map.len(),
        "prefixes must be unique"
    );
}

#[test]
fn prof_iris_render_as_prefixed_names() {
    let map = NamespaceBindings::well_known().into_map();
    let render = |iri: &str| {
        map.iter()
            .filter(|(namespace, _)| iri.starts_with(namespace.as_str()))
            .max_by_key(|(namespace, _)| namespace.len())
            .map(|(namespace, prefix)| {
                format!("{prefix}:{}", &iri[namespace.len()..])
            })
    };
    assert_eq!(
        render("http://www.w3.org/ns/dx/prof/Profile").as_deref(),
        Some("prof:Profile")
    );
    assert_eq!(
        render("http://www.w3.org/ns/dx/prof/role/specification").as_deref(),
        Some("role:specification")
    );
}

#[test]
fn source_declarations_outrank_well_known_prefixes() -> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.declare("https://example.org/time#", "time")?;
    bindings.declare("http://purl.org/dc/elements/1.1/", "dce")?;
    let map = bindings.into_map();
    assert_eq!(
        map.get("https://example.org/time#").map(String::as_str),
        Some("time")
    );
    assert!(!map.contains_key("http://www.w3.org/2006/time#"));
    assert_eq!(
        map.get("http://purl.org/dc/elements/1.1/")
            .map(String::as_str),
        Some("dce")
    );
    Ok(())
}

#[test]
fn aliases_never_replace_a_declared_namespace() -> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.declare("https://example.org/a#", "own")?;
    bindings.declare_alias("https://example.org/a#", "alias")?;
    assert_eq!(
        bindings
            .into_map()
            .get("https://example.org/a#")
            .map(String::as_str),
        Some("own")
    );
    Ok(())
}

#[test]
fn publication_defaults_never_replace_source_declarations() -> anyhow::Result<()>
{
    let mut bindings = NamespaceBindings::well_known();
    bindings.declare("https://example.org/a#", "own")?;
    let map = bindings
        .with_default("https://example.org/a#", "fallback")
        .into_map();
    assert_eq!(
        map.get("https://example.org/a#").map(String::as_str),
        Some("own")
    );
    Ok(())
}

#[test]
fn preferred_namespaces_outrank_source_prefixes() -> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.prefer("https://example.org/a#", "own", "urn:ontology:a")?;
    let map = bindings
        .with_source_prefixes(&SourcePrefixes::from_declarations([
            ("alias", "https://example.org/a#", "a.ttl"),
            ("own", "https://example.org/b#", "b.ttl"),
            ("ex", "https://example.org/c#", "c.ttl"),
        ]))
        .into_map();
    assert_eq!(
        map.get("https://example.org/a#").map(String::as_str),
        Some("own")
    );
    assert_eq!(map.get("https://example.org/b#"), None);
    assert_eq!(
        map.get("https://example.org/c#").map(String::as_str),
        Some("ex")
    );
    Ok(())
}

#[test]
fn one_ontology_namespace_with_two_preferred_prefixes_is_a_conflict()
-> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.prefer("https://example.org/a#", "one", "urn:ontology:a")?;
    bindings.prefer("https://example.org/a#", "two", "urn:ontology:b")?;
    let issues = bindings.conflicts().issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, PrefixConflict::CODE);
    assert_eq!(
        bindings
            .into_map()
            .get("https://example.org/a#")
            .map(String::as_str),
        Some("one"),
        "the first preferred prefix is kept"
    );
    Ok(())
}

#[test]
fn one_prefix_for_three_namespaces_shows_them_in_full() -> anyhow::Result<()> {
    // DPROD: one prefix bound to three namespaces across files.
    let sources = SourcePrefixes::from_declarations([
        (
            "dprod",
            "https://www.omg.org/spec/DPROD/dprod/",
            "dprod.ttl",
        ),
        (
            "dprod",
            "https://ekgf.org/dprod/spec/develop/",
            "develop.ttl",
        ),
        (
            "dprod",
            "https://www.omg.org/spec/DPROD/contracts/",
            "contracts.ttl",
        ),
        ("ex", "https://example.org/c#", "c.ttl"),
    ]);
    let bindings =
        NamespaceBindings::well_known().with_source_prefixes(&sources);
    let issues = bindings.conflicts().issues();
    assert_eq!(issues.len(), 1);
    for namespace in [
        "<https://www.omg.org/spec/DPROD/dprod/> in dprod.ttl",
        "<https://ekgf.org/dprod/spec/develop/> in develop.ttl",
        "<https://www.omg.org/spec/DPROD/contracts/> in contracts.ttl",
    ] {
        assert!(
            issues[0].message.contains(namespace),
            "{}",
            issues[0].message
        );
    }
    let map = bindings.into_map();
    assert!(
        !map.values().any(|prefix| prefix == "dprod"),
        "the conflicting prefix binds nothing"
    );
    assert_eq!(
        map.get("https://example.org/c#").map(String::as_str),
        Some("ex")
    );
    Ok(())
}

#[test]
fn two_declarations_of_one_prefix_withdraw_it() -> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.declare_from("https://example.org/a#", "ex", "a.ttl")?;
    bindings.declare_from("https://example.org/b#", "ex", "b.ttl")?;
    assert_eq!(bindings.conflicts().issues().len(), 1);
    assert!(!bindings.into_map().values().any(|prefix| prefix == "ex"));
    Ok(())
}

/// The binding of `namespace` after `sources` filled the gaps.
fn missing<'a>(
    sources: impl IntoIterator<Item = (&'a str, &'a str, &'a str)>,
    namespace: &str,
) -> Option<String> {
    NamespaceBindings::well_known()
        .with_missing_prefixes(&SourcePrefixes::from_declarations(sources))
        .into_map()
        .remove(namespace)
}

#[test]
fn missing_prefixes_never_rename_a_bound_namespace() {
    let sources = [
        ("dcterms", "http://purl.org/dc/terms/", "a.ttl"),
        ("org", "https://example.org/a#", "a.ttl"),
        ("ex", "https://example.org/b#", "a.ttl"),
    ];
    for (namespace, prefix) in [
        ("http://purl.org/dc/terms/", Some("dct")),
        ("http://www.w3.org/ns/org#", Some("org")),
        ("https://example.org/a#", None),
        ("https://example.org/b#", Some("ex")),
    ] {
        assert_eq!(
            missing(sources, namespace).as_deref(),
            prefix,
            "{namespace}"
        );
    }
}

#[test]
fn a_missing_prefix_with_two_namespaces_binds_neither() {
    let sources = [
        ("ex", "https://example.org/a#", "a.ttl"),
        ("ex", "https://example.org/b#", "b.ttl"),
    ];
    assert_eq!(missing(sources, "https://example.org/a#"), None);
    assert_eq!(missing(sources, "https://example.org/b#"), None);
}

#[test]
fn two_missing_prefixes_of_one_namespace_have_one_winner() {
    let one = ("one", "https://example.org/a#", "a.ttl");
    let two = ("two", "https://example.org/a#", "b.ttl");
    for sources in [[one, two], [two, one]] {
        assert_eq!(
            missing(sources, "https://example.org/a#").as_deref(),
            Some("two")
        );
    }
}
