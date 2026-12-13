//! Compose imported routers using collected module identities, not source I/O.
use {
    super::*,
    std::collections::{BTreeMap, BTreeSet},
};
type Mounts = BTreeMap<String, Vec<(String, String)>>; // bounded: MAX_PAGES mount edges.
struct Expansion<'a> {
    index:   &'a Index,
    mounts:  &'a Mounts,
    symbols: &'a BTreeMap<String, String>,
}
#[derive(Default)]
struct ExpansionState {
    active: BTreeSet<String>,
    nodes:  Vec<Node>,
    bytes:  usize,
} // bounded: MAX_PAGES and MAX_BYTES.
impl Expansion<'_> {
    fn run(
        &self,
        route: &str,
        prefix: &str,
        state: &mut ExpansionState,
    ) -> Result<()> {
        anyhow::ensure!(
            prefix.len() <= 8192,
            "API mount path exceeds 8192 byte budget"
        );
        anyhow::ensure!(
            state.active.len() < 64 && state.active.insert(route.into()),
            "cyclic or excessively nested imported API router {route}"
        );
        for child in self.index.children.get(route).into_iter().flatten() {
            let node = &self.index.nodes[child];
            if node.kind != "operation" {
                continue
            }
            anyhow::ensure!(
                state.nodes.len() < super::super::MAX_PAGES,
                "mounted API operations exceed Code page budget"
            );
            state.bytes +=
                node.listing.len() + node.name.len() + node.route.len();
            anyhow::ensure!(
                state.bytes <= super::super::MAX_BYTES,
                "expanded API metadata exceeds Code budget"
            );
            let (method, path) =
                node.name.split_once(' ').ok_or_else(|| {
                    anyhow::anyhow!("operation requires method and path")
                })?;
            let mut node = node.clone();
            node.name = format!("{method} {prefix}{path}");
            state.nodes.push(node);
        }
        for (symbol, mount) in self.mounts.get(route).into_iter().flatten() {
            if let Some(target) = self.symbols.get(symbol) {
                self.run(target, &format!("{prefix}{mount}"), state)?;
            }
        }
        state.active.remove(route);
        Ok(())
    }
}
pub(super) async fn apply(
    view: &RevisionView,
    index: &mut Index,
    overview: &mut String,
) -> Result<()> {
    let pattern = view.pattern(
        &format!(
            "?api a {} ; {} ?symbol ; {} ?key ; {} ?source . OPTIONAL {{ ?api \
             {} ?mount . ?mount {} ?target ; {} ?prefix }}",
            term("Api"),
            term("apiSymbol"),
            term("apiKey"),
            term("sourcePath"),
            term("apiMount"),
            term("apiMountSymbol"),
            term("apiMountPrefix")
        ),
        0,
    );
    let mut rows = view
        .dataset()
        .select(format!(
            "SELECT ?symbol ?source ?key ?target ?prefix WHERE {{ {pattern} \
             }} LIMIT {}",
            super::super::MAX_PAGES + 1
        ))
        .await?;
    let mut symbols = BTreeMap::new(); // bounded: MAX_PAGES API declarations and mount edges.
    let mut mounts = Mounts::new();
    let mut sources = BTreeMap::new(); // bounded: MAX_PAGES and index_bytes.
    let mut count = 0;
    let mut index_bytes = 0usize;
    while let Some(row) = rows.next().await? {
        count += 1;
        anyhow::ensure!(
            count <= super::super::MAX_PAGES,
            "API mount index exceeds Code budget"
        );
        let route = format!(
            "code/api/{}/{}/",
            segment(value(&row, "source")?)?,
            segment(value(&row, "key")?)?
        );
        index_bytes += value(&row, "symbol")?.len() +
            route.len() +
            value(&row, "source")?.len();
        if row.get("target").is_some() {
            index_bytes +=
                value(&row, "target")?.len() + value(&row, "prefix")?.len();
        }
        anyhow::ensure!(
            index_bytes <= super::super::MAX_BYTES,
            "API mount index exceeds metadata budget"
        );
        sources.insert(route.clone(), value(&row, "source")?.to_owned());
        let symbol = value(&row, "symbol")?.to_owned();
        if let Some(previous) = symbols.insert(symbol.clone(), route.clone()) {
            anyhow::ensure!(
                previous == route,
                "ambiguous Python API module identity {symbol}"
            );
        }
        if row.get("target").is_some() {
            mounts.entry(route).or_default().push((
                value(&row, "target")?.into(),
                value(&row, "prefix")?.into(),
            ));
        }
    }
    let mut additions = Vec::new(); // bounded: MAX_PAGES; metadata charged below and on insertion.
    let mut bytes = 0;
    for (owner, edges) in &mounts {
        for (symbol, prefix) in edges {
            let Some(target) = symbols.get(symbol) else {
                let node = index.nodes.get_mut(owner).ok_or_else(|| {
                    anyhow::anyhow!("API mount owner has no page")
                })?;
                writeln!(
                    node.listing,
                    "## Unresolved imported router\n\n{}",
                    inert(&format!(
                        "No collected API declaration matches {symbol}. Mount \
                         prefix {prefix}; no operation paths were guessed."
                    ))
                )?;
                index.issue(
                    owner,
                    crate::publication::core::diagnostics::Diagnostic::new(
                        crate::publication::core::diagnostics::Severity::Warning,
                        "api-unresolved-router",
                        format!(
                            "No collected API declaration matches {symbol}. \
                             Mount prefix {prefix}; no operation paths were \
                             guessed."
                        ),
                        symbol,
                    )
                    .at(
                        crate::publication::core::diagnostics::SourceLocation::file(
                            &sources[owner],
                        ),
                    )
                    .suggest(
                        "Collect the referenced router module or provide an \
                         OpenAPI specification",
                    ),
                )?;
                continue
            };
            let mut state = ExpansionState::default();
            state.active.insert(owner.clone());
            Expansion { index, mounts: &mounts, symbols: &symbols }
                .run(target, prefix, &mut state)?;
            for mut node in state.nodes {
                let (method, path) =
                    node.name.split_once(' ').ok_or_else(|| {
                        anyhow::anyhow!("operation requires method and path")
                    })?;
                node.route = format!(
                    "{owner}{}/{}/",
                    segment(&method.to_ascii_lowercase())?,
                    segment(path)?
                );
                node.parent = Some(owner.clone());
                bytes +=
                    node.listing.len() + node.name.len() + node.route.len();
                anyhow::ensure!(
                    bytes <= super::super::MAX_BYTES &&
                        additions.len() < super::super::MAX_PAGES,
                    "mounted API metadata exceeds Code budget"
                );
                writeln!(
                    overview,
                    "- [{}](<../../{}>) — imported router",
                    PlainText::new(&node.name).prose(),
                    node.route
                )?;
                additions.push(node);
            }
        }
    }
    for node in additions {
        index.insert(node)?;
    }
    Ok(())
}
