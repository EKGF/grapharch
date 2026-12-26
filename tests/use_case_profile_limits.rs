//! The application profiles of a use case when there are many of them, when
//! they are stated in an unusual way, or when the website has little room.
#[path = "support/page_words.rs"]
mod page_words;
#[path = "support/site_fixture.rs"]
mod site_fixture;

use {
    anyhow::Result,
    page_words::{all, cell, rail, relation, words},
    scraper::{Html, Selector},
    site_fixture::{Built, harbour, page, table, texts},
    std::{collections::BTreeSet, fmt::Write},
};

const PREFIXES: &str =
    "@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
@prefix \
     prof: <http://www.w3.org/ns/dx/prof/> .
@prefix dct: <http://purl.org/dc/terms/> \
     .
";

async fn built(text: &str) -> Result<Built> {
    harbour(&[(
        "operations/banking/use-case.ttl",
        &format!("{PREFIXES}{text}"),
    )])
    .await
}

/// A use case with `profiles`, beneath `parent`.
fn case(
    name: &str,
    parent: Option<&str>,
    profiles: impl IntoIterator<Item = usize>,
) -> String {
    let mut text = format!("h:{name} a uc:UseCase ; rdfs:label \"{name}\" .\n");
    if let Some(parent) = parent {
        writeln!(text, "h:{name} uc:partOf h:{parent} .").unwrap();
    }
    for profile in profiles {
        writeln!(
            text,
            "h:{name} artgov:applicationProfile h:p{profile} ."
        )
        .unwrap();
    }
    text
}

fn described(profiles: usize) -> String {
    (0..profiles).fold(String::new(), |mut text, profile| {
        writeln!(
            text,
            "h:p{profile} a prof:Profile ; rdfs:label \"Profile \
             {profile:04}\" ."
        )
        .unwrap();
        text
    })
}

fn profiles(built: &Built, name: &str) -> Html {
    page(
        &built.site(),
        &format!("uc/use-case/{name}/-/profiles"),
    )
}

fn said(html: &Html) -> String { all(html, "main article").join(" ") }

fn hrefs(html: &Html, selector: &str) -> Vec<String> {
    html.select(&Selector::parse(selector).unwrap())
        .filter_map(|link| link.value().attr("href").map(str::to_owned))
        .collect()
}

fn issues(built: &Built) -> String {
    let html =
        std::fs::read_to_string(built.site().join("quality-issues.html"))
            .unwrap();
    texts(&Html::parse_document(&html), "body").join(" ")
}

#[tokio::test]
async fn a_page_lists_at_most_500_inherited_profiles() -> Result<()> {
    let built = built(
        &[
            described(600),
            case("top", None, 0..600),
            case("mid", Some("top"), [599]),
            case("low", Some("mid"), []),
        ]
        .concat(),
    )
    .await?;
    assert_eq!(table(&profiles(&built, "top")).len(), 600);
    let mid = profiles(&built, "mid");
    assert_eq!(rail(&mid, "Profiles"), "600");
    assert_eq!(table(&mid).len(), 501);
    assert!(table(&mid)[0].0[0].starts_with("Profile 0599"));
    assert!(said(&mid).contains(
        "Not listed here: 99 that it inherits. The use cases above state them."
    ));
    // An overview has the first four of them, its own before the others.
    let overview = page(&built.site(), "uc/use-case/mid");
    assert_eq!(relation(&overview, "Follows"), [
        "Profile 0599 Stated here · Inherited from top",
        "Profile 0000 Inherited from top",
        "Profile 0001 Inherited from top",
        "Profile 0002 Inherited from top",
        "All 600",
    ]);
    let low = profiles(&built, "low");
    assert_eq!(rail(&low, "Profiles"), "600");
    assert_eq!(table(&low).len(), 500);
    assert!(said(&low).contains("Not listed here: 100 that it inherits."));
    Ok(())
}

#[tokio::test]
async fn own_profiles_beyond_the_page_are_not_said_to_be_elsewhere()
-> Result<()> {
    let built = built(
        &[
            described(3000),
            case("top", None, 0..3000),
            case("low", Some("top"), []),
        ]
        .concat(),
    )
    .await?;
    let top = profiles(&built, "top");
    let shown = table(&top).len();
    assert!((1000..3000).contains(&shown), "{shown}");
    let said = said(&top);
    assert!(
        said.contains(&format!(
            "{} that this use case states itself are not listed: this page \
             has no room for them.",
            3000 - shown
        )),
        "{shown}: {said}"
    );
    assert!(!said.contains("The use cases above"));
    Ok(())
}

