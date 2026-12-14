//! One placement's heading and fragment body in the Typst source of a PDF.
use {
    super::typst::theme,
    crate::publication::renderers::engine::{
        companion_contents::Contents,
        content::Entry,
        markup::{Markdown, quote},
        model::Plan,
        typst_markdown,
    },
    anyhow::{Context, Result},
    async_fs_io::AsyncFile as File,
    tokio::io::{AsyncWriteExt, BufWriter},
};

/// Theme decisions the per-entry writer needs, read once per document.
pub(in crate::publication::renderers) struct EntryStyle {
    chapter_break: bool,
    annex_label:   Option<String>,
    normativity:   bool,
    centered:      bool,
    recto:         Option<String>,
}

impl EntryStyle {
    pub(in crate::publication::renderers) async fn read(
        plan: &Plan,
    ) -> Result<Self> {
        let theme = theme(plan).await?;
        Ok(Self {
            chapter_break: theme.flag("chapterPageBreak"),
            annex_label:   theme.text("annexLabel"),
            normativity:   theme.flag("annexNormativity"),
            centered:      theme.flag("annexCentered"),
            recto:         theme
                .flag("annexRectoStart")
                .then(|| theme.text("blankPageText"))
                .flatten(),
        })
    }
}

pub(in crate::publication::renderers) async fn entry(
    file: &mut BufWriter<File>,
    plan: &Plan,
    entry: &Entry,
    anchor: &str,
    markdown: Option<&Markdown<'_>>,
    (appendix, style): (u32, &EntryStyle),
    diagnostics: &[crate::publication::core::diagnostics::Diagnostic],
) -> Result<()> {
    if entry.first {
        let annex = entry.kind == "appendix" && entry.depth == 1;
        // Page breaks must precede the fragment's layout container. Typst
        // forbids page breaks inside a heading show rule in that container.
        if annex && let Some(notice) = &style.recto {
            file.write_all(
                format!("#ga-blank-page[#text({})]\n", quote(notice))
                    .as_bytes(),
            )
            .await?;
        } else if entry.depth == 1 &&
            style.chapter_break &&
            !matches!(entry.kind.as_str(), "abstract" | "status")
        {
            file.write_all(b"#pagebreak(weak: true)\n").await?;
        }
        file.write_all(b"#[\n").await?;
        if entry.kind == "preface" {
            file.write_all(b"#set heading(numbering: none)\n").await?;
        }
        if entry.kind == "appendix" {
            file.write_all(
                format!(
                    "#set heading(numbering: \
                     \"A.1\")\n#counter(heading).update({})\n",
                    appendix - 1
                )
                .as_bytes(),
            )
            .await?;
        }
        if entry.kind == "adr-record" {
            file.write_all(b"#set heading(numbering: \"A.1\")\n")
                .await?;
        }
        file.write_all(format!("#ga-section({})[", entry.depth).as_bytes())
            .await?;
        let labelled = annex.then_some(style.annex_label.as_ref()).flatten();
        let numbering = if labelled.is_some() ||
            matches!(
                entry.kind.as_str(),
                "glossary" | "references" | "abstract" | "status" | "preface"
            ) {
            ", numbering: none"
        } else {
            ""
        };
        let heading_title = match labelled {
            Some(label) => label
                .replace(
                    "{letter}",
                    &crate::publication::renderers::engine::appendix::letter(
                        appendix,
                    ),
                )
                .replace("{title}", &entry.title),
            None => entry.title.clone(),
        };
        let contents = if entry.contents == Contents::None {
            ", outlined: false, bookmarked: true"
        } else {
            ""
        };
        let heading = format!(
            "#heading(level: {}{numbering}{contents})[#text({})]#label({})",
            entry.depth,
            quote(&heading_title),
            quote(&plan.anchor(&entry.placement, None))
        );
        let normativity = if annex && style.normativity {
            let label = if entry.adr_index {
                "informative".to_owned()
            } else {
                match plan
                    .source
                    .optional(&entry.placement, "normativity")
                    .await?
                {
                    Some(oxrdf::Term::Literal(value)) => {
                        value.value().to_owned()
                    },
                    None => {
                        anyhow::bail!(
                            "annex placement {} requires ga:normativity",
                            entry.placement
                        )
                    },
                    _ => anyhow::bail!("ga:normativity must be a literal"),
                }
            };
            format!(
                "#block(below: 18pt)[#text(font: ga-theme.heading_font, size: \
                 ga-theme.heading_2_size)[#text({})]]",
                quote(&format!("({label})")),
            )
        } else {
            String::new()
        };
        if annex && style.centered {
            file.write_all(
                format!("#align(center)[{heading}{normativity}]\n").as_bytes(),
            )
            .await?;
        } else {
            file.write_all(format!("{heading}{normativity}\n").as_bytes())
                .await?;
        }
        if labelled.is_some() {
            file.write_all(
                format!("#counter(heading).update({appendix})\n").as_bytes(),
            )
            .await?;
        }
    }
    if !entry.first {
        if let Some(markdown) = markdown &&
            let Some(pulldown_cmark::Event::Start(
                pulldown_cmark::Tag::Heading { level, .. },
            )) = markdown.events.first()
        {
            let level = markdown.depth(*level) + markdown.component_depth;
            file.write_all(format!("#ga-section({level})[").as_bytes())
                .await?;
        } else {
            file.write_all(b"#block(breakable: true)[").await?;
        }
    }
    if entry.adr_index {
        file.write_all(b"\n#set heading(numbering: none)\n").await?;
    }
    if entry.contents != Contents::All {
        file.write_all(b"\n#set heading(outlined: false, bookmarked: true)\n")
            .await?;
    }
    // bounded: a title anchor and two fragment anchors.
    let mut aliases = entry.title_anchor.iter().cloned().collect::<Vec<_>>();
    for field in ["nativeAnchor", "headingAnchor"] {
        if let Some(oxrdf::Term::Literal(alias)) =
            plan.source.optional(&entry.fragment, field).await?
        {
            aliases.push(alias.value().to_owned());
        }
    }
    for alias in aliases {
        file.write_all(
            format!(
                "#metadata({})#label({})",
                quote(&alias),
                quote(&alias)
            )
            .as_bytes(),
        )
        .await?;
    }
    let body = if entry.format == "text/html" {
        crate::publication::renderers::engine::native_typst::NativeTypst::new(
            diagnostics,
            plan.conformance,
        )
        .convert(&entry.body)
    } else if let Some(markdown) = markdown {
        typst_markdown::convert(markdown)
    } else {
        crate::publication::renderers::engine::appendix::code_language(
            &entry.format,
        )
        .and_then(|language| {
            crate::publication::renderers::engine::code::typst(
                &entry.body,
                language,
            )
        })
    }
    .with_context(|| {
        format!(
            "failed to render {} ({})",
            entry.fragment, entry.title
        )
    })?;
    let body = if entry.legal {
        format!("#ga-notices[{body}]")
    } else {
        body
    };
    file.write_all(format!("{body}]#label({})\n", quote(anchor)).as_bytes())
        .await?;
    Ok(())
}
