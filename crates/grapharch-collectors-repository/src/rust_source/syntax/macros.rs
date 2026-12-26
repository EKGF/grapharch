//! The items that a macro call makes, as far as its text shows them. No macro
//! is executed.
use {
    super::*,
    proc_macro2::{TokenStream, TokenTree},
};

/// Words that come right before the name of an item.
const DECLARE: [&str; 9] = [
    "const", "enum", "fn", "mod", "static", "struct", "trait", "type", "union",
];
/// Most groups within one another that are read.
const MAX_NESTING: usize = 8;

/// Add to `names` what the macro call around `tokens` makes: what is declared
/// in it, and the bare names it is given, as in `identifier!(BerthId)`.
pub(super) fn made(tokens: &TokenStream, names: &mut BTreeSet<String>) {
    read(tokens.clone(), 0, names);
}

fn read(tokens: TokenStream, nesting: usize, names: &mut BTreeSet<String>) {
    let mut declares = false;
    for token in tokens {
        match token {
            TokenTree::Ident(word) => {
                let word = word.unraw().to_string();
                let keyword = DECLARE.contains(&word.as_str());
                // `static ref NAME`, as `lazy_static` has it.
                let declares_next = keyword || declares && word == "ref";
                if !keyword &&
                    word != "ref" &&
                    (declares ||
                        nesting == 0 &&
                            word.starts_with(char::is_uppercase))
                {
                    names.insert(word);
                }
                declares = declares_next;
            },
            TokenTree::Group(group) => {
                declares = false;
                if nesting < MAX_NESTING {
                    read(group.stream(), nesting + 1, names);
                }
            },
            _ => declares = false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_declared_and_given_names() -> Result<()> {
        for (call, expected) in [
            (
                "static CREW: u32; static ref HOLD: Cargo = load();",
                &["CREW", "Cargo", "HOLD"][..],
            ),
            ("BerthId, \"a berth\"", &["BerthId"][..]),
            (
                "{ /// A quay.\n pub struct Quay { depth: Depth } }",
                &["Quay"][..],
            ),
        ] {
            let tokens = call
                .parse()
                .map_err(|error| anyhow::anyhow!("{call}: {error}"))?;
            let mut names = BTreeSet::new();
            made(&tokens, &mut names);
            assert_eq!(names.into_iter().collect::<Vec<_>>(), expected);
        }
        Ok(())
    }
}
