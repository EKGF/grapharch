//! Publication of recorded BookPlans, with immutable prepared compiler jobs.
mod compilation;
use {
    super::{book_pool::BookPool, book_worker},
    crate::publication::{
        core::{
            diagnostics::{Diagnostic, Severity},
            view::RevisionView,
        },
        renderers::engine::{
            content::Entries,
            markup::{Markdown, html_escape},
            model::Plan,
            specification::{
                metadata,
                pages::{
                    BookContext,
                    Catalog,
                    {self},
                },
            },
            typst,
        },
    },
    anyhow::{Result, ensure},
    async_fs_io::AsyncFile as File,
    serde::{Deserialize, Serialize},
    sha2::{Digest, Sha256},
    std::{
        collections::{HashMap, HashSet},
        path::Path,
    },
    tokio::io::{AsyncWriteExt, BufWriter},
};
#[derive(Serialize, Deserialize)]
struct Book {
    id:           String,
    plan:         String,
    title:        String,
    html:         String,
    source:       String,
    pdf:          Option<String>,
    status:       String,
    reused:       bool,
    digest:       String,
    pdf_digest:   Option<String>,
    module:       bool,
    #[serde(skip)]
    source_bytes: usize,
    #[serde(skip)]
    root:         usize,
    #[serde(skip)]
    members:      HashSet<usize>,
}
#[derive(Serialize, Deserialize)]
struct Inventory {
    version:  u32,
    revision: String,
    books:    Vec<Book>,
}
async fn books(plan: &Plan, catalog: &Catalog) -> Result<Vec<Book>> {
    let view =
        RevisionView::new(plan.dataset.clone(), plan.handle.snapshot.clone());
    let mut rows = view.objects(&plan.handle.id, "bookPlan").await?;
    let mut books = Vec::new();
    let mut owned = HashSet::new();
    while let Some(row) = rows.next().await? {
        ensure!(
            books.len() <
                crate::publication::core::family_limits::SPECIFICATION_PAGES,
            "bookshelf exceeds book budget"
        );
        let oxrdf::Term::NamedNode(book) = &row["value"] else {
            anyhow::bail!("book plan must be an IRI")
        };
        ensure!(
            view.has_type(book, "BookPlan").await?,
            "missing book plan declaration"
        );
        let root = view.node(book, "bookRoot").await?;
        let root = *catalog
            .placements
            .get(root.as_str())
            .ok_or_else(|| anyhow::anyhow!("book root not selected"))?;
        let mut rows = view.objects(book, "bookPlacement").await?;
        let mut members = HashSet::new();
        while let Some(row) = rows.next().await? {
            let oxrdf::Term::NamedNode(placement) = &row["value"] else {
                anyhow::bail!("book placement must be an IRI")
            };
            let page = *catalog.placements.get(placement.as_str()).ok_or_else(
                || anyhow::anyhow!("book placement not selected"),
            )?;
            ensure!(
                page != 0 && owned.insert(page),
                "book placements overlap or include family front matter"
            );
            members.insert(page);
        }
        ensure!(members.contains(&root), "book omits its root");
        let subject = view.node(book, "bookSubject").await?;
        let route =
            crate::publication::core::dataset::identity("book-route", &[
                plan.target.as_str(),
                subject.as_str(),
            ]);
        let hash = route.as_str().rsplit(':').next().unwrap();
        books.push(Book {
            id: subject.as_str().into(),
            plan: book.as_str().into(),
            title: catalog.pages[root].title.clone(),
            html: catalog.pages[root].route.path(),
            source: format!("book-{hash}.typ"),
            pdf: None,
            status: "pending".into(),
            reused: false,
            digest: String::new(),
            pdf_digest: None,
            module: catalog.pages[root].kind == "module",
            root,
            source_bytes: 0,
            members,
        });
    }
    ensure!(
        !books.is_empty(),
        "resolved bookshelf has no book plans"
    );
    books.sort_by(|a, b| (&a.title, &a.id).cmp(&(&b.title, &b.id)));
    Ok(books)
}
pub(in crate::publication::renderers) fn compiler_digest() -> String {
    let mut hash = Sha256::new();
    hash.update(include_str!("../engine/compile_engine.rs"));
    hash.update(include_str!("../engine/pdf_standard.rs"));
    hash.update(include_str!("../../../../Cargo.lock"));
    for bytes in crate::publication::renderers::engine::fonts::EMBEDDED {
        hash.update(bytes);
    }
    hex::encode(hash.finalize())
}
async fn file_hash(path: &Path, limit: u64) -> Result<String> {
    use tokio::io::AsyncReadExt;
    let meta = async_fs_io::symlink_metadata(path).await?;
    ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= limit,
        "invalid or oversized book artifact"
    );
    let mut file = File::open(path).await?;
    // Fixed heap allocation: never embed a 64 KiB buffer in every parent async
    // future.
    let mut buf = vec![0u8; 65536];
    let mut hash = Sha256::new();
    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hex::encode(hash.finalize()))
}
async fn old_inventory(directory: &Path) -> Result<HashMap<String, Book>> {
    let manifest = directory.join("manifest.yaml");
    if !async_fs_io::try_exists(&manifest).await? {
        return Ok(HashMap::new());
    }
    let manifest: crate::publication::renderers::engine::model::PublicationManifest = serde_yaml::from_slice(
        &async_fs_io::read_bounded(
            manifest,
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
        )
        .await?,
    )?;
    if !manifest.files.iter().any(|f| f == "books.json") {
        return Ok(HashMap::new());
    }
    let path = directory.join("books.json");
    ensure!(
        async_fs_io::metadata(&path).await?.len() <=
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES
                as u64,
        "book inventory exceeds byte budget"
    );
    let inventory: Inventory = serde_json::from_slice(
        &async_fs_io::read_bounded(
            path,
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
        )
        .await?,
    )?;
    ensure!(
        inventory.version == 1 &&
            inventory.books.len() <=
                crate::publication::core::family_limits::SPECIFICATION_PAGES,
        "invalid book inventory"
    );
    let mut result = HashMap::new();
    for b in inventory.books {
        ensure!(
            result.insert(b.source.clone(), b).is_none(),
            "duplicate cached book identity"
        );
    }
    Ok(result)
}

