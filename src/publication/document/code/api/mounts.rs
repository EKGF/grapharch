//! Compose imported routers using collected module identities, not source I/O.
use {
    super::*,
    std::collections::{BTreeMap, BTreeSet},
};
type Mounts = BTreeMap<String, Vec<(String, String)>>; // bounded: MAX_PAGES mount edges.
fn expanded(
    route: &str,
    prefix: &str,
    index: &Index,
    mounts: &Mounts,
    symbols: &BTreeMap<String, String>,
    active: &mut BTreeSet<String>,
    output: &mut Vec<Node>,
    bytes: &mut usize,
) -> Result<()> {
    anyhow::ensure!(
        active.len() < 64 && active.insert(route.into()),
        "cyclic or excessively nested imported API router {route}"
    );
    for child in index.children.get(route).into_iter().flatten() {
        let node = &index.nodes[child];
        if node.kind != "operation" {
            continue
        }
        anyhow::ensure!(
            output.len() < super::super::MAX_PAGES,
            "mounted API operations exceed Code page budget"
        );
        let (method, path) = node.name.split_once(' ').ok_or_else(|| {
            anyhow::anyhow!("operation requires method and path")
        })?;
        *bytes += node.listing.len() + node.name.len() + node.route.len();
        anyhow::ensure!(
            *bytes <= super::super::MAX_BYTES,
            "expanded API metadata exceeds Code budget"
        );
        let mut node = node.clone();
        node.name = format!("{method} {prefix}{path}");
        output.push(node);
    }
    for (symbol, mount) in mounts.get(route).into_iter().flatten() {
        if let Some(target) = symbols.get(symbol) {
            expanded(
                target,
                &format!("{prefix}{mount}"),
                index,
                mounts,
                symbols,
                active,
                output,
                bytes,
            )?;
        }
    }
    active.remove(route);
    Ok(())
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
    let mut count = 0;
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
                continue
            };
            let mut operations = Vec::new(); // bounded: MAX_PAGES through expanded().
            let mut active = BTreeSet::from([owner.clone()]);
            let mut expanded_bytes = 0;
            expanded(
                target,
                prefix,
                index,
                &mounts,
                &symbols,
                &mut active,
                &mut operations,
                &mut expanded_bytes,
            )?;
            for mut node in operations {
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
