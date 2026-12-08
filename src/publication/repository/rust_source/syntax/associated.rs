//! Lexical associated items of locally declared public types and traits.
use super::*;

pub(super) fn attach(items: &[Item], facts: &mut Vec<ItemFact>) {
    let mut pending = Vec::new(); // bounded by the parsed source file.
    for item in items {
        match item {
            Item::Struct(block) => {
                // Conditional declarations may share a name, but each
                // field belongs to its lexical struct declaration.
                let origin = block.ident.span().start();
                let Some(fact) = facts.iter_mut().find(|fact| {
                    fact.kind == "struct" &&
                        fact.line == origin.line as u32 &&
                        fact.column == origin.column as u32 + 1
                }) else {
                    continue;
                };
                for field in &block.fields {
                    let Some(name) = &field.ident else { continue };
                    if !matches!(field.vis, Visibility::Public(_)) {
                        continue;
                    }
                    fact.members.push(ItemFact::new(
                        name.unraw().to_string(),
                        "field",
                        name,
                        &field.vis,
                        &field.attrs,
                        field.to_token_stream().to_string(),
                    ));
                }
            },
            Item::Enum(block) => {
                let Some(fact) = facts.iter_mut().find(|fact| {
                    block.ident.unraw() == fact.name && fact.kind == "enum"
                }) else {
                    continue
                };
                let public = syn::parse_quote!(pub);
                for variant in &block.variants {
                    fact.members.push(ItemFact::new(
                        variant.ident.unraw().to_string(),
                        "variant",
                        &variant.ident,
                        &public,
                        &variant.attrs,
                        variant.to_token_stream().to_string(),
                    ));
                }
            },
            Item::Impl(block) if block.trait_.is_none() => {
                let syn::Type::Path(owner) = block.self_ty.as_ref() else {
                    continue
                };
                if owner.qself.is_some() {
                    continue
                }
                let name = owner
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.unraw().to_string())
                    .collect::<Vec<_>>()
                    .join("::"); // bounded by the parsed self type.
                let mut members = Vec::new(); // bounded by the parsed implementation.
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
                        members.push(value);
                    }
                }
                if let Some(fact) = facts.iter_mut().find(|fact| {
                    fact.name == name &&
                        matches!(
                            fact.kind,
                            "struct" | "enum" | "union" | "type alias"
                        )
                }) {
                    fact.members.extend(members);
                } else if !members.is_empty() {
                    let mut fact = ItemFact::new(
                        name,
                        "implementation",
                        block.impl_token,
                        &Visibility::Inherited,
                        &block.attrs,
                        block.self_ty.to_token_stream().to_string(),
                    );
                    fact.members = members;
                    pending.push(fact);
                }
            },
            Item::Trait(block) => {
                let Some(fact) = facts.iter_mut().find(|fact| {
                    block.ident.unraw() == fact.name && fact.kind == "trait"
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
    facts.extend(pending);
}