pub(in crate::publication::renderers) async fn write(
    plan: &Plan,
    stage: &Path,
    directory: &Path,
    policy: crate::publication::core::build_policy::BuildPolicy,
    executable: Option<&Path>,
    jobs: usize,
) -> Result<(Vec<String>, Vec<Diagnostic>)> {
    let catalog = pages::catalog(plan).await?;
    let mut books = books(plan, &catalog).await?;
    let jobs = match plan.source.optional(&plan.target, "pdfWorkers").await? {
        None => jobs,
        Some(oxrdf::Term::Literal(v))
            if v.datatype().as_str() ==
                "http://www.w3.org/2001/XMLSchema#integer" =>
        {
            v.value().parse::<usize>()?
        },
        _ => anyhow::bail!("pdfWorkers must be an xsd:integer"),
    };
    ensure!(
        (1..=8).contains(&jobs),
        "pdfWorkers must be between one and eight"
    );
    let executable = book_worker::executable(executable)?;
    let mut ownership = HashMap::new();
    for (i, b) in books.iter().enumerate() {
        for p in &b.members {
            ensure!(
                ownership.insert(*p, i).is_none(),
                "overlapping book plans"
            );
        }
    }
    let mut files: Vec<String> = Vec::new();
    for b in &books {
        let mut file =
            BufWriter::new(File::create(stage.join(&b.source)).await?);
        file.write_all(
            format!(
                "// Book plan: {}\n// Book subject: {}\n",
                b.plan, b.id
            )
            .as_bytes(),
        )
        .await?;
        typst::begin_book(&mut file, plan, &b.title, &[]).await?;
        file.flush().await?;
        files.push(b.source.clone());
    }
    let style =
        crate::publication::renderers::engine::typst_entry::EntryStyle::read(
            plan,
        )
        .await?;
    let mut active: Option<(usize, BufWriter<File>)> = None;
    let mut opened = vec![false; books.len()];
    let mut diagram_notes = vec![false; books.len()];
    let mut depths = vec![0; books.len()];
    let mut entries = Entries::new(plan).await?;
    while let Some(mut entry) = entries.next(plan).await? {
        let page = catalog.placements[entry.placement.as_str()];
        let Some(&i) = ownership.get(&page) else {
            continue
        };
        diagram_notes[i] |=
            crate::publication::renderers::engine::diagram_notes::contains(
                &entry.body,
                &entry.format,
            );
        if active.as_ref().map(|(book, _)| *book) != Some(i) {
            if let Some((_, mut file)) = active.take() {
                file.flush().await?;
            }
            active = Some((
                i,
                BufWriter::new(
                    async_fs_io::OpenOptions::new()
                        .append(true)
                        .open(stage.join(&books[i].source))
                        .await?,
                ),
            ));
        }
        let file = &mut active.as_mut().unwrap().1;
        let b = &books[i];
        if page == b.root && entry.first {
            depths[i] = entry.depth;
        }
        ensure!(
            depths[i] > 0,
            "book root must precede its chapters"
        );
        let root_module = catalog.pages[b.root].kind == "module";
        let offset = if root_module && page != b.root {
            depths[i]
        } else {
            depths[i] - 1
        };
        entry.depth = entry.depth.checked_sub(offset).ok_or_else(|| {
            anyhow::anyhow!("book chapter lies outside its root")
        })?;
        ensure!(entry.depth > 0, "invalid book chapter depth");
        if entry.first {
            if opened[i] {
                typst::close(file).await?;
            }
            opened[i] = true;
            if root_module && page == b.root {
                entry.kind = "abstract".into();
            } else {
                entry.kind = "section".into();
            }
        }
        let anchor = plan.anchor(&entry.placement, Some(&entry.fragment));
        let mut markdown = if entry.format == "text/markdown" {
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
        if let Some(markdown) = &mut markdown {
            let book_link = |destination: &str| -> Result<String> {
                let Some(id) = destination.strip_prefix('#') else {
                    return Ok(destination.into())
                };
                let page = *catalog.owners.get(id).ok_or_else(|| {
                    anyhow::anyhow!("unresolved book link {id}")
                })?;
                if b.members.contains(&page) {
                    return Ok(destination.into());
                }
                // Book PDFs are published beside the HTML chapters. A PDF
                // reader resolves this relative link against the book's own
                // location, wherever the bookshelf is deployed. The explicit
                // ./ form is also a valid class diagram link.
                Ok(format!(
                    "./{}#{id}",
                    catalog.pages[page].route.path()
                ))
            };
            for event in &mut markdown.events {
                if let pulldown_cmark::Event::Start(
                    pulldown_cmark::Tag::Link { dest_url, .. },
                ) = event
                {
                    *dest_url = book_link(dest_url)?.into();
                }
            }
            markdown.events =
                crate::publication::renderers::engine::class_diagram::resolve(
                    std::mem::take(&mut markdown.events),
                    book_link,
                )?;
        }
        crate::publication::renderers::engine::typst_entry::entry(
            file,
            plan,
            &entry,
            &anchor,
            markdown.as_ref(),
            (0, &style),
            &[],
        )
        .await?;
    }
    if let Some((_, mut file)) = active.take() {
        file.flush().await?;
    }
    for (i, b) in books.iter().enumerate() {
        let mut file = BufWriter::new(
            async_fs_io::OpenOptions::new()
                .append(true)
                .open(stage.join(&b.source))
                .await?,
        );
        typst::end(&mut file, opened[i]).await?;
        if plan.show_pdf_provenance().await? {
            plan.provenance.typst(&mut file, None).await?;
        }
        crate::publication::renderers::engine::diagram_notes::append_typst(
            &mut file,
            diagram_notes[i],
        )
        .await?;
        file.flush().await?;
    }
    let previous = old_inventory(directory).await?;
    let compiler = compiler_digest();
    let mut pending = Vec::new();
    // Shared assets are immutable, verified KG assets. Include every retained
    // asset in the cache key; this safely invalidates books on asset changes.
    let mut asset_parts = Vec::new();
    let mut assets = plan.assets().await?;
    while let Some(row) = assets.next().await? {
        ensure!(
            asset_parts.len() < 256,
            "book asset budget exceeded"
        );
        let oxrdf::Term::NamedNode(asset) = &row["asset"] else {
            anyhow::bail!("asset must be named")
        };
        let route = plan.source.text(asset, "route").await?;
        asset_parts.push((
            asset.as_str().to_owned(),
            route.clone(),
            file_hash(
                &stage.join(route),
                crate::publication::core::image_assets::MAX_IMAGE_BYTES as u64,
            )
            .await?,
        ));
    }
    asset_parts.sort();
    let mut asset_hash = Sha256::new();
    for (id, route, hash) in asset_parts {
        asset_hash.update(id);
        asset_hash.update(route);
        asset_hash.update(hash);
    }
    let assets = hex::encode(asset_hash.finalize());
    for (i, b) in books.iter_mut().enumerate() {
        let source = stage.join(&b.source);
        ensure!(
            async_fs_io::metadata(&source).await?.len() <=
                crate::publication::core::family_limits::TYPST_SOURCE_BYTES,
            "book source exceeds compilation budget"
        );
        let mut hash = Sha256::new();
        hash.update(&compiler);
        hash.update(&assets);
        let text = async_fs_io::read_string_bounded(
            &source,
            crate::publication::core::family_limits::TYPST_SOURCE_BYTES
                as usize,
        )
        .await?;
        b.source_bytes = text.len();
        for line in text.lines() {
            if !line.starts_with("// Revision:") &&
                !line.starts_with("// Book plan:")
            {
                hash.update(line);
                hash.update(b"\n");
            }
        }
        b.digest = hex::encode(hash.finalize());
        if let Some(old) = previous
            .get(&b.source)
            .filter(|old| old.digest == b.digest && old.status == "ready")
        {
            let pdf = old.pdf.as_ref().ok_or_else(|| {
                anyhow::anyhow!("ready cached book has no PDF")
            })?;
            ensure!(
                pdf == &b.source.replace(".typ", ".pdf"),
                "invalid cached PDF route"
            );
            let digest = file_hash(
                &directory.join(pdf),
                crate::publication::core::family_limits::ARTIFACT_BYTES,
            )
            .await?;
            ensure!(
                old.pdf_digest.as_ref() == Some(&digest),
                "cached book PDF checksum mismatch for {}",
                b.id
            );
            async_fs_io::copy(directory.join(pdf), stage.join(pdf)).await?;
            b.pdf = Some(pdf.clone());
            b.pdf_digest = Some(digest);
            b.status = "ready".into();
            b.reused = true;
        } else {
            pending.push(i);
        }
    }
    pending.sort_by(|a, b| {
        books[*b]
            .source_bytes
            .cmp(&books[*a].source_bytes)
            .then(a.cmp(b))
    });
    tracing::info!(
        books = books.len(),
        workers = jobs,
        reused = books.len() - pending.len(),
        pending = pending.len(),
        "book PDF jobs prepared"
    );
    // Pin one executable image for this generation. Package upgrades or a
    // development rebuild must not change compilers halfway through a book set.
    let (pinned_worker, preparation_error) = if !pending.is_empty() {
        match book_worker::pin(&executable, stage, &compiler).await {
            Ok(worker) => (Some(worker), None),
            Err(error) => (None, Some(format!("{error:#}"))),
        }
    } else {
        (None, None)
    };
    let mut pool = BookPool::new(
        pinned_worker.clone().unwrap_or(executable),
        stage.to_owned(),
        compiler.clone(),
        preparation_error,
        jobs,
    );
    let mut diagnostics = Vec::new();
    // The pool is drained on every path, so no worker still holds files in
    // the stage when this returns or when the publisher removes the stage.
    let compiled = async {
        let mut next = 0;
        while next < pending.len() || !pool.is_idle() {
            while next < pending.len() && pool.has_capacity() {
                let i = pending[next];
                next += 1;
                pool.start(i, books[i].source.clone());
            }
            let (i, result) = pool.next().await?;
            books[i]
                .record_compilation(stage, result, policy, &mut diagnostics)
                .await?;
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    pool.drain().await?;
    compiled?;
    if let Some(worker) = pinned_worker {
        crate::publication::renderers::engine::file_release::FileRelease::platform()
            .remove_file(&worker)
            .await?;
    }
    let mut total_pdf_bytes = 0u64;
    for book in &books {
        if let Some(pdf) = &book.pdf {
            total_pdf_bytes = total_pdf_bytes
                .checked_add(
                    async_fs_io::metadata(stage.join(pdf)).await?.len(),
                )
                .ok_or_else(|| {
                    anyhow::anyhow!("book PDF byte count overflow")
                })?;
        }
    }
    ensure!(
        total_pdf_bytes <=
            crate::publication::core::family_limits::RETAINED_ASSET_BYTES,
        "bookshelf PDFs exceed total byte budget"
    );
    let mut contexts = HashMap::new();
    let mut search_by_page: HashMap<&str, Vec<&pages::SearchEntry>> =
        HashMap::new();
    for entry in &catalog.search {
        let route = entry
            .href
            .split_once('#')
            .ok_or_else(|| anyhow::anyhow!("search entry lacks anchor"))?
            .0;
        search_by_page.entry(route).or_default().push(entry);
    }

    for b in &books {
        let search = b.source.replace(".typ", "-search.json");
        let mut members = b.members.iter().copied().collect::<Vec<_>>();
        members.sort();
        let contents =
            std::sync::Arc::new(pages::book_contents(&catalog, &members)?);
        let search_entries: Vec<_> = members
            .iter()
            .flat_map(|p| {
                search_by_page
                    .get(catalog.pages[*p].route.path().as_str())
                    .into_iter()
                    .flatten()
                    .copied()
            })
            .collect();
        async_fs_io::write_bytes(
            stage.join(&search),
            (serde_json::to_vec(&search_entries)?).as_ref(),
        )
        .await?;
        files.push(search.clone());
        if let Some(pdf) = &b.pdf {
            files.push(pdf.clone());
        }
        for p in &b.members {
            contexts.insert(*p, BookContext {
                title:    b.title.clone(),
                route:    catalog.pages[b.root].route.clone(),
                pdf:      b.pdf.clone(),
                contents: contents.clone(),
                search:   search.clone(),
            });
        }
    }
    let (page_files, mut page_diagnostics) =
        pages::write_catalog(plan, stage, &catalog, Some(&contexts)).await?;
    files.extend(page_files);
    diagnostics.append(&mut page_diagnostics);
    catalogue(plan, stage, &catalog, &books, &diagnostics).await?;
    files.push("index.html".into());
    let inventory = Inventory {
        version: 1,
        revision: plan.revision.as_str().into(),
        books,
    };
    let bytes = serde_json::to_vec(&inventory)?;
    ensure!(
        bytes.len() <=
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
        "books inventory exceeds byte budget"
    );
    async_fs_io::write_bytes(stage.join("books.json"), (bytes).as_ref())
        .await?;
    files.push("books.json".into());
    files.sort();
    files.dedup();
    Ok((files, diagnostics))
}
async fn catalogue(
    plan: &Plan,
    stage: &Path,
    catalog: &Catalog,
    books: &[Book],
    diagnostics: &[Diagnostic],
) -> Result<()> {
    let header = metadata::header(plan).await?;
    let accent = header.color.clone();
    let header = pages::page_header(&header.html, &plan.title, None)?;
    let mut html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta \
         name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><meta \
         name=\"grapharch-revision\" content=\"{}\"><title>{}</title><link \
         rel=\"stylesheet\" href=\"style.css\"></head><body \
         class=\"bookshelf\" \
         style=\"--authority-color:{accent}\"><main>{header}<nav id=\"toc\" \
         class=\"catalogue-tools\" \
         data-search-index=\"search-index.json\"><div \
         class=\"toc-tools\"><button type=\"button\" data-search-open \
         aria-haspopup=\"dialog\" aria-controls=\"spec-search\">Search this \
         bookshelf <kbd>Ctrl K</kbd></button></div></nav><h2>Module \
         books</h2><p>Choose a book to read its specification or download its \
         PDF.</p>",
        html_escape(plan.revision.as_str()),
        html_escape(&plan.title)
    );
    let mut shelves: std::collections::BTreeMap<Option<usize>, Vec<&Book>> =
        std::collections::BTreeMap::new();
    for b in books.iter().filter(|b| b.module) {
        shelves
            .entry(catalog.pages[b.root].parent)
            .or_default()
            .push(b);
    }
    for (parent, books) in shelves {
        if let Some(parent) = parent {
            let series = &catalog.pages[parent];
            html.push_str(&format!(
                "<section class=\"book-shelf\"><h3><a href=\"{}\">{}</a></h3>",
                html_escape(&series.route.path()),
                html_escape(&series.title)
            ));
        } else {
            html.push_str(
                "<section class=\"book-shelf\"><h3>Independent module \
                 books</h3>",
            );
        }
        html.push_str("<div class=\"book-grid\">");
        for b in books {
            card(&mut html, b);
        }
        html.push_str("</div></section>");
    }
    html.push_str(
        "<details class=\"additional-books\"><summary>Additional \
         ontologies</summary><p>These ontologies have no selected module \
         book. They remain available as individual books.</p><div \
         class=\"book-grid\">",
    );
    for b in books.iter().filter(|b| !b.module) {
        card(&mut html, b);
    }
    html.push_str(
        "</div></details><section><h2>Book series</h2><div \
         class=\"series-list\">",
    );
    for (i, p) in catalog
        .pages
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == "module")
    {
        if !books.iter().any(|b| b.root == i) {
            html.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                html_escape(&p.route.path()),
                html_escape(&p.title)
            ));
        }
    }
    html.push_str(&format!(
        "</div></section><footer>{}</footer></main></body></html>",
        crate::publication::renderers::engine::credit::html()
    ));
    let mut publication_details = String::new();
    for predicate in [
        "http://purl.org/dc/terms/description",
        "http://www.w3.org/2000/01/rdf-schema#comment",
    ] {
        if let Some(value) = plan
            .source
            .optional_by(
                &plan.target,
                &oxrdf::NamedNode::new_unchecked(predicate),
            )
            .await?
        {
            let oxrdf::Term::Literal(value) = value else {
                anyhow::bail!("publication description must be literal")
            };
            publication_details
                .push_str(&format!("<p>{}</p>", html_escape(value.value())));
        }
    }
    publication_details.push_str("<nav aria-label=\"Publication details\">");
    for (i, p) in catalog
        .pages
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == "section")
    {
        if i != 0 {
            publication_details.push_str(&format!(
                "<p><a href=\"{}\">{}</a></p>",
                html_escape(&p.route.path()),
                html_escape(&p.title)
            ));
        }
    }
    publication_details.push_str("</nav>");
    let mut details = format!(
        "<details><summary>About this \
         publication</summary>{publication_details}</details>"
    );
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity < Severity::Error)
        .cloned()
        .collect::<Vec<_>>(); // bounded: the publication diagnostic limit is 1024.
    let mut quality_html = Vec::new(); // bounded: the same diagnostic and message budgets as the shared report.
    crate::publication::renderers::engine::quality::html(
        &mut quality_html,
        &warnings,
        &plan.quality_evidence,
    )
    .await?;
    details.push_str(std::str::from_utf8(&quality_html)?);
    let errors = diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic.severity, Severity::Error))
        .collect::<Vec<_>>(); // bounded: the publication diagnostic limit is 1024.
    if !errors.is_empty() {
        details.push_str(
            "<section id=\"publication-diagnostics\"><h2>Publication \
             diagnostics</h2><ol>",
        );
        for error in errors {
            details.push_str(&format!(
                "<li><strong>{}</strong>: \
                 {}<details><summary>Details</summary><pre>{}</pre></\
                 details></li>",
                html_escape(&error.reference),
                html_escape(&error.code),
                html_escape(&error.message)
            ));
        }
        details.push_str("</ol></section>");
    }
    html = html.replace("<footer>", &format!("{details}<footer>"));
    let controls = include_str!("../engine/specification/search.html").replace(
        "Search this specification",
        "Search this bookshelf",
    );
    html = html.replace(
        "</body>",
        &format!(
            "{controls}<script>{}</script></body>",
            include_str!("../engine/specification/sidebar.js")
        ),
    );
    async_fs_io::write_bytes(stage.join("index.html"), (html).as_ref()).await?;
    Ok(())
}
fn card(html: &mut String, b: &Book) {
    html.push_str(&format!(
        "<article class=\"book-card\"><a class=\"book-cover\" \
         href=\"{}\"><span>Ontology specification</span><h3>{}</h3></a><div \
         class=\"book-actions\"><a href=\"{}\">Open book</a>",
        html_escape(&b.html),
        html_escape(&b.title),
        html_escape(&b.html)
    ));
    if let Some(pdf) = &b.pdf {
        html.push_str(&format!(
            "<a href=\"{}\" type=\"application/pdf\">↓ PDF</a>",
            html_escape(pdf)
        ));
    } else {
        html.push_str(
            "<strong class=\"book-error\">PDF generation failed</strong>",
        );
    }
    html.push_str("</div></article>");
}

pub(in crate::publication::renderers) async fn manifest_books(
    plan: &Plan,
    stage: &Path,
) -> Result<Vec<crate::publication::renderers::engine::BookPublication>> {
    let bytes = async_fs_io::read_bounded(
        stage.join("books.json"),
        crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
    )
    .await?;
    ensure!(
        bytes.len() <=
            crate::publication::core::family_limits::REFERENCE_INDEX_BYTES,
        "book inventory exceeds byte budget"
    );
    let inventory: Inventory = serde_json::from_slice(&bytes)?;
    ensure!(
        inventory.version == 1 && inventory.revision == plan.revision.as_str(),
        "book inventory does not match pinned revision"
    );
    Ok(inventory
        .books
        .into_iter()
        .map(|b| {
            crate::publication::renderers::engine::BookPublication {
                plan:       b.plan,
                subject:    b.id,
                html:       b.html,
                pdf:        b.pdf,
                status:     b.status,
                reused:     b.reused,
                digest:     b.digest,
                pdf_digest: b.pdf_digest,
            }
        })
        .collect())
}
