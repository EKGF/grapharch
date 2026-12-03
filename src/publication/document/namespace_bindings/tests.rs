use {
    super::NamespaceBindings,
    crate::publication::document::source_prefixes::{
        PrefixConflict,
        SourcePrefixes,
    },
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
fn conflicting_source_declarations_fail() -> anyhow::Result<()> {
    let mut bindings = NamespaceBindings::well_known();
    bindings.declare("https://example.org/a#", "ex")?;
    assert!(bindings.declare("https://example.org/b#", "ex").is_err());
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
        ])?)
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
fn one_ontology_namespace_with_two_preferred_prefixes_is_a_conflict() {
    let mut bindings = NamespaceBindings::well_known();
    bindings
        .prefer("https://example.org/a#", "one", "urn:ontology:a")
        .unwrap();
    let error = bindings
        .prefer("https://example.org/a#", "two", "urn:ontology:b")
        .unwrap_err();
    assert!(
        error.downcast_ref::<PrefixConflict>().is_some(),
        "{error}"
    );
    assert!(
        error.to_string().starts_with(PrefixConflict::CODE),
        "{error}"
    );
}

#[test]
fn two_files_binding_one_prefix_differently_is_a_conflict() {
    let error = SourcePrefixes::from_declarations([
        ("ex", "https://example.org/a#", "a.ttl"),
        ("ex", "https://example.org/b#", "b.ttl"),
    ])
    .unwrap_err();
    assert!(
        error.downcast_ref::<PrefixConflict>().is_some(),
        "{error}"
    );
}
