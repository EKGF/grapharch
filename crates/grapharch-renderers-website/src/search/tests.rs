use {
    super::index::{FILE, Index, Record},
    anyhow::{Context, Result},
    async_fs_io::TempDir,
    grapharch_core::publication_capacity::PublicationCapacity,
    std::process::Stdio,
    tokio::io::AsyncWriteExt,
};

/// The pages of a harbour: `(title, text)`. The words have capitals, other
/// scripts, marks that JSON escapes, and parts in common.
const PAGES: [(&str, &str); 7] = [
    (
        "Berths",
        "Berth 12 is a deep-water berth.\nUnberthed ships wait.",
    ),
    (
        "Harbour",
        "The harbourmaster's \"berth\" list, C:\\quay\\north",
    ),
    (
        "Straße 東京",
        "ΟΔΟΣ Straße STRASSE İzmir 東京港 naïve",
    ),
    ("Tide table", ""),
    ("Berths again", "berth berth BERTH aberth"),
    (
        "Tide",
        "https://harbour.example/id#berth-12 <b>&amp;</b>",
    ),
    (
        "Rope",
        "\u{feff}rope \u{2028} rope\u{a0}rope  rope",
    ),
];

/// The folder with the index of `copies` times the pages, whose text may
/// have `text` bytes without an index of words.
async fn index(copies: usize, text: usize) -> Result<(TempDir, Vec<String>)> {
    let stage = TempDir::create(std::env::temp_dir()).await?;
    let mut index = Index::new(stage.path(), &PublicationCapacity {
        search_text_bytes: text,
        ..PublicationCapacity::default()
    });
    for copy in 0..copies {
        for (number, (title, text)) in PAGES.iter().enumerate() {
            index
                .record(Record {
                    title: (*title).to_owned(),
                    route: format!("page-{copy}-{number}/"),
                    text:  format!("{text} copy{copy}"),
                    names: None,
                })
                .await?;
        }
    }
    let mut files = Vec::new();
    let issues = index.finish(&mut files).await?;
    assert!(issues.is_empty(), "{issues:?}");
    Ok((stage, files))
}

/// Both forms of the index find the same pages for the same words, and for
/// every part of a word, as the script of the search dialog reads them.
#[tokio::test]
async fn an_index_of_words_finds_what_an_index_of_texts_finds() -> Result<()> {
    let (texts, files) = index(6, usize::MAX).await?;
    assert_eq!(files, [FILE]);
    let (words, files) = index(6, 0).await?;
    assert_eq!(files, [FILE, "grapharch-parts/search-0.json"]);
    let mut node = match tokio::process::Command::new("node")
        .arg("-")
        .args([texts.path(), words.path()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(node) => node,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound &&
                std::env::var_os("CI").is_none() =>
        {
            eprintln!("not compared: this test needs node");
            return Ok(());
        },
        Err(error) => return Err(error).context("this test needs node"),
    };
    let script = concat!(
        include_str!("../search_index.js"),
        include_str!("compare_indexes.cjs")
    );
    node.stdin
        .take()
        .context("node reads the script")?
        .write_all(script.as_bytes())
        .await?;
    let output = node.wait_with_output().await?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[tokio::test]
async fn the_texts_of_a_large_website_are_in_several_files() -> Result<()> {
    // Each round of pages has 200 bytes at least.
    let (stage, files) = index(3_000, 0).await?;
    assert!(files.len() > 2, "{files:?}");
    let text = async_fs_io::read_string_bounded(
        stage.path().join(files.last().unwrap()),
        1 << 20,
    )
    .await?;
    assert!(text.contains("copy2999"));
    Ok(())
}

/// The index of three quays and `ships` ships, in which `capacity` bytes fit,
/// and the codes and texts of its issues.
async fn fleet(
    ships: usize,
    capacity: usize,
) -> Result<(String, Vec<(String, String)>)> {
    let stage = TempDir::create(std::env::temp_dir()).await?;
    let mut index = Index::new(stage.path(), &PublicationCapacity {
        search_bytes: capacity,
        search_text_bytes: 0,
        ..PublicationCapacity::default()
    });
    for quay in 0..3 {
        index
            .record(Record {
                title: format!("Quay {quay}"),
                route: format!("quay-{quay}/"),
                text:  format!("deep{quay} water{quay}"),
                names: None,
            })
            .await?;
    }
    for ship in 0..ships {
        index
            .record(Record {
                title: format!("Ship {ship}"),
                route: format!("ship/s{ship}/"),
                text:  format!("cargo{ship}{}", "x".repeat(200)),
                names: Some(format!("Vessel urn:ship:s{ship}")),
            })
            .await?;
    }
    let issues = index
        .finish(&mut Vec::new())
        .await?
        .into_iter()
        .map(|issue| (issue.code, issue.message))
        .collect();
    let text =
        async_fs_io::read_string_bounded(stage.path().join(FILE), 1 << 20)
            .await?;
    assert!(
        text.len() <= capacity,
        "{} > {capacity}",
        text.len()
    );
    Ok((text, issues))
}

#[tokio::test]
async fn texts_about_things_give_room_first() -> Result<()> {
    let (index, issues) = fleet(5, 4096).await?;
    assert!(issues.is_empty() && index.contains("cargo4"));
    // The texts do not fit, but what names each ship does; or only its title.
    for (ships, named) in [(18, false), (30, true)] {
        let (index, issues) = fleet(ships, 4096).await?;
        let [(code, message)] = &issues[..] else {
            anyhow::bail!("one issue: {issues:?}")
        };
        assert_eq!(code, "search-things-over-budget");
        assert_eq!(
            message.contains("by name only"),
            named,
            "{message}"
        );
        assert!(index.contains("deep2") && index.contains("water2"));
        assert!(!index.contains(&format!("cargo{}", ships - 1)));
        assert!(index.contains(&format!("\"Ship {}\"", ships - 1)));
        assert_eq!(
            index.contains(&format!("urn:ship:s{}", ships - 1)),
            !named
        );
    }
    Ok(())
}

#[test]
fn table_subject_metadata_is_searchable_without_json_syntax()
-> anyhow::Result<()> {
    let subject = grapharch_core::table_subject::Subject::new(
        "ex:Party".into(),
        "https://example.org/Party".into(),
    )?;
    let source = format!(
        "{}| RDF predicate | Value |\n| --- | --- |\n| rdfs:label | Party |\n",
        subject.markdown()?
    );
    let text = super::visible_text::VisibleText::of(&source)?;
    assert!(
        text.contains("ex:Party") && text.contains("https://example.org/Party")
    );
    assert!(!text.contains('{') && !text.contains("\"identifier\""));
    Ok(())
}
