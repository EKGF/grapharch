//! The declarations of one Python file, read from its syntax.
//!
//! Python declares some functions in parts that share a name: the variants
//! of an `@overload`, the registrations of a `@singledispatch` function, and
//! a getter that replaces an earlier one. These are variants of one
//! declaration. A name that is simply declared again is not.
use {
    anyhow::{Context, Result, ensure},
    std::collections::BTreeMap,
    tree_sitter::Node,
};

const GETTER: &str = "property getter";
/// The name Python code gives a registration that is never called by name.
const UNNAMED: &str = "_";

/// A class, function or method.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Declaration {
    /// The name, qualified by the enclosing classes.
    pub(super) name:     String,
    pub(super) kind:     &'static str,
    pub(super) line:     usize,
    pub(super) variants: Vec<Variant>, // bounded: DECLARATIONS.
}

/// One of the signatures of a function that is declared in parts.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Variant {
    pub(super) name:      String,
    pub(super) kind:      &'static str,
    pub(super) line:      usize,
    pub(super) signature: String,
}

/// A decorator that makes a function a variant of the function `of`.
#[derive(Clone, Copy)]
struct Part<'a> {
    kind: &'static str,
    of:   &'a str,
}

/// A function or class as its scope declares it.
struct Found<'a> {
    node:   Node<'a>,
    name:   &'a str,
    kind:   &'static str,
    source: &'a str,
}

/// The declarations of a module or class body.
struct Scope<'a> {
    prefix:       &'a str,
    declarations: Vec<Declaration>, // bounded: DECLARATIONS.
    /// The first function of each name, getters apart from the others.
    functions:    BTreeMap<(&'a str, bool), usize>, // bounded: as above.
}

/// Most declarations of one file.
const DECLARATIONS: usize = 4096;
/// Most bytes of a qualified name.
const NAME_BYTES: usize = 2048;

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
        let mut scopes = vec![(root, String::new())]; // bounded: DECLARATIONS classes.
        while let Some((body, prefix)) = scopes.pop() {
            let mut cursor = body.walk();
            let mut found = Vec::new(); // bounded: DECLARATIONS.
            for node in body.named_children(&mut cursor) {
                let Some(item) = Found::of(node, &prefix, source)? else {
                    continue
                };
                count += 1;
                ensure!(
                    count <= DECLARATIONS &&
                        prefix.len() + item.name.len() <= NAME_BYTES,
                    "Python declarations exceed count or name budget in {path}"
                );
                if item.kind == "class" {
                    let body = item
                        .node
                        .child_by_field_name("body")
                        .context("Python class has no body")?;
                    scopes.push((body, format!("{prefix}{}.", item.name)));
                }
                found.push(item);
            }
            declarations.extend(Scope::arrange(&prefix, found)?);
        }
        Ok(declarations)
    }
}

impl<'a> Scope<'a> {
    /// Give each variant to the function it is a part of.
    fn arrange(
        prefix: &'a str,
        found: Vec<Found<'a>>,
    ) -> Result<Vec<Declaration>> {
        let mut scope = Self {
            prefix,
            declarations: Vec::new(),
            functions: BTreeMap::new(),
        };
        let mut parts = Vec::new(); // bounded: DECLARATIONS.
        for item in found {
            match item.part()? {
                Some(part) => parts.push((item, part)),
                None => {
                    scope.declare(&item);
                },
            }
        }
        let declared = scope.declarations.len();
        for (item, part) in parts {
            let getter = item.kind == GETTER;
            let function = scope
                .functions
                .get(&(part.of, getter))
                .or_else(|| scope.functions.get(&(item.name, getter)))
                .copied();
            // Without an implementation, as in a stub or a protocol, the
            // first variant stands for the function.
            let function = function.unwrap_or_else(|| scope.declare(&item));
            let variant = Variant {
                name:      scope.qualified(item.name),
                kind:      part.kind,
                line:      item.line(),
                signature: item.signature()?,
            };
            scope.declarations[function].variants.push(variant);
        }
        for alone in &mut scope.declarations[declared..] {
            if alone.variants.len() == 1 {
                alone.variants.clear();
            }
        }
        Ok(scope.declarations)
    }

    fn qualified(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    /// Add `item` as a declaration of its own, and return its place.
    fn declare(&mut self, item: &Found<'a>) -> usize {
        let place = self.declarations.len();
        if !matches!(
            item.kind,
            "class" | "property setter" | "property deleter"
        ) {
            self.functions
                .entry((item.name, item.kind == GETTER))
                .or_insert(place);
        }
        self.declarations.push(Declaration {
            name:     self.qualified(item.name),
            kind:     item.kind,
            line:     item.line(),
            variants: Vec::new(),
        });
        place
    }
}

impl<'a> Found<'a> {
    /// The class or function that `node` declares in the scope `prefix`.
    fn of(
        node: Node<'a>,
        prefix: &str,
        source: &'a str,
    ) -> Result<Option<Self>> {
        let node = if node.kind() == "decorated_definition" {
            node.child_by_field_name("definition")
                .context("decorated declaration has no definition")?
        } else {
            node
        };
        if !matches!(
            node.kind(),
            "class_definition" | "function_definition"
        ) {
            return Ok(None);
        }
        let name = node
            .child_by_field_name("name")
            .context("Python declaration has no name")?
            .utf8_text(source.as_bytes())?;
        let mut found = Self { node, name, kind: "class", source };
        if node.kind() == "function_definition" {
            found.kind = found.function_kind(prefix.is_empty())?;
        }
        Ok(Some(found))
    }

