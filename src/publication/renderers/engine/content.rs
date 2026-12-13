use {
    super::{
        companion_contents::{CompanionContents, Contents},
        html,
        markup::Markdown,
        model::{Plan, node, title},
        typst,
    },
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile as File,
    oxrdf::NamedNode,
    std::path::Path,
    tokio::io::{AsyncWriteExt, BufWriter},
};

const MAX_ENTRIES: u64 =
    crate::publication::core::family_limits::PUBLICATION_ENTRIES;
const MAX_CONTENT_BYTES: u64 =
    crate::publication::core::family_limits::PUBLICATION_CONTENT_BYTES;

pub(in crate::publication::renderers) struct Entry {
    pub fragment:     NamedNode,
    pub contents:     Contents,
    pub placement:    NamedNode,
    pub title:        String,
    pub kind:         String,
    pub adr_index:    bool,
    pub body:         String,
    pub format:       String,
    pub first:        bool,
    pub depth:        usize,
    /// A repository licence, set as notice text.
    pub legal:        bool,
    /// The anchor of a removed title heading, carried by the chapter heading.
    pub title_anchor: Option<String>,
}

pub(in crate::publication::renderers) struct Entries {
    rows:         crate::publication::core::dataset::Rows,
    previous:     Option<NamedNode>,
    count:        u64,
    bytes:        u64,
    depths:       std::collections::HashMap<NamedNode, usize>,
    pub appendix: u32,
    quality:      bool,
    // bounded: at most two omitted generated chapter roles.
    omitted:      Vec<&'static str>,
}

impl Entries {
    pub async fn new(plan: &Plan) -> Result<Self> {
        Ok(Self::with_rows(plan.entries().await?))
    }

    fn with_rows(rows: crate::publication::core::dataset::Rows) -> Self {
        Self {
            rows,
            previous: None,
            count: 0,
            bytes: 0,
            depths: Default::default(),
            appendix: 0,
            quality: true,
            omitted: Vec::new(),
        }
    }

    /// Entries for a PDF edition, which omits inline quality warnings when the
    /// profile turns its quality appendix off.
    pub async fn for_pdf(plan: &Plan, companion_pdf: bool) -> Result<Self> {
        let mut entries =
            Self::with_rows(plan.ordered_entries(companion_pdf).await?);
        entries.quality = plan.profile_flag("qualityAppendix").await?;
        use crate::publication::core::family_arrangement::{
            COVERAGE,
            OVERVIEW,
        };
        for (field, role) in
            [("familyOverview", OVERVIEW), ("coverageAppendix", COVERAGE)]
        {
            if !plan.profile_flag(field).await? {
                entries.omitted.push(role);
            }
        }
        Ok(entries)
    }

    pub async fn next(&mut self, plan: &Plan) -> Result<Option<Entry>> {
        let row = loop {
            let Some(row) = self.rows.next().await? else {
                return Ok(None)
            };
            if self.omitted.is_empty() {
                break row;
            }
            let placement = node(&row["placement"])?;
            match plan.source.optional(placement, "sectionRole").await? {
                Some(oxrdf::Term::Literal(role))
                    if self.omitted.contains(&role.value()) => {},
                _ => break row,
            }
        };
        self.count += 1;
        ensure!(
            self.count <= MAX_ENTRIES,
            "target exceeds the {}-entry rendering budget",
            MAX_ENTRIES
        );
        let fragment = node(&row["fragment"])?.clone();
        let placement = node(&row["placement"])?.clone();
        let component = node(&row["component"])?;
        let body = plan.source.text(&fragment, "body").await?;
        let body = if self.quality &&
            !plan.quality.is_empty() &&
            plan.source.text(&fragment, "format").await? == "text/markdown"
        {
            super::quality::inline(
                &body,
                &plan.source.node(&fragment, "subject").await?,
                &fragment,
                &plan.quality,
                &plan.quality_evidence,
            )
        } else {
            body
        };
        ensure!(
            body.len() <= 1024 * 1024,
            "fragment exceeds the 1 MiB rendering budget"
        );
        self.bytes += body.len() as u64;
        ensure!(
            self.bytes <= MAX_CONTENT_BYTES,
            "target exceeds the {}-byte content budget; select a smaller \
             publication scope",
            MAX_CONTENT_BYTES
        );
        let first = self.previous.as_ref() != Some(&placement);
        let rank = match row.get("sectionRank") {
            Some(oxrdf::Term::Literal(rank)) => rank.value().parse::<u8>()?,
            None => 0,
            _ => anyhow::bail!("invalid companion PDF section rank"),
        };
        let adr_index = rank == 2;
        let adr_record = rank == 3;
        let kind = match (adr_index, adr_record) {
            (true, _) => "appendix".to_owned(),
            (_, true) => "adr-record".to_owned(),
            _ => plan.section_kind(&placement).await?,
        };
        let depth = if first {
            let depth = if adr_record {
                2
            } else {
                match plan
                    .source
                    .optional(&placement, "parentPlacement")
                    .await?
                {
                    None => 1,
                    Some(oxrdf::Term::NamedNode(parent)) => {
                        self.depths.get(&parent).ok_or_else(|| {
                            anyhow::anyhow!(
                                "parent placement must precede its selected \
                                 child: {parent}"
                            )
                        })? + 1
                    },
                    Some(_) => {
                        anyhow::bail!(
                            "parentPlacement must identify a placement"
                        )
                    },
                }
            };
            ensure!(
                depth <= 8,
                "publication component hierarchy exceeds eight levels"
            );
            self.depths.insert(placement.clone(), depth);
            depth
        } else {
            self.depths[&placement]
        };
        let legal = matches!(
            plan.source.optional(&placement, "sectionRole").await?,
            Some(oxrdf::Term::Literal(role))
                if role.value() == crate::publication::core::LICENCE_ROLE
        );
        let entry = Entry {
            depth,
            legal,
            title_anchor: None,
            format: plan.source.text(&fragment, "format").await?,
            title: title(&plan.source, component).await?,
            fragment,
            placement: placement.clone(),
            body,
            kind,
            first,
            contents: if adr_index || adr_record {
                Contents::PlacementOnly
            } else {
                Contents::All
            },
            adr_index,
        };
        ensure!(
            entry.depth == 1 || entry.format != "text/html",
            "nested native HTML components require explicit heading \
             remapping; use Markdown for module references"
        );
        ensure!(
            entry.kind != "section" || self.appendix == 0,
            "numbered main sections cannot follow appendices"
        );
        if entry.first && entry.kind == "appendix" {
            self.appendix += 1;
        }
        self.previous = Some(placement);
        Ok(Some(entry))
    }
}

