//! Each thing that RDF files describe has a page of its own, with what all
//! files state about it. The page of a file leads there, and so does every
//! IRI of the thing.
use {
    crate::site_fixture,
    anyhow::Result,
    scraper::{Html, Selector},
    site_fixture::{Built, build_prepared, overview, page, texts},
};

const PREFIXES: &str = r#"
@prefix h: <https://harbour.example/id/> .
@prefix v: <https://harbour.example/v#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ga: <https://ekgf.org/ontology/grapharch#> .
"#;

const VOCABULARY: &str = r#"
v:Tug a rdfs:Class ; rdfs:label "Tug" ; rdfs:comment "Pulls." ;
    rdfs:subClassOf v:Ship .
v:Ship a rdfs:Class ; rdfs:label "Ship" ; rdfs:comment "Floats." ;
    rdfs:subClassOf [ a owl:Restriction ; owl:onProperty v:flag ;
        owl:someValuesFrom v:Flag ] .
"#;

const NORTH: &str = r#"
h:NorthQuay a v:Berth ; rdfs:label "North quay" ;
    rdfs:comment "The long one." ; v:length 220 .
h:OldQuay a v:Berth ; rdfs:label "Old quay" ; rdfs:comment "Closed." .
h:Anna a v:Tug, v:Ship ; rdfs:label "Anna" ; rdfs:comment "A tug." ;
    v:moored h:NorthQuay ; v:log [ v:at h:OldQuay ] .
<https://harbour.example/yard/Anna> a v:Tug ; rdfs:label "Anna" ;
    rdfs:comment "Another tug." .
"#;

const SOUTH: &str = r#"
h:NorthQuay a v:Berth ; v:depth 12 .
h:Kade1 a v:Berth ; owl:sameAs h:NorthQuay .
h:Kade2 a v:Berth ; owl:sameAs h:Kade1 ; rdfs:label "Kade 2" .
h:Bo a v:Skipper ; rdfs:label "Bo" ; rdfs:comment "Steers." ;
    v:likes h:Kade1 ; v:holds <urn:uuid:5d1e8b30-0001-4f2a-8c11-9a8b7c6d5e01> .
<urn:uuid:5d1e8b30-0001-4f2a-8c11-9a8b7c6d5e01> a v:Permit ;
    v:slug "night-permit" ; v:issuedTo h:HarbourMaster .
h:HarbourMaster a v:Office ; v:near h:NorthQuay .
"#;

/// Two files about one harbour, their vocabulary, and what a person wrote.
const FILES: [(&str, &str); 5] = [
    ("index.md", "# Harbour\n\nQuiet water.\n"),
    (
        "berth/old-quay.md",
        "# A guide to the old quay\n\nMind the step.\n",
    ),
    ("vocabulary.ttl", VOCABULARY),
    ("north.ttl", NORTH),
    ("south.ttl", SOUTH),
];

/// Build [`FILES`] with `statements` of the project.
async fn harbour(statements: &str) -> Result<Built> {
    let root = tempfile::tempdir()?;
    let source = root.path().join("source");
    let project = format!(
        "[] a ga:Project ; {statements} ga:disableRenderer ga:TypstRenderer \
         .\n"
    );
    for (path, text) in FILES
        .into_iter()
        .chain([(".grapharch/grapharch.ttl", project.as_str())])
    {
        let prefixes = if path.ends_with(".ttl") { PREFIXES } else { "" };
        let path = source.join(path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, format!("{prefixes}{text}"))?;
    }
    build_prepared(root, source).await
}

/// The addresses that the links in the text of the page at `route` with
/// the text `name` lead to, from the root of the website.
fn leads(html: &Html, route: &str, name: &str) -> Vec<String> {
    let base = url::Url::parse("https://site.example/").unwrap();
    let base = base.join(&format!("{route}/")).unwrap();
    html.select(&Selector::parse("main a[href]").unwrap())
        .filter(|link| link.text().collect::<String>().trim() == name)
        .map(|link| {
            let mut to = base.join(link.value().attr("href").unwrap()).unwrap();
            to.set_fragment(None);
            to.path().trim_matches('/').to_owned()
        })
        .collect()
}

