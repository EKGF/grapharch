use {
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    grapharch_core::theme::{Builtin, PdfTheme},
    grapharch_render_engine::{
        markup::quote,
        model::{Plan, title},
        unofficial_copy::UnofficialCopy,
    },
    tokio::io::{AsyncWriteExt, BufWriter},
};

pub async fn begin(
    file: &mut BufWriter<File>,
    plan: &Plan,
    diagnostics: &[grapharch_core::diagnostics::Diagnostic],
) -> Result<()> {
    begin_book(file, plan, &plan.title, diagnostics).await
}

/// The catalogue theme used when a PDF profile selects none.
pub fn default_theme(plan: &Plan) -> Builtin {
    if matches!(
        plan.renderer.as_str(),
        "specification" | "bookshelf"
    ) {
        Builtin::Specification
    } else {
        Builtin::Reader
    }
}

pub async fn theme(plan: &Plan) -> Result<PdfTheme> {
    PdfTheme::read(&plan.source, &plan.profile, default_theme(plan)).await
}

async fn accent(plan: &Plan, theme: &PdfTheme) -> Result<String> {
    let fallback = theme.text("accent").unwrap_or_default();
    if !theme.flag("authorityAccent") {
        return Ok(fallback);
    }
    match plan.source.optional(&plan.target, "publisher").await? {
        Some(oxrdf::Term::NamedNode(publisher)) => {
            match plan.source.optional(&publisher, "accentColor").await? {
                Some(oxrdf::Term::Literal(color)) => {
                    let color = color.value();
                    anyhow::ensure!(
                        color.len() == 7 &&
                            color.starts_with('#') &&
                            color[1..]
                                .bytes()
                                .all(|c| c.is_ascii_hexdigit()),
                        "PDF accentColor must be #RRGGBB"
                    );
                    Ok(color.to_owned())
                },
                None => Ok(fallback),
                _ => anyhow::bail!("authority accentColor must be a literal"),
            }
        },
        None => Ok(fallback),
        _ => anyhow::bail!("PDF publisher must be an IRI"),
    }
}

