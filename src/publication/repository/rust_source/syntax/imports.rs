//! Preserve use-tree aliases, including grouped and renamed imports.
use super::*;
pub(super) fn read(
    item: &syn::ItemUse,
    tree: &syn::UseTree,
    prefix: &str,
    out: &mut Vec<ItemFact>,
    depth: usize,
) -> Result<()> {
    ensure!(
        depth <= MAX_INLINE_DEPTH,
        "Rust import nesting exceeds {MAX_INLINE_DEPTH}"
    );
    let mut leaf = |name: String, path: String| {
        out.push(ItemFact::new(
            name,
            "import",
            item.use_token,
            &item.vis,
            &item.attrs,
            path,
        ))
    };
    match tree {
        syn::UseTree::Path(path) => {
            read(
                item,
                &path.tree,
                &format!("{prefix}{}::", path.ident.unraw()),
                out,
                depth + 1,
            )?
        },
        syn::UseTree::Name(name) if name.ident == "self" => {
            let path = prefix.trim_end_matches("::");
            leaf(
                path.rsplit("::").next().unwrap_or(path).into(),
                path.into(),
            );
        },
        syn::UseTree::Name(name) => {
            leaf(
                name.ident.unraw().to_string(),
                format!("{prefix}{}", name.ident.unraw()),
            )
        },
        syn::UseTree::Rename(rename) => {
            leaf(
                rename.rename.unraw().to_string(),
                format!("{prefix}{}", rename.ident.unraw()),
            )
        },
        syn::UseTree::Glob(_) => {
            leaf("*".into(), prefix.trim_end_matches("::").into())
        },
        syn::UseTree::Group(group) => {
            for tree in &group.items {
                read(item, tree, prefix, out, depth + 1)?;
            }
        },
    }
    Ok(())
}
