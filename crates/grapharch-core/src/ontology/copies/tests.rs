use {
    super::is_copy,
    crate::ontology::{FILES, IRI},
    anyhow::Result,
};

const PREFIXES: &str = "@prefix ga: <https://ekgf.org/ontology/grapharch#> .\n\
     @prefix own: <https://ekgf.org/ontology/grapharch#> .\n\
     @prefix dct: <http://purl.org/dc/terms/> .\n\
     @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
     @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
     @prefix ex: <https://harbour.example/ns#> .\n";

async fn copy(name: &str, text: &str) -> Result<bool> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join(name);
    std::fs::write(&path, text)?;
    is_copy(&path).await
}

async fn turtle(statements: &str) -> Result<bool> {
    copy("file.ttl", &format!("{PREFIXES}{statements}")).await
}

#[tokio::test]
async fn every_file_in_the_program_is_recognised() -> Result<()> {
    for file in FILES {
        let text = file.text();
        assert!(copy("a.ttl", text).await?, "{}", file.name());
        // A copy from before the files said what they are part of.
        let older: String = text
            .lines()
            .filter(|line| !(line.contains("isPartOf") && line.contains(IRI)))
            .map(|line| format!("{line}\n"))
            .collect();
        assert!(
            copy("a.ttl", &older).await?,
            "an older {}",
            file.name()
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_copy_is_recognised_in_every_format() -> Result<()> {
    let ontology = "http://www.w3.org/2002/07/owl#Ontology";
    let rdf_type = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    for (name, text) in [
        (
            "a.nt",
            format!("<{IRI}> <{rdf_type}> <{ontology}> .\n"),
        ),
        (
            "a.nq",
            format!("<{IRI}> <{rdf_type}> <{ontology}> <urn:g> .\n"),
        ),
        (
            "a.trig",
            format!("GRAPH <urn:g> {{ <{IRI}> a <{ontology}> }}\n"),
        ),
        (
            "a.jsonld",
            format!(
                "{{\"@context\": {{}}, \"@id\": \"{IRI}\", \"@type\": \
                 \"{ontology}\"}}"
            ),
        ),
        (
            "a.rdf",
            format!(
                "<?xml version=\"1.0\"?><rdf:RDF \
                 xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\" \
                 xmlns:owl=\"http://www.w3.org/2002/07/owl#\"><owl:Ontology \
                 rdf:about=\"{IRI}\"/></rdf:RDF>"
            ),
        ),
        ("a.ofn", format!("Ontology(<{IRI}>\n)\n")),
        ("a.omn", format!("Ontology: <{IRI}>\n")),
    ] {
        assert!(copy(name, &text).await?, "{name}");
        let other = text.replace(IRI, "https://ekgf.org/ontology/harbour");
        assert!(!copy(name, &other).await?, "another {name}");
    }
    Ok(())
}

#[tokio::test]
async fn an_older_copy_may_describe_terms_that_are_gone() -> Result<()> {
    assert!(
        turtle(
            "ga:Project rdfs:label \"Project\" .\nown:Retired a owl:Class ; \
             rdfs:isDefinedBy <https://ekgf.org/ontology/grapharch> ."
        )
        .await?
    );
    Ok(())
}

#[tokio::test]
async fn files_that_use_or_extend_the_terms_are_not_copies() -> Result<()> {
    for statements in [
        // A project, and an ontology of its own that builds on GraphArch's.
        "ex:site a ga:Project ; dct:title \"Harbour\" .",
        "ex: a owl:Ontology ; owl:imports \
         <https://ekgf.org/ontology/grapharch> .\nex:Berth rdfs:subClassOf \
         ga:Project ; rdfs:isDefinedBy ex: .",
        "ex: a owl:Ontology ; dct:isPartOf \
         <https://ekgf.org/ontology/grapharch> .",
        // One statement about GraphArch's own terms beside others.
        "ga:Project rdfs:label \"Mine\" .\nex:Berth a owl:Class .",
        // An invented term is reported, so the file is read.
        "own:Invented a owl:Class .",
        "ga:Project rdfs:label \"Mine\" .\nown:Invented a owl:Class .",
        // Nothing with a name.
        "",
        "# https://ekgf.org/ontology/grapharch\n",
        "[] a ga:Project .",
        // Only names that GraphArch's files describe for others.
        "dct:title rdfs:label \"Title\" .",
    ] {
        assert!(!turtle(statements).await?, "{statements}");
    }
    Ok(())
}

#[tokio::test]
async fn an_unreadable_file_is_a_copy_only_when_it_says_so() -> Result<()> {
    assert!(
        turtle("<https://ekgf.org/ontology/grapharch> a owl:Ontology .\n<")
            .await?
    );
    assert!(!turtle("ga:Project rdfs:label \"Project\" .\n<").await?);
    assert!(!copy("notes.md", "https://ekgf.org/ontology/grapharch").await?);
    Ok(())
}
