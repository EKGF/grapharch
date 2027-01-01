//! The application profiles of a use case are its own and those of every use
//! case above it, each with the use cases that state it. The standards that a
//! use case itself conforms to are something else, and are not inherited.
use {
    crate::{page_words, site_fixture},
    anyhow::Result,
    page_words::{all, cell, rail, relation, row, words},
    scraper::{Html, Selector},
    site_fixture::{Built, harbour, page, table, texts},
    std::fmt::Write,
};

const PREFIXES: &str =
    "@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix \
     prof: <http://www.w3.org/ns/dx/prof/> .
@prefix dct: <http://purl.org/dc/terms/> \
     .
";

/// Banking > Lending > Loan Approval, with a profile at every level and one
/// that two levels state.
const BANKING: &str =
    "
ekgid:banking a uc:UseCase ; rdfs:label \"Banking\" ;
  artgov:applicationProfile \
     h:catalog , h:privacy ;
  dct:conformsTo <https://www.iso.org/standard/20022> \
     .
ekgid:lending a uc:UseCase ; rdfs:label \"Lending\" ; uc:partOf ekgid:banking \
     ;
  artgov:applicationProfile h:credit , h:privacy .
ekgid:approval a uc:UseCase \
     ; rdfs:label \"Loan Approval\" ;
  uc:partOf ekgid:lending ;
  artgov:applicationProfile \
     h:decision ;
  dct:conformsTo h:decision-standard , h:catalog .
h:catalog a \
     prof:Profile ; rdfs:label \"Data Catalog Profile\" ;
  rdfs:comment \"Every \
     dataset has a title and an owner.\" ;
  prof:isProfileOf <https://www.w3.org/TR/vocab-dcat-3/> \
     , h:model .
h:model rdfs:label \"Data Model\" .
h:credit a prof:Profile ; rdfs:label \"Credit Data Profile\" .
h:privacy a prof:Profile ; rdfs:label \"Privacy Profile\" .
h:decision a prof:Profile ; rdfs:label \"Decision Profile\" .
h:decision-standard rdfs:label \"Decision Standard\" ;
  rdfs:comment \"How decisions are written down.\" .
";

async fn built(text: &str) -> Result<Built> {
    harbour(&[(
        "operations/banking/use-case.ttl",
        &format!("{PREFIXES}{text}"),
    )])
    .await
}

fn profiles(built: &Built, name: &str) -> Html {
    page(
        &built.site(),
        &format!("uc/use-case/{name}/-/profiles"),
    )
}

/// The profile of each row, and who states it.
fn stated(html: &Html) -> Vec<(String, String)> {
    all(html, "main tbody td:first-child .ga-note")
        .into_iter()
        .zip(all(html, "main tbody td:first-child"))
        .map(|(description, profile)| {
            let by = cell(html, &profile, "Stated by");
            let name = profile.strip_suffix(&description).unwrap().trim();
            (name.to_owned(), by)
        })
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(name, by)| ((*name).to_owned(), (*by).to_owned()))
        .collect()
}