/// The links of all lists together have a limit. Beyond it a page names the
/// use cases without a link, lists all profiles that the use case states, and
/// three that it inherits.
#[tokio::test]
async fn the_links_to_the_use_cases_above_have_a_limit() -> Result<()> {
    let mut text = described(60);
    for level in 0..240_usize {
        let above = level.checked_sub(1).map(|above| format!("c{above}"));
        text.push_str(&case(&format!("c{level}"), above.as_deref(), [
            level % 60,
        ]));
    }
    for leaf in 0..1000 {
        text.push_str(&case(&format!("own{leaf}"), Some("c239"), 0..20));
    }
    let built = built(&text).await?;
    let mut links = 0;
    let anchor = Selector::parse("main tbody td:nth-child(2) a").unwrap();
    let follows = Selector::parse(".ga-relations a").unwrap();
    for name in (0..240)
        .map(|level| format!("c{level}"))
        .chain((0..1000).map(|leaf| format!("own{leaf}")))
    {
        for (html, links_of) in [
            (profiles(&built, &name), &anchor),
            (
                page(&built.site(), &format!("uc/use-case/{name}")),
                &follows,
            ),
        ] {
            links += html
                .select(links_of)
                .filter(|link| {
                    link.value()
                        .attr("href")
                        .is_some_and(|href| href.contains("/c"))
                })
                .filter_map(|link| link.value().attr("href"))
                .collect::<BTreeSet<_>>()
                .len();
        }
    }
    // An overview also has a link to the parent, which is no such link.
    assert!(links <= 32_768 + 1240, "{links}");
    let leaf = profiles(&built, "own999");
    assert_eq!(rail(&leaf, "Profiles"), "60");
    let rows = table(&leaf);
    assert_eq!(rows.len(), 23, "20 of its own and three others");
    assert!(
        rows[..20]
            .iter()
            .all(|row| row.0[1].starts_with("Stated here · Inherited from c"))
    );
    assert_eq!(
        cell(&leaf, "Profile 0021 No description", "Stated by"),
        "Inherited from c141, c201, c21, c81"
    );
    assert!(said(&leaf).contains("Not listed here: 37 that it inherits."));
    Ok(())
}

/// Every page is short after those before it said a lot, and its parts share
/// one page. No link leads to a part that was left out.
#[tokio::test]
async fn a_link_never_leads_to_a_part_that_was_left_out() -> Result<()> {
    // Long addresses fill the pages, and not the search index.
    let address = "a".repeat(1000);
    let mut text = format!("@prefix long: <https://x.example/{address}/> .\n");
    let mut stated = Vec::new();
    for profile in 0..25 {
        // The first are short, so that the overview has its link to all.
        let prefix = if profile < 5 { "h" } else { "long" };
        writeln!(
            text,
            "{prefix}:p{profile} a prof:Profile ; rdfs:label \"Profile \
             {profile:02}\" ."
        )?;
        stated.push(format!("{prefix}:p{profile}"));
    }
    let stated = stated.join(" , ");
    for number in 0..2300_usize {
        text.push_str(&case(
            &format!("l{number}"),
            number.checked_sub(1).map(|_| "l0"),
            [],
        ));
        writeln!(
            text,
            "h:l{number} artgov:applicationProfile {stated} ; rdfs:comment \
             \"{}\" .",
            // Each has another length, so that pages end everywhere.
            "A tide. ".repeat(number % 500 + 1).trim_end()
        )?;
    }
    // The build is strict: a link that leads nowhere stops it.
    let built = built(&text).await?;
    let mut cut = 0;
    for name in (0..2300).map(|number| format!("l{number}")) {
        let html = page(&built.site(), &format!("uc/use-case/{name}"));
        let ids: BTreeSet<&str> = html
            .select(&Selector::parse("[id]").unwrap())
            .filter_map(|node| node.value().attr("id"))
            .collect();
        for href in hrefs(&html, "main a, nav a") {
            if let Some(id) = href.strip_prefix('#') {
                assert!(ids.contains(id), "{name}: {href}");
            }
        }
        if said(&html).contains("This page has no room for this part.") {
            cut += 1;
            let headings = texts(&html, "main h2");
            for part in ["Profiles", "Dependencies", "Quality"] {
                assert!(
                    headings.iter().any(|heading| heading == part),
                    "{name}: {headings:?}"
                );
            }
        }
    }
    assert!(cut > 0, "the example is too small to cut a page");
    Ok(())
}

#[tokio::test]
async fn unusual_statements_are_shown_or_reported() -> Result<()> {
    let built = built(
        &[
            described(3),
            case("used", None, [0]),
            "h:reused a uc:UseCase ; rdfs:label \"Reused\" ; uc:usedIn h:used .
h:beneath a uc:UseCase ; rdfs:label \"Beneath\" ; uc:partOf h:ghost .
h:ghost artgov:applicationProfile h:p1 ; uc:partOf h:used .
h:texts a uc:UseCase ; rdfs:label \"Texts\" ;
  artgov:applicationProfile \"Our | profile\" ,
    <https://x.example/a?x=1&copy;=2&y=(z> ;
  dct:conformsTo \"Our standard\" .
"
            .to_owned(),
        ]
        .concat(),
    )
    .await?;
    // Only being a part passes a profile on.
    let reused = page(&built.site(), "uc/use-case/reused");
    assert_eq!(rail(&reused, "Profiles"), "0");
    // What no file defines as a use case has a profile and a parent.
    let beneath = profiles(&built, "beneath");
    assert_eq!(rail(&beneath, "Profiles"), "2");
    assert_eq!(
        cell(
            &beneath,
            "Profile 0001 No description",
            "Stated by"
        ),
        "Inherited from ghost"
    );
    assert_eq!(
        cell(
            &beneath,
            "Profile 0000 No description",
            "Stated by"
        ),
        "Inherited from used"
    );
    // An address is what the file says, with every character of it.
    let given = profiles(&built, "texts");
    assert_eq!(rail(&given, "Profiles"), "1");
    assert_eq!(hrefs(&given, "main tbody a"), [
        "https://x.example/a?x=1&copy;=2&y=(z"
    ]);
    // A text is no profile and no standard.
    assert!(!said(&given).contains("Our"));
    let issues = issues(&built);
    for expected in [
        "1 use case has the application profile \"Our | profile\" as a text",
        "1 use case has the standard \"Our standard\" as a text",
    ] {
        assert!(issues.contains(expected), "{issues}");
    }
    let anchor = Selector::parse("main h1").unwrap();
    assert_eq!(
        given.select(&anchor).map(words).collect::<Vec<_>>(),
        ["Texts"]
    );
    Ok(())
}
