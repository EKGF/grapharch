//! The declarations of one Python file, read from its syntax.
//!
//! Python declares some functions in parts that share a name: the variants
//! of an `@overload`, the registrations of a `@singledispatch` function, and
//! a getter that replaces an earlier one. The branches of an `if` or `try`
//! statement declare alternatives of one name. All of these are variants of
//! one declaration. A name that is simply declared again is not.
use {
    super::{
        branch::Branch,
        found::{Found, Part},
    },
    anyhow::{Context, Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
    tree_sitter::Node,
};

/// Most declarations of one file.
const DECLARATIONS: usize = 4096;
/// Most bytes of a qualified name.
const NAME_BYTES: usize = 2048;

/// A class, function or method.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Declaration {
    /// The name, qualified by the enclosing classes.
    pub(super) name:      String,
    pub(super) kind:      &'static str,
    pub(super) line:      usize,
    /// The condition of the only branch that declares it.
    pub(super) condition: Option<String>,
    /// Whether it does not exist when the program runs.
    pub(super) checkers:  bool,
    pub(super) variants:  Vec<Variant>, // bounded: DECLARATIONS.
}

/// One of the parts or alternatives of a declaration.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Variant {
    pub(super) name:      String,
    pub(super) kind:      &'static str,
    pub(super) line:      usize,
    pub(super) signature: String,
    pub(super) condition: Option<String>,
}

/// What a declaration shares with its alternatives: the name and the slot.
type Place<'a> = (&'a str, &'static str);

/// The bodies that declare the members of one module or class: a class has
/// one for each of its alternatives.
struct Body<'a> {
    prefix: String,
    blocks: Vec<(Node<'a>, Branch)>, // bounded: DECLARATIONS.
}

/// The declarations of a module or class.
struct Scope<'a, 'p> {
    prefix:       &'p str,
    declarations: Vec<Declaration>, // bounded: DECLARATIONS.
    /// The declaration that stands for each name.
    leads:        BTreeMap<Place<'a>, usize>, // bounded: as above.
}

impl Declaration {
    /// The declarations of the file at `path`, whose text is `source`.
    pub(super) fn read(source: &str, path: &str) -> Result<Vec<Self>> {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
        let tree = parser
            .parse(source, None)
            .context("Python parser returned no tree")?;
        let root = tree.root_node();
        ensure!(
            !root.has_error(),
            "invalid or unsupported Python syntax in {path}"
        );
        let mut declarations = Vec::new(); // bounded: DECLARATIONS.
        let mut count = 0;
        // bounded: DECLARATIONS classes.
        let mut bodies = vec![Body {
            prefix: String::new(),
            blocks: vec![(root, Branch::default())],
        }];
        while let Some(body) = bodies.pop() {
            let prefix = body.prefix.clone();
            let found = body.found(source)?;
            count += found.len();
            ensure!(
                count <= DECLARATIONS &&
                    found.iter().all(|item| {
                        prefix.len() + item.name.len() <= NAME_BYTES
                    }),
                "Python declarations exceed count or name budget in {path}"
            );
            let mut classes = BTreeMap::<&str, Vec<_>>::new(); // bounded: DECLARATIONS.
            for class in found.iter().filter(|item| item.kind == "class") {
                classes
                    .entry(class.name)
                    .or_default()
                    .push((class.body()?, class.branch.clone()));
            }
            bodies.extend(classes.into_iter().map(|(name, blocks)| {
                Body { prefix: format!("{prefix}{name}."), blocks }
            }));
            declarations.extend(Scope::arrange(&prefix, found)?);
        }
        Ok(declarations)
    }
}