/// The things of the row `name` of an overview.
fn issues(built: &Built) -> String {
    let html =
        std::fs::read_to_string(built.site().join("quality-issues.html"))
            .unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

#[tokio::test]
async fn a_profile_applies_to_every_use_case_beneath() -> Result<()> {
    let built = built(BANKING).await?;
    let approval = profiles(&built, "loan-approval");
    // Its own come first; one that two levels state is there once.
    assert_eq!(
        stated(&approval),
        pairs(&[
            ("Decision Profile", "Stated here"),
            ("Credit Data Profile", "Inherited from Lending"),
            ("Data Catalog Profile", "Inherited from Banking"),
            (
                "Privacy Profile",
                "Inherited from Banking, Lending"
            ),
        ])
    );
    assert_eq!(rail(&approval, "Profiles"), "4");
    assert_eq!(
        stated(&profiles(&built, "lending")),
        pairs(&[
            ("Credit Data Profile", "Stated here"),
            (
                "Privacy Profile",
                "Stated here · Inherited from Banking"
            ),
            ("Data Catalog Profile", "Inherited from Banking"),
        ])
    );
    let banking = profiles(&built, "banking");
    assert_eq!(rail(&banking, "Profiles"), "2");
    assert!(
        stated(&banking).iter().all(|(_, by)| by == "Stated here"),
        "a profile never applies to what is above"
    );
    // What the profile is, and the way to who states it.
    let catalog = row(&approval, "Data Catalog Profile");
    assert_eq!(
        catalog[0].1,
        "Data Catalog Profile Every dataset has a title and an owner."
    );
    assert_eq!(
        catalog[2],
        (
            "Profile of".to_owned(),
            "Data Model, vocab-dcat-3".to_owned()
        )
    );
    let links: Vec<String> = approval
        .select(&Selector::parse("main tbody tr:nth-child(3) a").unwrap())
        .filter_map(|link| link.value().attr("href").map(str::to_owned))
        .collect();
    assert_eq!(links[0], "https://harbour.example/id/catalog");
    assert!(links[1].ends_with("/banking/"), "{links:?}");
    assert_eq!(links[3], "https://www.w3.org/TR/vocab-dcat-3/");
    // The harbour has none of them.
    let harbour = page(&built.site(), "uc/area/berths");
    assert_eq!(rail(&harbour, "Profiles"), "0");
    assert!(relation(&harbour, "Follows").is_empty());
    Ok(())
}

#[tokio::test]
async fn the_overview_names_inherited_profiles_and_standards_apart()
-> Result<()> {
    let built = built(BANKING).await?;
    let approval = page(&built.site(), "uc/use-case/loan-approval");
    // In the order of the section: its own first.
    assert_eq!(relation(&approval, "Follows"), [
        "Decision Profile Stated here",
        "Credit Data Profile Inherited from Lending",
        "Data Catalog Profile Every dataset has a title and an owner. \
         Inherited from Banking",
        "Privacy Profile Inherited from Banking, Lending",
    ]);
    assert_eq!(relation(&approval, "Conforms to"), [
        "Data Catalog Profile Every dataset has a title and an owner.",
        "Decision Standard How decisions are written down.",
    ]);
    // Banking conforms to a standard, and Lending does not for that.
    let lending = page(&built.site(), "uc/use-case/lending");
    assert!(relation(&lending, "Conforms to").is_empty());
    let banking = profiles(&built, "banking");
    assert_eq!(texts(&banking, "main h3"), ["Conforms to"]);
    assert!(
        all(&banking, "main article li").contains(&"20022".to_owned()),
        "{:?}",
        all(&banking, "main article li")
    );
    assert!(texts(&profiles(&built, "lending"), "main h3").is_empty());
    Ok(())
}

#[tokio::test]
async fn a_standard_alone_is_no_profile() -> Result<()> {
    let built = built(
        "ekgid:pier a uc:UseCase ; rdfs:label \"Pier\" ;
  dct:conformsTo h:standard .
h:standard rdfs:label \"Pier Standard\" .
",
    )
    .await?;
    let pier = profiles(&built, "pier");
    assert_eq!(rail(&pier, "Profiles"), "0");
    let said = all(&pier, "main").join(" ");
    assert!(
        said.contains("No application profile applies"),
        "{said}"
    );
    assert!(said.contains("Pier Standard"), "{said}");
    Ok(())
}

#[tokio::test]
async fn untidy_trees_keep_every_profile() -> Result<()> {
    let built = built(
        "h:p1 a prof:Profile ; rdfs:label \"First\" .
h:p2 a prof:Profile ; rdfs:label \
         \"Second\" .
ekgid:ebb a uc:UseCase ; rdfs:label \"Ebb\" ; uc:partOf ekgid:flow \
         ;
  artgov:applicationProfile h:p1 .
ekgid:flow a uc:UseCase ; rdfs:label \
         \"Flow\" ; uc:partOf ekgid:ebb ;
  artgov:applicationProfile h:p2 .
ekgid:pool \
         a uc:UseCase ; rdfs:label \"Pool\" ; uc:partOf ekgid:flow .

ekgid:north \
         a uc:UseCase ; rdfs:label \"North\" ;
  artgov:applicationProfile h:p1 \
         .
ekgid:south a uc:UseCase ; rdfs:label \"South\" ;
  artgov:applicationProfile \
         h:p1 , h:p2 .
ekgid:both a uc:UseCase ; rdfs:label \"Both\" ; uc:partOf \
         ekgid:north , ekgid:south .

ekgid:orphan a uc:UseCase ; rdfs:label \"Orphan\" \
         ;
  uc:partOf <https://elsewhere.example/nowhere> ;
  artgov:applicationProfile \
         <https://elsewhere.example/some-profile> ,
    [ a prof:Profile ; rdfs:label \"Without an IRI\" ] .
ekgid:grandchild a uc:UseCase ; rdfs:label \"Grandchild\" ; uc:partOf \
         ekgid:orphan .
",
    )
    .await?;
    // In a cycle, each use case is beneath the other.
    assert_eq!(
        stated(&profiles(&built, "ebb")),
        pairs(&[("First", "Stated here"), ("Second", "Inherited from Flow"),])
    );
    assert_eq!(
        stated(&profiles(&built, "pool")),
        pairs(&[
            ("First", "Inherited from Ebb"),
            ("Second", "Inherited from Flow"),
        ])
    );
    // Both parents count, also the one that the tree does not show.
    assert_eq!(
        stated(&profiles(&built, "both")),
        pairs(&[
            ("First", "Inherited from North, South"),
            ("Second", "Inherited from South"),
        ])
    );
    let grandchild = profiles(&built, "grandchild");
    assert_eq!(
        stated(&grandchild),
        pairs(&[
            ("some profile", "Inherited from Orphan"),
            ("Without an IRI", "Inherited from Orphan"),
        ])
    );
    // A blank node has no address to lead to.
    assert!(
        !grandchild
            .select(&Selector::parse("main a").unwrap())
            .any(|link| words(link) == "Without an IRI")
    );
    let issues = issues(&built);
    assert!(
        issues.contains(
            "1 use case has the application profile \
             https://elsewhere.example/some-profile, which no collected file \
             describes"
        ),
        "{issues}"
    );
    Ok(())
}

/// A tree of 400 levels with a profile at each, and 800 use cases beneath
/// one that has 20.
#[tokio::test]
async fn deep_and_wide_trees_have_their_pages() -> Result<()> {
    let mut text = String::new();
    for level in 0..400 {
        writeln!(
            text,
            "ekgid:d{level} a uc:UseCase ; rdfs:label \"Deep {level}\" ;
  artgov:applicationProfile h:dp{level} .
h:dp{level} a prof:Profile ; rdfs:label \"Deep Profile {level:03}\" ."
        )?;
        if level > 0 {
            writeln!(
                text,
                "ekgid:d{level} uc:partOf ekgid:d{} .",
                level - 1
            )?;
        }
    }
    text.push_str("ekgid:wide a uc:UseCase ; rdfs:label \"Wide\" .\n");
    for profile in 0..20 {
        writeln!(
            text,
            "ekgid:wide artgov:applicationProfile h:wp{profile} .
h:wp{profile} a prof:Profile ; rdfs:label \"Wide Profile {profile:02}\" ."
        )?;
    }
    for child in 0..800 {
        writeln!(
            text,
            "ekgid:w{child} a uc:UseCase ; rdfs:label \"Part {child}\" ;
  uc:partOf ekgid:wide ."
        )?;
    }
    let built = built(&text).await?;
    let deepest = profiles(&built, "deep-399");
    // The count is of all, however many the page has room for.
    assert_eq!(rail(&deepest, "Profiles"), "400");
    // Its own and 83 others. The two lists of each of the 800 have one link,
    // and those of the overviews in the deep tree 1,195 together. That leaves
    // 29,973 of 32,768 links: enough for 83 in each longer list, not for 84.
    assert_eq!(table(&deepest).len(), 84);
    let said = all(&deepest, "main article").join(" ");
    assert!(
        said.contains("Not listed here: 316 that it inherits."),
        "{said}"
    );
    let part = profiles(&built, "part-799");
    assert_eq!(rail(&part, "Profiles"), "20");
    assert_eq!(
        cell(&part, "Wide Profile 07", "Stated by"),
        "Inherited from Wide"
    );
    Ok(())
}
