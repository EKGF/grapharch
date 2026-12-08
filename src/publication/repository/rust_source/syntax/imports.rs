//! Preserve use-tree aliases, including grouped and renamed imports.
use {
    super::*,
    proc_macro2::TokenStream,
    syn::{
        ItemUse,
        Token,
        UseGroup,
        UseTree,
        braced,
        parse::{ParseStream, Parser},
        punctuated::Punctuated,
        token::Brace,
    },
};

pub(super) fn read_verbatim(
    tokens: &TokenStream,
    out: &mut Vec<ItemFact>,
) -> Result<()> {
    let probe = |input: ParseStream| {
        input.call(Attribute::parse_outer)?;
        input.parse::<Visibility>()?;
        let is_use = input.peek(Token![use]);
        input.parse::<TokenStream>()?;
        Ok(is_use)
    };
    if !probe.parse2(tokens.clone()).unwrap_or(false) {
        return Ok(());
    }

    // Syn preserves grouped uses containing absolute branches as verbatim
    // tokens. Parse their branches with the same syntax as ordinary imports.
    let parse = |input: ParseStream| {
        Ok(ItemUse {
            attrs:         input.call(Attribute::parse_outer)?,
            vis:           input.parse()?,
            use_token:     input.parse()?,
            leading_colon: input.parse()?,
            tree:          grouped_tree(input, 0)?,
            semi_token:    input.parse()?,
        })
    };
    let import = parse.parse2(tokens.clone())?;
    read(&import, &import.tree, "", out, 0)
}

fn grouped_tree(input: ParseStream, depth: usize) -> syn::Result<UseTree> {
    if depth > MAX_INLINE_DEPTH {
        return Err(input.error("Rust grouped import nesting exceeds budget"));
    }
    if !input.peek(Brace) {
        return input.parse();
    }
    let content;
    let brace_token = braced!(content in input);
    let mut items = Punctuated::new();
    while !content.is_empty() {
        content.parse::<Option<Token![::]>>()?;
        items.push_value(grouped_tree(&content, depth + 1)?);
        if !content.is_empty() {
            items.push_punct(content.parse()?);
        }
    }
    Ok(UseTree::Group(UseGroup { brace_token, items }))
}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_all_bindings_from_groups_with_absolute_paths() -> Result<()> {
        let source = "#[cfg(unix)] pub use {crate::model::Store, \
                      {::std::vec::Vec as Items, crate::Error}};";
        let result = Syntax::parse(source)?;
        let bindings: Vec<_> = result
            .items
            .iter()
            .map(|item| (item.name.as_str(), item.signature.as_str()))
            .collect();
        assert_eq!(bindings, [
            ("Store", "crate::model::Store"),
            ("Items", "std::vec::Vec"),
            ("Error", "crate::Error"),
        ]);
        for item in &result.items {
            assert_eq!(item.visibility, "pub");
            assert_eq!(item.conditions, ["cfg (unix)"]);
        }
        Ok(())
    }
}