impl<'a> Body<'a> {
    /// The functions and classes in these blocks and their branches, in the
    /// order of the source. What only type checkers see is left out when the
    /// name is also declared for the program.
    fn found(self, source: &'a str) -> Result<Vec<Found<'a>>> {
        let mut found = Vec::new(); // bounded: one 256 KiB source file.
        let mut blocks = self.blocks;
        while let Some((block, branch)) = blocks.pop() {
            let mut cursor = block.walk();
            for node in block.named_children(&mut cursor) {
                match Found::of(node, &self.prefix, &branch, source)? {
                    Some(item) => found.push(item),
                    None => blocks.extend(branch.blocks(node, source)?),
                }
            }
        }
        found.sort_by_key(|item| item.node.start_byte());
        // bounded: `found`.
        let running: BTreeSet<&str> = found
            .iter()
            .filter(|item| !item.branch.is_for_checkers())
            .map(|item| item.name)
            .collect();
        found.retain(|item| {
            !item.branch.is_for_checkers() || !running.contains(item.name)
        });
        Ok(found)
    }
}

impl<'a, 'p> Scope<'a, 'p> {
    /// Give each part and each alternative to the declaration it belongs to.
    fn arrange(
        prefix: &'p str,
        found: Vec<Found<'a>>,
    ) -> Result<Vec<Declaration>> {
        let mut scope = Self {
            prefix,
            declarations: Vec::new(),
            leads: BTreeMap::new(),
        };
        let mut parts = Vec::new(); // bounded: DECLARATIONS.
        let mut conditional = Vec::new(); // bounded: DECLARATIONS.
        for item in found {
            if let Some(part) = item.part()? {
                parts.push((item, part));
            } else if item.branch.block().is_some() {
                conditional.push(item);
            } else {
                scope.declare(&item);
            }
        }
        scope.alternatives(&conditional)?;
        scope.parts(&parts)?;
        Ok(scope.declarations)
    }

    /// The first declaration of a name in each branch is an alternative. One
    /// that stands alone is a declaration with a condition.
    fn alternatives(&mut self, items: &[Found<'a>]) -> Result<()> {
        let declared = self.declarations.len();
        let mut seen = BTreeSet::new(); // bounded: `items`.
        let mut alternatives = BTreeMap::<usize, Vec<Variant>>::new(); // bounded: `items`.
        for item in items {
            let place = (item.name, item.slot());
            if !seen.insert((place, item.branch.block())) {
                self.declare(item);
                continue;
            }
            let lead = match self.leads.get(&place) {
                Some(lead) => *lead,
                None => self.declare(item),
            };
            alternatives
                .entry(lead)
                .or_default()
                .push(self.variant(item, item.kind)?);
        }
        for (lead, variants) in alternatives {
            if lead < declared || variants.len() > 1 {
                self.declarations[lead].condition = None;
                self.declarations[lead].variants = variants;
            }
        }
        Ok(())
    }

    fn parts(&mut self, parts: &[(Found<'a>, Part<'a>)]) -> Result<()> {
        let declared = self.declarations.len();
        for (item, part) in parts {
            let lead = self
                .leads
                .get(&(part.of, item.slot()))
                .or_else(|| self.leads.get(&(item.name, item.slot())))
                .copied();
            // Without an implementation, as in a stub or a protocol, the
            // first variant stands for the function.
            let lead = lead.unwrap_or_else(|| self.declare(item));
            let variant = self.variant(item, part.kind)?;
            self.declarations[lead].variants.push(variant);
        }
        for lead in &mut self.declarations[declared..] {
            if lead.variants.len() == 1 {
                lead.variants.clear();
            } else {
                lead.condition = None;
            }
        }
        Ok(())
    }

    fn qualified(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    fn variant(&self, item: &Found<'a>, kind: &'static str) -> Result<Variant> {
        Ok(Variant {
            name: self.qualified(item.name),
            kind,
            line: item.line(),
            signature: item.signature()?,
            condition: item.branch.condition(),
        })
    }

    /// Add `item` as a declaration of its own, and return its index.
    fn declare(&mut self, item: &Found<'a>) -> usize {
        let index = self.declarations.len();
        self.leads.entry((item.name, item.slot())).or_insert(index);
        self.declarations.push(Declaration {
            name:      self.qualified(item.name),
            kind:      item.kind,
            line:      item.line(),
            condition: item.branch.condition(),
            checkers:  item.branch.is_for_checkers(),
            variants:  Vec::new(),
        });
        index
    }
}

#[cfg(test)]
mod tests;
