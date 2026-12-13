//! The table of contents of a one-document specification, and the Markdown
//! of its entries with term links resolved.
use {
    super::{
        native,
        outline::{Outline, Toc, headings},
    },
    crate::publication::{
        core::{
            diagnostics::{Diagnostic, Severity},
            native_html::{self, Links},
        },
        renderers::engine::{
            content::{Entries, Entry},
            identity::config,
            markup::Markdown,
            model::Plan,
        },
    },
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile as File,
    std::collections::HashSet,
    tokio::io::{AsyncWriteExt, BufWriter},
};

pub(super) async fn toc(
    file: &mut BufWriter<File>,
    plan: &Plan,
) -> Result<Vec<Diagnostic>> {
    file.write_all(b"<nav id=\"toc\" class=\"toc\" role=\"doc-toc\" aria-labelledby=\"toc-title\"><h2 id=\"toc-title\">Table of Contents</h2>").await?;
    file.write_all(include_str!("navigation.html").as_bytes())
        .await?;
    let mut entries = Entries::new(plan).await?;
    let mut outline =
        Outline::document(plan.profile_flag("w3cFrontMatter").await?);
    let mut toc = Toc::new();
    let front_matter = config::flag(plan, "tocFrontMatter").await?;
    let toc_depth = plan.toc_depth().await?.unwrap_or(usize::MAX);
    let mut ids: HashSet<String> = ["document", "toc", "toc-title"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    if !plan.quality.is_empty() {
        ids.insert("quality-issues".into());
    }
    ids.insert(crate::publication::renderers::engine::provenance::ID.into());
    let mut links = Vec::new();
    while let Some(entry) = entries.next(plan).await? {
        if entry.first {
            let label =
                outline.component(&entry.kind, &entry.title, entry.depth)?;
            if (front_matter ||
                !matches!(entry.kind.as_str(), "abstract" | "status")) &&
                entry.depth <= toc_depth
            {
                file.write_all(
                    toc.entry(
                        entry.depth,
                        &plan.anchor(&entry.placement, None),
                        &label,
                    )?
                    .as_bytes(),
                )
                .await?;
            }
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        for id in native::aliases(&entry, plan).await?.into_iter().chain(
            [anchor.clone(), plan.anchor(&entry.placement, None)]
                .into_iter()
                .take(if entry.first { 2 } else { 1 }),
        ) {
            ensure!(
                ids.insert(id.clone()),
                "duplicate publication anchor {id}"
            );
        }
        if entry.format == "text/html" {
            let fragment = native_html::read(
                &entry.body,
                Links::Publication(&plan.targets),
                &mut |_| Ok(None),
            )?;
            for id in fragment.ids {
                ensure!(
                    ids.insert(id.clone()),
                    "duplicate publication anchor {id}"
                );
            }
            links.extend(
                fragment
                    .links
                    .into_iter()
                    .map(|link| (link, entry.fragment.as_str().to_owned())),
            );
            for heading in fragment.headings {
                if !heading.toc {
                    continue;
                }
                let number = if heading.numbered {
                    outline.heading_number(heading.depth)?
                } else {
                    None
                };
                let label = if let Some(number) = number {
                    format!("{number} {}", heading.text)
                } else {
                    heading.text
                };
                if (front_matter ||
                    !matches!(entry.kind.as_str(), "abstract" | "status")) &&
                    heading.depth + entry.depth <= toc_depth
                {
                    file.write_all(
                        toc.entry(
                            heading.depth + entry.depth,
                            &heading.id,
                            &label,
                        )?
                        .as_bytes(),
                    )
                    .await?;
                }
            }
        } else if let Some(markdown) = markdown(&entry, plan, &anchor).await? {
            for heading in headings(&markdown)? {
                let number = outline.heading_number(heading.depth)?;
                let label = if let Some(number) = number {
                    format!("{number} {}", heading.text)
                } else {
                    heading.text
                };
                if (front_matter ||
                    !matches!(entry.kind.as_str(), "abstract" | "status")) &&
                    heading.depth + entry.depth <= toc_depth
                {
                    file.write_all(
                        toc.entry(
                            heading.depth + entry.depth,
                            &heading.id,
                            &label,
                        )?
                        .as_bytes(),
                    )
                    .await?;
                }
            }
        }
    }
    outline.finish()?;
    ensure!(
        ids.len() <=
            crate::publication::core::family_limits::SPECIFICATION_ANCHORS &&
            links.len() <=
                crate::publication::core::family_limits::SPECIFICATION_LINKS,
        "specification exceeds native anchor/link budget"
    );
    let mut diagnostics = Vec::new();
    let mut seen_errors = HashSet::new();
    for (link, source) in links {
        if let Some(id) = link.strip_prefix('#') &&
            !ids.contains(id) &&
            seen_errors.insert((link.clone(), source.clone()))
        {
            ensure!(
                diagnostics.len() < 1024,
                "diagnostic budget exceeded"
            );
            diagnostics.push(
                plan.admit(
                    Diagnostic::new(
                        Severity::Error,
                        "unresolved-native-reference",
                        format!(
                            "No selected content defines the anchor {link}; \
                             the link is rendered as text"
                        ),
                        link,
                    )
                    .in_fragment(source)
                    .suggest(
                        "Link to a heading or anchor that a selected fragment \
                         defines, or select the fragment that defines it",
                    ),
                )?,
            );
        }
    }
    if !plan.quality.is_empty() {
        file.write_all(
            toc.entry(
                1,
                "quality-issues",
                &outline.component("appendix", "Quality issues", 1)?,
            )?
            .as_bytes(),
        )
        .await?;
    }
    file.write_all(
        toc.entry(
            1,
            crate::publication::renderers::engine::provenance::ID,
            &outline.component("appendix", "Document provenance", 1)?,
        )?
        .as_bytes(),
    )
    .await?;
    file.write_all(format!("{}</nav>\n", toc.finish()).as_bytes())
        .await?;
    Ok(diagnostics)
}

pub(super) async fn markdown<'a>(
    entry: &'a Entry,
    plan: &Plan,
    anchor: &str,
) -> Result<Option<Markdown<'a>>> {
    if entry.format == "text/markdown" {
        let mut markdown = Markdown::parse(
            &entry.body,
            plan,
            anchor,
            &entry.fragment,
            entry.depth,
        )
        .await?;
        if let Some(targets) = &plan.term_targets {
            for event in &mut markdown.events {
                if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link {
                    dest_url,
                    ..
                }) = event &&
                    let Ok(url) = url::Url::parse(dest_url) &&
                    let Some(href) = targets.href(&url)
                {
                    *dest_url = href.into();
                }
            }
        }
        Ok(Some(markdown))
    } else {
        Ok(None)
    }
}