/// The address of the image that social media show for a page.
fn preview(html: &Html) -> String {
    let image = Selector::parse("meta[property='og:image']").unwrap();
    let image = html.select(&image).next().expect("the page has a preview");
    image.value().attr("content").unwrap().to_owned()
}

#[tokio::test]
async fn a_thing_has_one_page_with_what_all_files_state() -> Result<()> {
    let built = harbour("").await?;
    let site = built.site();
    let quay = page(&site, "berth/north-quay");
    assert_eq!(texts(&quay, "main h1"), ["North quay"]);
    let text = texts(&quay, "main").join(" ");
    for stated in ["The long one.", "220", "12", "north.ttl", "south.ttl"] {
        assert!(text.contains(stated), "{stated}: {text}");
    }
    // What refers to it, by any of its names.
    assert!(text.contains("Referred to by"), "{text}");
    assert!(
        leads(&quay, "berth/north-quay", "Bo")
            .contains(&"skipper/bo".to_owned())
    );
    assert_eq!(leads(&quay, "berth/north-quay", "north.ttl"), [
        "data/datasets/north.ttl"
    ]);
    // A name that states nothing is listed; one that does keeps its facts.
    assert!(text.contains("https://harbour.example/id/Kade1"));
    assert!(text.contains("Kade 2"));
    assert!(!site.join("berth/kade1/index.html").exists());
    for name in ["NorthQuay", "Kade1", "Kade2"] {
        let moved = std::fs::read_to_string(site.join(format!(
            "iri/harbour.example_id_{name}/index.html"
        )))?;
        assert!(
            moved.contains("berth/north-quay/"),
            "{name}: {moved}"
        );
    }
    // Links in other pages lead there, also through a blank node.
    let old = built.site().join("berth");
    let old = std::fs::read_dir(old)?
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .find(|name| name.starts_with("old-quay-"))
        .expect("the thing gives way to the page a person wrote");
    let old = page(&site, &format!("berth/{old}"));
    assert_eq!(texts(&old, "main h1"), ["Old quay"]);
    assert!(texts(&old, "main").join(" ").contains("Anna"));
    assert_eq!(
        texts(&page(&site, "berth/old-quay"), "main h1"),
        ["A guide to the old quay"]
    );
    Ok(())
}

