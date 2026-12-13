use {
    super::{
        companion_contents::Contents,
        model::{Plan, node, title},
    },
    anyhow::{Result, ensure},
    oxrdf::NamedNode,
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