    fn line(&self) -> usize { self.node.start_position().row + 1 }

    fn text(&self, node: Node<'a>) -> Result<&'a str> {
        Ok(node.utf8_text(self.source.as_bytes())?)
    }

    fn function_kind(&self, in_module: bool) -> Result<&'static str> {
        if !in_module && let Some(kind) = self.property_kind()? {
            return Ok(kind);
        }
        let asynchronous = self
            .node
            .child(0)
            .is_some_and(|child| child.kind() == "async");
        Ok(match (asynchronous, in_module) {
            (true, true) => "async function",
            (true, false) => "async method",
            (false, true) => "function",
            (false, false) => "method",
        })
    }

    /// The expressions of the decorators, the first one first.
    fn decorators(&self) -> Result<Vec<Node<'a>>> {
        let Some(decorated) = self
            .node
            .parent()
            .filter(|parent| parent.kind() == "decorated_definition")
        else {
            return Ok(Vec::new());
        };
        let mut cursor = decorated.walk();
        decorated
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "decorator")
            .map(|decorator| {
                decorator
                    .named_child(0)
                    .context("Python decorator has no expression")
            })
            .collect() // bounded: one 256 KiB source file.
    }

    /// The object and the attribute of the expression `object.attribute`.
    fn attribute(
        &self,
        expression: Node<'a>,
    ) -> Result<Option<(Node<'a>, &'a str)>> {
        if expression.kind() != "attribute" {
            return Ok(None);
        }
        let attribute = expression
            .child_by_field_name("attribute")
            .context("Python attribute decorator has no attribute")?;
        let object = expression
            .child_by_field_name("object")
            .context("Python attribute decorator has no object")?;
        Ok(Some((object, self.text(attribute)?)))
    }

    fn property_kind(&self) -> Result<Option<&'static str>> {
        for expression in self.decorators()? {
            if expression.kind() == "identifier" &&
                self.text(expression)? == "property"
            {
                return Ok(Some(GETTER));
            }
            let Some((object, attribute)) = self.attribute(expression)? else {
                continue
            };
            return Ok(Some(match attribute {
                "getter" => GETTER,
                "setter" => "property setter",
                "deleter" => "property deleter",
                "property"
                    if object.kind() == "identifier" &&
                        self.text(object)? == "builtins" =>
                {
                    GETTER
                },
                _ => continue,
            }));
        }
        Ok(None)
    }

    /// What makes this function a part of another declaration.
    fn part(&self) -> Result<Option<Part<'a>>> {
        if self.kind == "class" {
            return Ok(None);
        }
        for expression in self.decorators()? {
            if expression.kind() == "identifier" &&
                self.text(expression)? == "overload"
            {
                return Ok(Some(Part { kind: "overload", of: self.name }));
            }
            let called = expression.kind() == "call";
            let expression = if called {
                expression
                    .child_by_field_name("function")
                    .context("Python decorator call has no function")?
            } else {
                expression
            };
            let Some((object, attribute)) = self.attribute(expression)? else {
                continue
            };
            let object = (object.kind() == "identifier")
                .then(|| self.text(object))
                .transpose()?;
            match attribute {
                "overload" if !called => {
                    return Ok(Some(Part { kind: "overload", of: self.name }));
                },
                "getter"
                    if self.kind == GETTER && object == Some(self.name) =>
                {
                    return Ok(Some(Part { kind: GETTER, of: self.name }));
                },
                "register" => {
                    return Ok(Some(Part {
                        kind: "registration",
                        of:   object
                            .filter(|_| self.name == UNNAMED)
                            .unwrap_or(self.name),
                    }));
                },
                _ => {},
            }
        }
        Ok(None)
    }

    /// The declaration up to its body, on one line and without comments.
    fn signature(&self) -> Result<String> {
        let body = self
            .node
            .child_by_field_name("body")
            .context("Python function has no body")?;
        let mut comments = Vec::new(); // bounded: one 256 KiB source file.
        let mut nodes = vec![self.node]; // bounded: as above.
        while let Some(node) = nodes.pop() {
            if node.kind() == "comment" {
                comments.push(node.byte_range());
            } else if node != body {
                let mut cursor = node.walk();
                nodes.extend(node.children(&mut cursor));
            }
        }
        comments.sort_by_key(|comment| comment.start);
        let mut text = String::new();
        let mut start = self.node.start_byte();
        for comment in comments {
            if comment.start >= start && comment.end <= body.start_byte() {
                text.push_str(&self.source[start..comment.start]);
                start = comment.end;
            }
        }
        text.push_str(&self.source[start..body.start_byte()]);
        let mut signature = String::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty())
        {
            if line.starts_with([')', ']']) {
                let kept = signature.trim_end_matches(',').len();
                signature.truncate(kept);
            } else if !signature.is_empty() && !signature.ends_with(['(', '['])
            {
                signature.push(' ');
            }
            signature.push_str(line);
        }
        Ok(signature.trim_end_matches(':').trim_end().to_owned())
    }
}

#[cfg(test)]
mod tests;
