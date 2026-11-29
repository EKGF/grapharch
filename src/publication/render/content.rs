use {
    super::{
        html,
        markup::Markdown,
        model::{Plan, node, title},
        typst,
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
    std::path::Path,
    tokio::{
        fs::File,
        io::{AsyncWriteExt, BufWriter},
    },
};

const MAX_ENTRIES: u64 = crate::publication::limits::PUBLICATION_ENTRIES;
const MAX_CONTENT_BYTES: u64 =
    crate::publication::limits::PUBLICATION_CONTENT_BYTES;

pub(super) struct Entry {
    pub fragment:  NamedNode,
    pub placement: NamedNode,
    pub title:     String,
    pub kind:      String,
    pub body:      String,
    pub format:    String,
    pub first:     bool,
    pub depth:     usize,
}

pub(super) struct Entries {
    rows:         crate::publication::dataset::Rows,
    previous:     Option<NamedNode>,
    count:        u64,
    bytes:        u64,
    depths:       std::collections::HashMap<NamedNode, usize>,
    pub appendix: u32,
    quality:      bool,
    // bounded: at most two omitted generated section roles.
    omitted:      Vec<&'static str>,
}

impl Entries {
    pub async fn new(plan: &Plan) -> Result<Self> {
        Ok(Self {
            rows:     plan.entries().await?,
            previous: None,
            count:    0,
            bytes:    0,
            depths:   Default::default(),
            appendix: 0,
            quality:  true,
            omitted:  Vec::new(),
        })
    }

    /// Entries for a PDF edition, which omits inline quality warnings when the
    /// profile turns its quality appendix off.
    pub async fn for_pdf(plan: &Plan) -> Result<Self> {
        let mut entries = Self::new(plan).await?;
        entries.quality = plan.profile_flag("qualityAppendix").await?;
        use crate::publication::ontology_family::arrangement::{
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
        let kind = plan.section_kind(&placement).await?;
        let depth = if first {
            let depth = match plan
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
                    anyhow::bail!("parentPlacement must identify a placement")
                },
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
        let entry = Entry {
            depth,
            format: plan.source.text(&fragment, "format").await?,
            title: title(&plan.source, component).await?,
            fragment,
            placement: placement.clone(),
            body,
            kind,
            first,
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

pub(super) async fn write(
    plan: &Plan,
    stage: &Path,
    mode: crate::publication::diagnostics::FailureMode,
) -> Result<Vec<crate::publication::diagnostics::Diagnostic>> {
    if plan.renderer == crate::publication::Renderer::Typst {
        write_typst(plan, stage, &plan.quality, None).await?;
        return Ok(plan.quality.clone());
    }
    if plan.renderer == crate::publication::Renderer::Specification {
        return super::specification::write(plan, stage, mode).await;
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
        Some(typst::EntryStyle::read(plan).await?)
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
            typst::entry(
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
        let title = format!("{}. Quality issues", letter(entries.appendix + 1));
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
                &format!("{}. Document provenance", letter(count + 1)),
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

pub(super) async fn write_typst(
    plan: &Plan,
    stage: &Path,
    diagnostics: &[crate::publication::diagnostics::Diagnostic],
    site: Option<&super::website::Catalog>,
) -> Result<()> {
    let mut file = BufWriter::new(File::create(stage.join("main.typ")).await?);
    typst::begin(&mut file, plan, diagnostics).await?;
    let style = typst::EntryStyle::read(plan).await?;
    let body_numbering = typst::body_numbering(plan).await?;
    let mut diagrams = false;
    let mut entries = Entries::for_pdf(plan).await?;
    let quality = plan.profile_flag("qualityAppendix").await?;
    let diagram_note = plan.profile_flag("diagramNote").await?;
    let class_diagrams = plan.profile_flag("classDiagrams").await?;
    let mut open = false;
    let mut main_started = false;
    while let Some(entry) = entries.next(plan).await? {
        diagrams |= class_diagrams &&
            super::diagram_notes::contains(&entry.body, &entry.format);
        if entry.first {
            if open {
                typst::close(&mut file).await?;
            }
            if entry.kind == "section" && !main_started {
                file.write_all(body_numbering.as_bytes()).await?;
                file.write_all(b"#counter(heading).update(0)\n").await?;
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
            Some(markdown)
        } else {
            None
        };
        typst::entry(
            &mut file,
            plan,
            &entry,
            &anchor,
            markdown.as_ref(),
            (entries.appendix, &style),
            diagnostics,
        )
        .await?;
    }
    typst::end(&mut file, open).await?;
    super::quality::typst(
        &mut file,
        if quality { &plan.quality } else { &[] },
        entries.appendix,
        &plan.quality_evidence,
    )
    .await?;
    let errors = diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.severity,
                crate::publication::diagnostics::Severity::Error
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
    if plan.show_pdf_provenance().await? {
        plan.provenance
            .typst(
                &mut file,
                Some(
                    entries.appendix +
                        u32::from(quality && !plan.quality.is_empty()),
                ),
            )
            .await?;
    }
    super::diagram_notes::append_typst(&mut file, diagrams && diagram_note)
        .await?;
    file.flush().await?;
    Ok(())
}

pub(super) fn letter(mut number: u32) -> String {
    let mut output = String::new();
    while number > 0 {
        number -= 1;
        output.insert(0, (b'A' + (number % 26) as u8) as char);
        number /= 26;
    }
    output
}

pub(super) fn code_language(format: &str) -> Result<&'static str> {
    match format {
        "text/plain" => Ok("text"),
        "application/ld+json" | "application/json" => Ok("json"),
        "application/sparql-query" => Ok("sparql"),
        "application/n-triples" | "text/turtle" => Ok("text"),
        _ => anyhow::bail!("unsupported fragment format {format}"),
    }
}

/// Number the report after the selected appendix placements, across pages.
pub(super) async fn quality_appendix_title(plan: &Plan) -> Result<String> {
    generated_appendix_title(plan, "Quality issues", 0).await
}

/// Closing provenance follows authored appendices and the optional quality
/// report.
pub(super) async fn provenance_appendix_title(plan: &Plan) -> Result<String> {
    generated_appendix_title(
        plan,
        "Document provenance",
        u32::from(!plan.quality.is_empty()),
    )
    .await
}

async fn generated_appendix_title(
    plan: &Plan,
    title: &str,
    preceding_generated: u32,
) -> Result<String> {
    let entries = crate::publication::dataset::Dataset::logical_pattern(
        &plan.handle.snapshot,
        &format!(
            "{} {} ?entry . ?entry {} ?placement",
            plan.handle.id,
            crate::publication::term("entry"),
            crate::publication::term("placement")
        ),
        0,
    );
    let kinds = plan.source.pattern(
        &format!(
            "?placement {} \"appendix\"",
            crate::publication::term("sectionKind")
        ),
        1,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT (COUNT(DISTINCT ?placement) AS ?count) WHERE {{ {entries} \
             {kinds} }}"
        ))
        .await?;
    let row = rows
        .next()
        .await?
        .ok_or_else(|| anyhow::anyhow!("appendix count missing"))?;
    let oxrdf::Term::Literal(value) = &row["count"] else {
        anyhow::bail!("appendix count must be a literal")
    };
    let count = value.value().parse::<u32>()?;
    ensure!(
        rows.next().await?.is_none(),
        "appendix count must be singular"
    );
    let next = count
        .checked_add(1 + preceding_generated)
        .ok_or_else(|| anyhow::anyhow!("appendix count overflow"))?;
    Ok(format!("{}. {title}", letter(next)))
}