#[tokio::test]
async fn files_classes_and_names_list_their_things() -> Result<()> {
    let built =
        harbour("ga:publicationUrl <https://quiet.example/harbour/> ;").await?;
    let site = built.site();
    let things = overview(&page(&site, "data"))
        .into_iter()
        .find(|row| row.0 == "Things")
        .expect("the Data chapter has things");
    assert_eq!(things.1, "7");
    let index = page(&site, "data/things");
    assert_eq!(leads(&index, "data/things", "v:Berth"), ["berth"]);
    assert_eq!(leads(&index, "data/things", "Tug"), ["tug"]);
    assert!(
        leads(&index, "data/things", "Ship").is_empty(),
        "a tug is listed as the narrowest class it is"
    );
    // The page of a file lists what it describes, by class.
    let north = page(&site, "data/datasets/north.ttl");
    assert!(
        texts(&north, "main h2").contains(&"4 instances".to_owned()),
        "{:?}",
        texts(&north, "main h2")
    );
    assert_eq!(
        leads(&north, "data/datasets/north.ttl", "North quay"),
        ["berth/north-quay"]
    );
    assert!(!texts(&north, "main").join(" ").contains("The long one."));
    let south = page(&site, "data/datasets/south.ttl");
    assert_eq!(
        leads(&south, "data/datasets/south.ttl", "North quay"),
        ["berth/north-quay"]
    );
    // The links of files have a record; those of things repeat the files.
    let records = std::fs::read_to_string(site.join("references.nq"))?;
    let records_of =
        |page: &str| records.contains(&format!("#referenceSource> \"{page}\""));
    assert!(records_of("north.ttl"));
    for page in ["berth/index.md", "berth/north-quay/index.md"] {
        assert!(!records_of(page), "{page}");
    }
    // Two tugs are called Anna: their plain address tells them apart.
    let annas = page(&site, "tug/anna");
    let lead = leads(&annas, "tug/anna", "Anna");
    assert_eq!(lead.len(), 2, "{lead:?}");
    for route in lead {
        assert!(route.starts_with("tug/anna-"), "{route}");
        let anna = page(&site, &route);
        assert_eq!(texts(&anna, "main h1"), ["Anna"]);
        // What holds for each ship is on the page of the class.
        let text = texts(&anna, "main").join(" ");
        assert!(!text.contains("someValuesFrom"), "{text}");
        // Its class has its name, and leads to where it is documented.
        let class = leads(&anna, &route, "Tug");
        assert!(
            class.iter().any(|to| to.starts_with("data/")),
            "{class:?}"
        );
        assert!(leads(&anna, &route, "v:Tug").is_empty());
        // Its preview is that of its class: one image for all tugs.
        assert_eq!(preview(&anna), preview(&page(&site, "tug")));
    }
    Ok(())
}

#[tokio::test]
async fn a_thing_without_a_label_is_named_everywhere() -> Result<()> {
    let built = harbour("").await?;
    let site = built.site();
    // An identifier names it, or else the last part of its IRI.
    let permit = page(&site, "permit/night-permit");
    assert_eq!(texts(&permit, "main h1"), ["night-permit"]);
    let office = page(&site, "office/harbour-master");
    assert_eq!(texts(&office, "main h1"), ["Harbour Master"]);
    // Links have the same names, and the label of what has one.
    assert_eq!(
        leads(&permit, "permit/night-permit", "Harbour Master"),
        ["office/harbour-master"]
    );
    assert_eq!(
        leads(&office, "office/harbour-master", "North quay"),
        ["berth/north-quay"]
    );
    let bo = page(&site, "skipper/bo");
    assert_eq!(leads(&bo, "skipper/bo", "night-permit"), [
        "permit/night-permit"
    ]);
    // One issue for the class, and none for a thing that has only a UUID.
    let mut reports = String::new();
    for entry in std::fs::read_dir(&site)? {
        let path = entry?.path();
        if path.file_name().is_some_and(|name| {
            name.to_string_lossy().starts_with("quality-issues")
        }) {
            reports.push_str(&std::fs::read_to_string(path)?);
        }
    }
    assert!(
        reports.contains("1 thing of the class"),
        "{reports}"
    );
    assert!(reports.contains("https://harbour.example/v#Office"));
    assert!(!reports.contains("https://harbour.example/v#Permit"));
    Ok(())
}

#[tokio::test]
async fn an_author_leaves_out_all_things_a_class_or_one() -> Result<()> {
    let all = harbour("ga:omitOutput ga:ThingPages ;").await?;
    assert!(!all.site().join("data/things").exists());
    assert!(!all.site().join("berth/north-quay").exists());
    let north = page(&all.site(), "data/datasets/north.ttl");
    assert!(texts(&north, "main").join(" ").contains("The long one."));

    // A class stands for the classes beneath it.
    let some = harbour("ga:omitOutput v:Ship, h:Kade1 ;").await?;
    let site = some.site();
    assert!(!site.join("tug").exists());
    assert!(!site.join("berth/north-quay").exists());
    assert!(site.join("skipper/bo/index.html").exists());
    let north = page(&site, "data/datasets/north.ttl");
    let text = texts(&north, "main").join(" ");
    assert!(text.contains("A tug.") && text.contains("The long one."));
    Ok(())
}