pub async fn begin_book(
    file: &mut BufWriter<File>,
    plan: &Plan,
    book_title: &str,
    diagnostics: &[grapharch_core::diagnostics::Diagnostic],
) -> Result<()> {
    let mut authors = grapharch_render_engine::people::read(plan, "author")
        .await?
        .into_iter()
        .map(|person| person.name)
        .collect::<Vec<_>>();
    let publisher =
        match plan.source.optional(&plan.target, "publisher").await? {
            Some(oxrdf::Term::NamedNode(publisher)) => {
                grapharch_core::governance::name(&plan.source, &publisher)
                    .await?
            },
            None => title(&plan.source, &plan.project).await?,
            _ => anyhow::bail!("PDF publisher must be an IRI"),
        };
    let ribbon = match plan
        .source
        .optional(&plan.target, "publicationStatus")
        .await?
    {
        Some(oxrdf::Term::Literal(status)) => {
            anyhow::ensure!(
                !status.value().trim().is_empty(),
                "PDF publicationStatus cannot be empty"
            );
            let authority =
                match plan.source.optional(&plan.target, "publisher").await? {
                    Some(oxrdf::Term::NamedNode(publisher)) => {
                        grapharch_core::governance::acronym(
                            &plan.source,
                            &publisher,
                        )
                        .await?
                    },
                    None => publisher.clone(),
                    _ => anyhow::bail!("PDF publisher must be an IRI"),
                };
            quote(&format!("{authority} {}", status.value()))
        },
        None => "none".into(),
        _ => anyhow::bail!("PDF publicationStatus must be a literal"),
    };
    let copy = UnofficialCopy::read(plan).await?;
    let supplied_authors = authors.clone();
    if authors.is_empty() {
        authors.push(publisher.clone());
    }
    let metadata = super::document_metadata::DocumentMetadata::read(
        plan, book_title, authors,
    )
    .await?
    .typst();
    let conformance =
        grapharch_render_engine::pdf_standard::PdfConformance::read(plan)
            .await?
            .typst();
    let theme = theme(plan).await?;
    let software = super::software_cover::SoftwareCover::read(plan).await?;
    let mut front = String::new();
    let mut release = String::new();
    for (field, label) in [
        ("releaseVersion", "Version"),
        ("documentNumber", "Document identifier"),
    ] {
        if let Some(value) = plan.source.optional(&plan.target, field).await? {
            let oxrdf::Term::Literal(value) = value else {
                anyhow::bail!("PDF {field} must be a literal")
            };
            release.push_str(&format!(
                "#block(above: 5pt)[#strong[#text({})] #text({})]\n",
                quote(&format!("{label}:")),
                quote(value.value())
            ));
        }
    }
    release.push_str(
        &software.release(
            plan.source
                .optional(&plan.target, "releaseVersion")
                .await?
                .is_some(),
        ),
    );
    let specification_cover = theme.flag("specificationCover");
    let specification_metadata = matches!(
        plan.renderer.as_str(),
        "specification" | "bookshelf"
    ) || (plan.renderer !=
        grapharch_core::definitions::Renderer::Website &&
        specification_cover &&
        plan.source
            .optional(&plan.target, "publicationStatus")
            .await?
            .is_some());
    if specification_metadata {
        front = grapharch_render_engine::identity::front_matter::pdf_metadata(
            plan,
            diagnostics,
        )
        .await?;
    } else {
        front.insert_str(0, &release);
    }
    let footer_text =
        match plan.source.optional(&plan.target, "footerText").await? {
            Some(oxrdf::Term::Literal(value)) => value.value().to_owned(),
            None => book_title.to_owned(),
            _ => anyhow::bail!("ga:footerText must be a literal"),
        };
    file.write_all(
        format!(
            "// GraphArch project: {}\n// Target: {}\n// Revision: {}\n// \
             Scope: {}\n// Profile: {}\n{metadata}#let ga-accent = \
             rgb({})\n{}#let ga-title = {}\n#let ga-publisher = {}\n#let \
             ga-footer-text = {}\n#let ga-ribbon = {ribbon}\n#let \
             ga-diagram-note = {}\n#let ga-unofficial-copy = {}\n",
            plan.project,
            plan.target,
            plan.revision,
            plan.scope,
            plan.profile,
            quote(&accent(plan, &theme).await?),
            theme.typst()?,
            quote(book_title),
            quote(&publisher),
            quote(&footer_text),
            plan.profile_flag("diagramNote").await?,
            copy.as_ref()
                .map_or_else(|| "none".into(), UnofficialCopy::typst_running)
        )
        .as_bytes(),
    )
    .await?;
    file.write_all(
        grapharch_render_engine::shared_assets::TYPST_THEME.as_bytes(),
    )
    .await?;
    let subtitle = match plan.source.optional(&plan.target, "subtitle").await? {
        Some(oxrdf::Term::Literal(value)) => {
            Some(format!("#text({})", quote(value.value())))
        },
        None => software.subtitle(),
        _ => anyhow::bail!("publication subtitle must be a literal"),
    };
    if !specification_cover && !specification_metadata {
        if let Some(value) = plan
            .source
            .optional_by(
                &plan.target,
                &oxrdf::NamedNode::new("http://purl.org/dc/terms/description")?,
            )
            .await?
        {
            let oxrdf::Term::Literal(value) = value else {
                anyhow::bail!("PDF description must be a literal")
            };
            front.push_str(&format!(
                "#block(above: 8pt, below: 16pt)[#text(size: 12pt, fill: \
                 ga-muted)[#text({})]]\n",
                quote(value.value())
            ));
        }
        for (field, label) in [
            ("publicationStatus", "Status"),
            ("publicationDate", "Published"),
        ] {
            if let Some(value) =
                plan.source.optional(&plan.target, field).await?
            {
                let oxrdf::Term::Literal(value) = value else {
                    anyhow::bail!("PDF {field} must be a literal")
                };
                front.push_str(&format!(
                    "#block(above: 8pt)[#strong[#text({})] #text({})]\n",
                    quote(&format!("{label}:")),
                    quote(value.value())
                ));
            }
        }
        if !supplied_authors.is_empty() {
            front.push_str(&format!(
                "#block(above: 8pt)[#strong[Authors:] #text({})]\n",
                quote(&supplied_authors.join(", "))
            ));
        }
    }
    let toc_depth =
        if plan.renderer == grapharch_core::definitions::Renderer::Bookshelf {
            match plan.source.optional(&plan.target, "pdfTocDepth").await? {
                None => 2,
                Some(oxrdf::Term::Literal(value))
                    if value.datatype().as_str() ==
                        "http://www.w3.org/2001/XMLSchema#integer" =>
                {
                    let depth = value.value().parse::<usize>()?;
                    anyhow::ensure!(
                        (1..=8).contains(&depth),
                        "pdfTocDepth must be between one and eight"
                    );
                    depth
                },
                _ => anyhow::bail!("pdfTocDepth must be an xsd:integer"),
            }
        } else {
            match plan.toc_depth().await? {
                Some(depth) => depth,
                // A companion PDF lists chapters and their sections.
                None if plan.renderer ==
                    grapharch_core::definitions::Renderer::Website =>
                {
                    2
                },
                None => theme.depth("contentsDepth")?,
            }
        };
    let cover = super::cover::typst(
        plan,
        &theme,
        &super::cover::CoverContent {
            publisher: publisher.clone(),
            title: book_title.to_owned(),
            subtitle,
            summary: front,
        },
        diagnostics,
    )
    .await?;
    let notices =
        grapharch_render_engine::notices::typst(plan, diagnostics).await?;
    let front_numbering = match theme.text("frontNumbering") {
        Some(numbering) => {
            format!("#set page(numbering: {})\n", quote(&numbering))
        },
        None => String::new(),
    };
    let copy = copy.as_ref().map(UnofficialCopy::typst).unwrap_or_default();
    let toc_title = quote(&theme.text("tocTitle").unwrap_or_default());
    let front = format!(
        "\n{conformance}{front_numbering}{copy}{cover}#pagebreak(){}{}",
        format_args!("\n{notices}"),
        concat!(
            "#[\n",
            "#show heading: set text(font: ga-theme.toc_title_font, ",
            "size: ga-theme.toc_title_size, weight: \"bold\")\n",
            "#show heading: set align(ga-theme.toc_title_align)\n",
        ),
    ) + &format!(
        "#heading(level: 1, numbering: none, outlined: \
         false)[#text({toc_title})]\n]\n#outline(title: none, depth: \
         {toc_depth})\n#pagebreak()\n#counter(heading).update(0)\n"
    );
    file.write_all(front.as_bytes()).await?;
    Ok(())
}

/// Arabic body numbering starts on the page of the first numbered chapter.
pub async fn body_numbering(plan: &Plan) -> Result<String> {
    let theme = theme(plan).await?;
    Ok(match theme.text("bodyNumbering") {
        Some(numbering) => {
            // Recto annexes break to odd physical pages; a body that also
            // starts on one keeps page numbers and physical sides aligned.
            let recto = theme.flag("annexRectoStart");
            format!(
                "#pagebreak(weak: true{})\n#counter(page).update(1)\n#set \
                 page(numbering: {})\n",
                if recto { ", to: \"odd\"" } else { "" },
                quote(&numbering)
            )
        },
        None => String::new(),
    })
}

pub async fn end(file: &mut BufWriter<File>, has_entries: bool) -> Result<()> {
    if has_entries {
        close(file).await?;
    }
    Ok(())
}
pub async fn close(file: &mut BufWriter<File>) -> Result<()> {
    file.write_all(b"]\n").await?;
    Ok(())
}
