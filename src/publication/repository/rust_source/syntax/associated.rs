//! Lexical associated items of locally declared public types and traits.
use super::*;

pub(super) fn attach(items: &[Item], facts: &mut [ItemFact]) {
    for item in items {
        match item {
            Item::Impl(block) if block.trait_.is_none() => {
                let syn::Type::Path(owner) = block.self_ty.as_ref() else {
                    continue
                };
                if owner.qself.is_some() || owner.path.segments.len() != 1 {
                    continue
                }
                let name = owner.path.segments[0].ident.unraw().to_string();
                let Some(fact) = facts.iter_mut().find(|fact| {
                    fact.name == name &&
                        matches!(
                            fact.kind,
                            "struct" | "enum" | "union" | "type alias"
                        )
                }) else {
                    continue
                };
                for member in &block.items {
                    let value = match member {
                        syn::ImplItem::Fn(m)
                            if matches!(m.vis, Visibility::Public(_)) =>
                        {
                            Some(ItemFact::new(
                                m.sig.ident.unraw().to_string(),
                                "method",
                                &m.sig.ident,
                                &m.vis,
                                &m.attrs,
                                m.sig.to_token_stream().to_string(),
                            ))
                        },
                        syn::ImplItem::Const(m)
                            if matches!(m.vis, Visibility::Public(_)) =>
                        {
                            Some(ItemFact::new(
                                m.ident.unraw().to_string(),
                                "associated constant",
                                &m.ident,
                                &m.vis,
                                &m.attrs,
                                format!(
                                    "const {}: {}",
                                    m.ident,
                                    m.ty.to_token_stream()
                                ),
                            ))
                        },
                        _ => None,
                    };
                    if let Some(mut value) = value {
                        value.conditions.extend(
                            block
                                .attrs
                                .iter()
                                .filter(|a| {
                                    a.path().is_ident("cfg") ||
                                        a.path().is_ident("cfg_attr")
                                })
                                .map(|a| a.meta.to_token_stream().to_string()),
                        );
                        fact.members.push(value);
                    }
                }
            },
            Item::Trait(block) => {
                let Some(fact) = facts.iter_mut().find(|fact| {
                    fact.name == block.ident.unraw().to_string() &&
                        fact.kind == "trait"
                }) else {
                    continue
                };
                let public = syn::parse_quote!(pub);
                for member in &block.items {
                    let value = match member {
                        syn::TraitItem::Fn(m) => {
                            Some(ItemFact::new(
                                m.sig.ident.unraw().to_string(),
                                "method",
                                &m.sig.ident,
                                &public,
                                &m.attrs,
                                m.sig.to_token_stream().to_string(),
                            ))
                        },
                        syn::TraitItem::Const(m) => {
                            Some(ItemFact::new(
                                m.ident.unraw().to_string(),
                                "associated constant",
                                &m.ident,
                                &public,
                                &m.attrs,
                                format!(
                                    "const {}: {}",
                                    m.ident,
                                    m.ty.to_token_stream()
                                ),
                            ))
                        },
                        syn::TraitItem::Type(m) => {
                            Some(ItemFact::new(
                                m.ident.unraw().to_string(),
                                "associated type",
                                &m.ident,
                                &public,
                                &m.attrs,
                                format!("type {}", m.ident),
                            ))
                        },
                        _ => None,
                    };
                    if let Some(value) = value {
                        fact.members.push(value);
                    }
                }
            },
            _ => {},
        }
    }
}