pub(in crate::publication::renderers) async fn write(
    plan: &Plan,
    stage: &Path,
) -> Result<Vec<crate::publication::core::diagnostics::Diagnostic>> {
    if plan.renderer == crate::publication::core::definitions::Renderer::Typst {
        write_typst(plan, stage, &plan.quality, None).await?;
        return Ok(plan.quality.clone());
    }
    if plan.renderer ==
        crate::publication::core::definitions::Renderer::Specification
    {
        return super::specification::write(plan, stage).await;
    }
    let mut file = BufWriter::new(
        File::create(stage.join(
            if plan.is_html() {
                "index.html"
            } else {
                "main.typ"
            },
        ))
        .await?,
    );
    if plan.is_html() {
        html::begin(&mut file, plan).await?;
    } else {
        typst::begin(&mut file, plan, &[]).await?;
    }
    let style = if plan.is_html() {
        None
    } else {
        Some(super::typst_entry::EntryStyle::read(plan).await?)
    };
    let mut diagrams = false;
    let mut entries = Entries::new(plan).await?;
    let mut previous = None;
    while let Some(entry) = entries.next(plan).await? {
        diagrams |= super::diagram_notes::contains(&entry.body, &entry.format);
        if entry.first && previous.is_some() {
            if plan.is_html() {
                html::close(&mut file).await?;
            } else {
                typst::close(&mut file).await?;
            }
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        let markdown = if entry.format == "text/markdown" {
            Some(
                Markdown::parse(
                    &entry.body,
                    plan,
                    &anchor,
                    &entry.fragment,
                    entry.depth,
                )
                .await?,
            )
        } else {
            None
        };
        if plan.is_html() {
            html::entry(
                &mut file,
                plan,
                &entry,
                &anchor,
                markdown.as_ref(),
                entries.appendix,
            )
            .await?;
        } else {
            super::typst_entry::entry(
                &mut file,
                plan,
                &entry,
                &anchor,
                markdown.as_ref(),
                (
                    entries.appendix,
                    style.as_ref().expect("Typst entry style"),
                ),
                &[],
            )
            .await?;
        }
        previous = Some(entry.placement.clone());
    }
    if plan.is_html() {
        if previous.is_some() {
            html::close(&mut file).await?;
        }
        let title = format!(
            "{}. Quality issues",
            super::appendix::letter(entries.appendix + 1)
        );
        super::quality::html_titled(
            &mut file,
            &plan.quality,
            &title,
            &plan.quality_evidence,
        )
        .await?;
        let count = entries.appendix + u32::from(!plan.quality.is_empty());
        plan.provenance
            .html(
                &mut file,
                &format!(
                    "{}. Document provenance",
                    super::appendix::letter(count + 1)
                ),
            )
            .await?;
        super::diagram_notes::append_html(&mut file, diagrams).await?;
        html::end(&mut file, false).await?;
    } else {
        typst::end(&mut file, previous.is_some()).await?;
        super::diagram_notes::append_typst(&mut file, diagrams).await?;
    }
    file.flush().await?;
    Ok(plan.quality.clone())
}

pub(in crate::publication::renderers) async fn write_typst(
    plan: &Plan,
    stage: &Path,
    diagnostics: &[crate::publication::core::diagnostics::Diagnostic],
    site: Option<&dyn super::site_links::SiteLinks>,
) -> Result<()> {
    let mut file = BufWriter::new(File::create(stage.join("main.typ")).await?);
    typst::begin(&mut file, plan, diagnostics).await?;
    let style = super::typst_entry::EntryStyle::read(plan).await?;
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
    let mut headings = super::companion_headings::CompanionHeadings::default();
    let contents = if site.is_some() {
        CompanionContents::read(plan).await?
    } else {
        CompanionContents::default()
    };
    while let Some(mut entry) = entries.next(plan).await? {
        if let Some(catalog) = site &&
            entry.contents == Contents::All
        {
            entry.contents =
                contents.for_page(&catalog.owner(&entry.fragment)?);
        }
        diagrams |= class_diagrams &&
            super::diagram_notes::contains(&entry.body, &entry.format);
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
                super::class_diagram::omit(&mut markdown.events);
            }
            if site.is_some() {
                entry.title_anchor =
                    headings.apply(plan, &entry, &mut markdown).await?;
            }
            if entry.legal {
                markdown.events = super::legal_text::paragraphs(
                    std::mem::take(&mut markdown.events),
                );
            }
            Some(markdown)
        } else {
            None
        };
        super::typst_entry::entry(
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
    super::quality::typst(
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
                crate::publication::core::diagnostics::Severity::Error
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
                    super::markup::quote(&error.code),
                    super::markup::quote(&format!(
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
    super::diagram_notes::append_typst(&mut file, diagrams && diagram_note)
        .await?;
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
