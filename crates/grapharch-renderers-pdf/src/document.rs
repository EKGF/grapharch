//! The Typst document of a publication: its front matter, every entry of
//! the shared content, deferred ADR records and generated back matter, which
//! the engine compiles to PDF.
use {
    super::{typst, typst_entry},
    anyhow::Result,
    async_fs_io::AsyncFile as File,
    grapharch_render_engine::{
        companion_contents::{CompanionContents, Contents},
        companion_headings,
        content::Entries,
        diagram_notes,
        legal_text,
        markup::{
            Markdown,
            {self},
        },
        model::Plan,
        printed_pages::PrintedPages,
        quality,
        site_links,
    },
    grapharch_renderers_class_diagram as class_diagram,
    std::path::Path,
    tokio::io::{AsyncWriteExt, BufWriter},
};

pub async fn write(
    plan: &Plan,
    stage: &Path,
    diagnostics: &[grapharch_core::diagnostics::Diagnostic],
    site: Option<&dyn site_links::SiteLinks>,
) -> Result<()> {
    let mut file = BufWriter::new(File::create(stage.join("main.typ")).await?);
    typst::begin(&mut file, plan, diagnostics).await?;
    let style = typst_entry::EntryStyle::read(plan).await?;
    let body_numbering = typst::body_numbering(plan).await?;
    let mut diagrams = false;
    let mut entries = Entries::for_pdf(plan, site.is_some()).await?;
    let quality = plan.profile_flag("qualityAppendix").await?;
    let provenance = plan.show_pdf_provenance().await?;
    let quality_appendices = u32::from(quality && !plan.quality.is_empty());
    let generated_appendices = quality_appendices + u32::from(provenance);
    let adr_tail = stage.join("adr-tail.typ");
    let mut tail = None;
    let diagram_note = plan.profile_flag("diagramNote").await?;
    let class_diagrams = plan.profile_flag("classDiagrams").await?;
    let mut open = false;
    let mut previous_adr_index = false;
    let mut main_started = false;
    let mut headings = companion_headings::CompanionHeadings::default();
    let contents = if site.is_some() {
        CompanionContents::read(plan).await?
    } else {
        CompanionContents::default()
    };
    let printed = if site.is_some() {
        PrintedPages::read(plan).await?
    } else {
        PrintedPages::default()
    };
    while let Some(mut entry) = entries.next(plan).await? {
        if let Some(catalog) = site &&
            let Some(body) = printed.body(&catalog.owner(&entry.fragment)?)
        {
            // The first fragment of the page carries what is printed for all.
            if !entry.first {
                continue;
            }
            entry.body = body.to_owned();
        }
        if let Some(catalog) = site &&
            entry.contents == Contents::All
        {
            entry.contents =
                contents.for_page(&catalog.owner(&entry.fragment)?);
        }
        diagrams |= class_diagrams &&
            diagram_notes::contains(&entry.body, &entry.format);
        if entry.first && entry.adr_index {
            typst::end(&mut file, open).await?;
            open = false;
            tail = Some(BufWriter::new(File::create(&adr_tail).await?));
        }
        let appendix = entries.appendix +
            if tail.is_some() {
                generated_appendices
            } else {
                0
            };
        let output = tail.as_mut().unwrap_or(&mut file);
        if entry.first {
            if open {
                typst::close(output).await?;
            }
            if previous_adr_index && !entry.adr_index {
                // An authored index can have its own level-two headings.
                // Start record numbering from the first slot in the appendix.
                output
                    .write_all(
                        format!("#counter(heading).update(({appendix}, 0))\n")
                            .as_bytes(),
                    )
                    .await?;
            }
            if entry.kind == "section" && !main_started {
                output.write_all(body_numbering.as_bytes()).await?;
                output.write_all(b"#counter(heading).update(0)\n").await?;
                main_started = true;
            }
            open = true;
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        let markdown = if entry.format == "text/markdown" {
            let mut markdown = Markdown::parse_with_site(
                &entry.body,
                plan,
                &anchor,
                &entry.fragment,
                entry.depth,
                site,
            )
            .await?;
            if !class_diagrams {
                class_diagram::omit(&mut markdown.events);
            }
            if site.is_some() {
                entry.title_anchors =
                    headings.apply(plan, &entry, &mut markdown).await?;
            }
            if entry.legal {
                markdown.events = legal_text::paragraphs(std::mem::take(
                    &mut markdown.events,
                ));
            }
            Some(markdown)
        } else {
            None
        };
        typst_entry::entry(
            output,
            plan,
            &entry,
            &anchor,
            markdown.as_ref(),
            (appendix, &style),
            diagnostics,
        )
        .await?;
        previous_adr_index = entry.adr_index;
    }
    typst::end(tail.as_mut().unwrap_or(&mut file), open).await?;
    let authored_appendices = entries.appendix - u32::from(tail.is_some());
    quality::typst(
        &mut file,
        if quality { &plan.quality } else { &[] },
        authored_appendices,
        &plan.quality_evidence,
    )
    .await?;
    let errors = diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.severity,
                grapharch_core::diagnostics::Severity::Error
            )
        })
        .collect::<Vec<_>>(); // bounded: publication diagnostic budget.
    if !errors.is_empty() {
        file.write_all(b"#pagebreak()\n#heading(level: 1, numbering: none)[Publication diagnostics]\n").await?;
        for error in errors {
            file.write_all(
                format!(
                    "#block(above: \
                     8pt)[#strong[#text({})]#linebreak()#text({})]\n",
                    markup::quote(&error.code),
                    markup::quote(&format!(
                        "{} ({})",
                        error.message, error.reference
                    ))
                )
                .as_bytes(),
            )
            .await?;
        }
    }
    if provenance {
        plan.provenance
            .typst(
                &mut file,
                Some(authored_appendices + quality_appendices),
            )
            .await?;
    }
    diagram_notes::append_typst(&mut file, diagrams && diagram_note).await?;
    // Diagram discovery includes ADRs, so append the deferred section only
    // after all generated back matter has been written.
    if let Some(mut tail) = tail {
        tail.flush().await?;
        drop(tail);
        let mut section = File::open(&adr_tail).await?;
        tokio::io::copy(&mut section, &mut file).await?;
        async_fs_io::remove_file(&adr_tail).await?;
    }
    file.flush().await?;
    Ok(())
}
