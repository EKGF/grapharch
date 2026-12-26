//! MDX pages among the Markdown pages of a harbour's website.
use {anyhow::Result, std::path::Path};

const FILES: [(&str, &str); 6] = [
    (
        "README.md",
        "# Harbour\n\nSee the [quay](docs/quay.mdx#north-side) and its \
         [berth](docs/quay.mdx#b-7----berth7-).\n",
    ),
    (
        "docs/quay.mdx",
        r#"---
title: The quay
---

import { Berth } from "../berth"

export const depth = 12

# The quay

{/* Never shown */}

## North side

<Berth title="Berth 7" id="B-7" state="open">

It is {depth} metres deep. Read the [rules](rules.mdx), [this](#b-7--berth-7) and see <Order id="B-7" />.

<Warning title="Low tide">

- Mind the `<gap>`.

</Warning>

</Berth>

```jsx
<Berth title="kept">{depth}</Berth>
```

A Vec<Ship> is a list.

<Pier id="north-side">Same name as a heading.</Pier>

Again {depth} metres.
"#,
    ),
    (
        "docs/rules.mdx",
        "# Rules\n\nOf <Order id=\"B-7\" /> and <Order id=\"B-8\" />.\n",
    ),
    ("docs/tides.md", "# Tides\n\nThe Markdown page.\n"),
    ("docs/tides.mdx", "# Tides\n\nThe other page.\n"),
    ("docs/empty.mdx", "<Order />\n"),
];

async fn build(root: &Path, strict: bool) -> Result<std::process::Output> {
    let mut command =
        tokio::process::Command::new(env!("CARGO_BIN_EXE_grapharch"));
    command.args(["build", "--offline"]);
    if strict {
        command.arg("--strict");
    }
    Ok(command
        .arg(root)
        .arg("--output")
        .arg(root.join("output"))
        .output()
        .await?)
}

async fn harbour() -> Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    for (path, text) in FILES {
        let path = root.path().join(path);
        async_fs_io::ensure_dir(path.parent().unwrap()).await?;
        async_fs_io::write_bytes(path, text.as_bytes()).await?;
    }
    Ok(root)
}

#[tokio::test]
async fn mdx_pages_are_published_and_what_they_lose_is_reported() -> Result<()>
{
    let root = harbour().await?;
    // What a page loses is a warning, so a strict build passes.
    let result = build(root.path(), true).await?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let site = root.path().join("output/site");
    let read = async |path: &str| {
        tokio::fs::read_to_string(site.join(path).join("index.html")).await
    };
    // The link has the form that another tool gives the heading's anchor.
    let home = read("").await?;
    assert!(
        home.contains("href=\"docs/quay/#b-7--berth-7\""),
        "{home}"
    );
    let quay = read("docs/quay").await?;
    for shown in [
        "<strong>Berth 7</strong>",
        "id=\"north-side\"",
        "<code>depth</code>",
        "id=\"B-7\"",
        "<strong>B-7</strong> — <strong>Berth 7</strong>",
        "see <a href=\"#B-7\">B-7</a>.",
        "Low tide",
        "&lt;gap&gt;",
        "Vec&lt;Ship&gt;",
        "href=\"../../docs/rules/\"",
        "href=\"#b-7--berth-7\"",
    ] {
        assert!(quay.contains(shown), "the page has no {shown}");
    }
    for hidden in ["Never shown", "../berth", "export const"] {
        assert!(!quay.contains(hidden), "the page has {hidden}");
    }
    let rules = read("docs/rules").await?;
    assert!(rules.contains("docs/quay/#B-7\">B-7</a> and B-8."));
    assert!(read("").await?.contains("docs/quay/#north-side"));
    let tides = read("docs/tides").await?;
    assert!(tides.contains("The Markdown page."));
    assert!(!tides.contains("The other page."));

    let graph =
        tokio::fs::read_to_string(root.path().join("output/documentation.nq"))
            .await?;
    for issue in [
        "MDX component <Order>",
        "4 uses on 3 pages",
        "MDX component <Berth>",
        "1 use on 1 page. Attributes that are not shown: state.",
        "plain text: 1 to 1 that no block has",
        "<Ship> has no end tag",
        "an expression is not evaluated",
        "docs/tides.mdx is not published, because docs/tides.md has the same \
         address.",
    ] {
        assert!(graph.contains(issue), "no issue says {issue}");
    }
    Ok(())
}
