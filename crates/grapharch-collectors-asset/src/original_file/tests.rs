use {
    super::*,
    grapharch_core::{
        dataset::Dataset,
        file_identity::testing::graph_writer,
        original_file::{OriginalFiles, Retained},
        view::RevisionView,
    },
    std::path::Path,
};

const PROJECT: &str = "urn:example:project";

/// Collect the files at `paths` with `room`, and give the view of what the
/// graph then holds.
async fn collected(
    paths: &[&Path],
    mut room: OriginalRoom,
) -> Result<RevisionView> {
    let dataset = Dataset::memory()?;
    let (writer, worker) = graph_writer(dataset.clone(), 2, 1024 * 1024)?;
    let project = NamedNode::new(PROJECT)?;
    for path in paths {
        OriginalFile::new(
            &project,
            SourceFile::from(path.to_path_buf()),
            &mut room,
        )
        .await?
        .collect(&writer)
        .await?;
    }
    drop(writer);
    worker.await??;
    let snapshot = dataset.snapshot().await?;
    Ok(RevisionView::new(dataset, snapshot))
}

/// The files of `view`, by the last part of their path.
async fn files(view: &RevisionView) -> Result<Vec<(String, Retained)>> {
    let mut read = OriginalFiles::read(view).await?;
    let mut files = Vec::new();
    while let Some(file) = read.next().await? {
        let name = file.path.rsplit('/').next().unwrap().to_owned();
        files.push((name, file.retained));
    }
    Ok(files)
}

/// How many issues of the kind `kind` the graph of `view` has.
async fn issues(view: &RevisionView, kind: &str) -> Result<usize> {
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT DISTINCT ?issue WHERE {{ GRAPH ?graph {{ ?issue \
             <http://www.w3.org/ns/shacl#sourceConstraintComponent> {} }} }}",
            term(kind)
        ))
        .await?;
    let mut count = 0;
    while rows.next().await?.is_some() {
        count += 1;
    }
    Ok(count)
}

#[tokio::test]
async fn every_kind_of_file_comes_back_byte_for_byte() -> Result<()> {
    let directory = tempfile::tempdir()?;
    // More than one chunk, and not a whole number of them.
    let large: Vec<u8> = (0..3 * CHUNK_BYTES + 7)
        .map(|index| (index % 251) as u8)
        .collect();
    let contents: [(&str, &[u8]); 6] = [
        ("berths.csv", b"berth;length\r\nA1;120\r\n"),
        (
            "berths.xlsx",
            b"PK\x03\x04\x14\x00\x06\x00\x08\x00\x00\x00!\x00\xff",
        ),
        (
            "quay.png",
            b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00",
        ),
        (
            "story.ttl",
            b"@prefix ex: <urn:ex:> .\r\nex:a a ex:B .\r\n",
        ),
        ("empty.json", b""),
        ("large.bin", &large),
    ];
    let mut paths = Vec::new();
    for (name, bytes) in contents {
        let path = directory.path().join(name);
        std::fs::write(&path, bytes)?;
        paths.push(path);
    }
    let paths: Vec<&Path> = paths.iter().map(|path| path.as_path()).collect();
    let view = collected(&paths, OriginalRoom::default()).await?;
    let files = files(&view).await?;
    assert_eq!(files.len(), contents.len());
    for (name, bytes) in contents {
        let (_, retained) = files
            .iter()
            .find(|(found, _)| found == name)
            .unwrap_or_else(|| panic!("{name} is collected"));
        let Retained::Kept(content) = retained else {
            panic!("{name} is kept")
        };
        assert_eq!(content.size, bytes.len() as u64, "{name}");
        assert_eq!(
            content.digest,
            hex::encode(Sha256::digest(bytes)),
            "{name}"
        );
        let mut restored = Vec::new();
        content.write_to(&view, &mut restored).await?;
        assert_eq!(restored, bytes, "{name}");
    }
    Ok(())
}

#[tokio::test]
async fn a_file_above_the_limit_is_left_out_and_reported() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let largest = directory.path().join("a-largest.bin");
    std::fs::File::create(&largest)?.set_len(MAX_FILE_BYTES)?;
    let larger = directory.path().join("b-larger.bin");
    std::fs::File::create(&larger)?.set_len(MAX_FILE_BYTES + 1)?;
    let view = collected(&[&largest, &larger], OriginalRoom::default()).await?;
    let files = files(&view).await?;
    assert!(
        matches!(&files[0], (name, Retained::Kept(content))
            if name == "a-largest.bin" && content.size == MAX_FILE_BYTES),
        "{files:?}"
    );
    assert_eq!(
        files[1],
        ("b-larger.bin".to_owned(), Retained::LeftOut {
            size: MAX_FILE_BYTES + 1,
        })
    );
    assert_eq!(issues(&view, "OriginalFileTooLarge").await?, 1);
    assert_eq!(issues(&view, "OriginalFileWithoutRoom").await?, 0);
    Ok(())
}

#[tokio::test]
async fn files_beyond_the_room_of_a_build_are_left_out_and_reported()
-> Result<()> {
    let directory = tempfile::tempdir()?;
    let mut paths = Vec::new();
    for (name, bytes) in [
        ("a.csv", &b"0123456789"[..]),
        ("b.csv", &b"0123456789ab"[..]),
        ("c.csv", &b"0123"[..]),
    ] {
        let path = directory.path().join(name);
        std::fs::write(&path, bytes)?;
        paths.push(path);
    }
    let paths: Vec<&Path> = paths.iter().map(|path| path.as_path()).collect();
    let view = collected(&paths, OriginalRoom(16)).await?;
    let files = files(&view).await?;
    assert!(
        matches!(files[0].1, Retained::Kept(_)),
        "{files:?}"
    );
    assert_eq!(files[1].1, Retained::LeftOut { size: 12 });
    // A later, smaller file still fits.
    assert!(
        matches!(files[2].1, Retained::Kept(_)),
        "{files:?}"
    );
    assert_eq!(issues(&view, "OriginalFileWithoutRoom").await?, 1);
    Ok(())
}

#[test]
fn a_file_that_is_never_kept_takes_no_room() {
    let mut room = OriginalRoom(MAX_FILE_BYTES);
    assert!(room.take(MAX_FILE_BYTES + 1));
    assert!(room.take(MAX_FILE_BYTES));
    assert!(!room.take(1));
    assert!(room.take(0));
}
