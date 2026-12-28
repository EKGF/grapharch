//! The authorities of a menu, which are not the owner of the repositories.
use {
    super::{
        super::forge_api::Visibility,
        Menu,
        tests::{menu_of, own, repository},
    },
    oxrdf::NamedNode,
};

const NAMES: &str = r#"
<urn:a:harbour> rdfs:label "Harbour Board" .
<urn:a:canal> rdfs:label "Canal Trust" .
<urn:a:river> rdfs:label "River Office" .
"#;

/// The menu of the website of `org/{current}` for the families `[name,
/// authorities]`, each with a repository of the same name.
async fn menu(names: &str, families: &[(&str, &str)], current: &str) -> Menu {
    let mut file = format!(
        "@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> . \
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> . {names}"
    );
    for (name, authorities) in families {
        file += &format!(
            "<urn:f:{name}> a artgov:Family ; rdfs:label \"{name}\" . "
        );
        for authority in authorities.split_whitespace() {
            file += &format!(
                "<urn:f:{name}> artgov:governedBy <urn:a:{authority}> . "
            );
        }
    }
    let repositories = families
        .iter()
        .map(|(name, _)| {
            repository(name, Visibility::Public, &format!("urn:f:{name}"))
        })
        .chain([repository("loose", Visibility::Public, "")])
        .collect();
    menu_of(
        &file,
        repositories,
        &own(&[&format!("org/{current}")], &[]),
    )
    .await
}

fn shown(menu: &Menu) -> Vec<(&str, &str)> {
    menu.families
        .iter()
        .map(|family| {
            (
                family.heading.as_deref().unwrap_or_default(),
                family.group.label.as_str(),
            )
        })
        .collect()
}

#[tokio::test]
async fn one_authority_has_no_heading() {
    let menu = menu(
        NAMES,
        &[("b", "harbour"), ("a", "harbour"), ("c", "")],
        "b",
    )
    .await;
    assert_eq!(shown(&menu), [("", "a"), ("", "b"), ("", "c")]);
    assert!(menu.unnamed.is_empty());
}

#[tokio::test]
async fn the_authority_of_the_website_is_first_then_the_others_by_label() {
    let families = [
        ("a", "canal"),
        ("b", "harbour"),
        ("c", "river"),
        ("d", "river"),
        ("e", ""),
    ];
    assert_eq!(shown(&menu(NAMES, &families, "b").await), [
        ("Harbour Board", "b"),
        ("Canal Trust", "a"),
        ("River Office", "c"),
        ("River Office", "d"),
        ("Other families", "e"),
    ]);
    // An unclassified repository has the authority with the most families.
    let unclassified = [
        ("River Office", "c"),
        ("River Office", "d"),
        ("Canal Trust", "a"),
        ("Harbour Board", "b"),
        ("Other families", "e"),
    ];
    assert_eq!(
        shown(&menu(NAMES, &families, "loose").await),
        unclassified
    );
    // Of equals it is the first by label.
    assert_eq!(
        shown(&menu(NAMES, &families[..2], "loose").await),
        [("Canal Trust", "a"), ("Harbour Board", "b")]
    );
}

#[tokio::test]
async fn a_family_of_several_authorities_appears_once() {
    let families =
        [("a", "harbour"), ("both", "harbour canal"), ("c", "canal")];
    assert_eq!(shown(&menu(NAMES, &families, "a").await), [
        ("Harbour Board", "a"),
        ("Harbour Board", "both"),
        ("Canal Trust", "c"),
    ]);
    // Neither is the website's own, so the first by label has it.
    let elsewhere =
        [("a", "harbour"), ("both", "harbour canal"), ("r", "river")];
    assert_eq!(shown(&menu(NAMES, &elsewhere, "r").await), [
        ("River Office", "r"),
        ("Canal Trust", "both"),
        ("Harbour Board", "a"),
    ]);
    // The other authority has nothing else, so the menu has one.
    assert_eq!(shown(&menu(NAMES, &elsewhere[..2], "a").await), [
        ("", "a"),
        ("", "both"),
    ]);
}

#[tokio::test]
async fn an_authority_without_a_label_keeps_its_families() {
    let families = [("a", "nameless"), ("b", "harbour")];
    let nameless = [NamedNode::new_unchecked("urn:a:nameless")];
    let several = menu(NAMES, &families, "b").await;
    assert_eq!(shown(&several), [
        ("Harbour Board", "b"),
        ("Unnamed authority", "a"),
    ]);
    assert_eq!(several.unnamed, nameless);
    // It is missing as well when there is only one.
    let one = menu(NAMES, &families[..1], "a").await;
    assert_eq!(shown(&one), [("", "a")]);
    assert_eq!(one.unnamed, nameless);
}

#[tokio::test]
async fn an_authority_without_repositories_to_show_is_not_named() {
    let file = "@prefix artgov: \
                <https://ekgf.org/ontology/artifact-governance#> . @prefix \
                rdfs: <http://www.w3.org/2000/01/rdf-schema#> . <urn:f:a> a \
                artgov:Family ; rdfs:label \"a\" ; artgov:governedBy \
                <urn:a:shown> . <urn:f:b> a artgov:Family ; rdfs:label \"b\" \
                ; artgov:governedBy <urn:a:hidden> .";
    let menu = menu_of(
        file,
        vec![
            repository("a", Visibility::Public, "urn:f:a"),
            repository("b", Visibility::Private, "urn:f:b"),
        ],
        &own(&["org/a"], &[]),
    )
    .await;
    assert_eq!(shown(&menu), [("", "a")]);
    assert_eq!(menu.unnamed, [NamedNode::new_unchecked(
        "urn:a:shown"
    )]);
}
