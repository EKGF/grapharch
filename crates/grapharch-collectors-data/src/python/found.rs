//! A function or class as its scope declares it.
use {
    super::branch::Branch,
    anyhow::{Context, Result},
    tree_sitter::Node,
};

const GETTER: &str = "property getter";
/// The name Python code gives a registration that is never called by name.
const UNNAMED: &str = "_";

/// A decorator that makes a function a variant of the function `of`.
#[derive(Clone, Copy)]
pub(super) struct Part<'a> {
    pub(super) kind: &'static str,
    pub(super) of:   &'a str,
}

pub(super) struct Found<'a> {
    pub(super) node:   Node<'a>,
    pub(super) name:   &'a str,
    pub(super) kind:   &'static str,
    /// The branch that declares it.
    pub(super) branch: Branch,
    source:            &'a str,
}

impl<'a> Found<'a> {
    /// The class or function that `node` declares in the scope `prefix`.
    pub(super) fn of(
        node: Node<'a>,
        prefix: &str,
        branch: &Branch,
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
        let mut found = Self {
            node,
            name,
            kind: "class",
            branch: branch.clone(),
            source,
        };
        if node.kind() == "function_definition" {
            found.kind = found.function_kind(prefix.is_empty())?;
        }
        Ok(Some(found))
    }

    /// What declarations of one name have in common when they are
    /// alternatives: an async function can replace another one.
    pub(super) fn slot(&self) -> &'static str {
        match self.kind {
            "class" | GETTER | "property setter" | "property deleter" => {
                self.kind
            },
            _ => "function",
        }
    }

    pub(super) fn line(&self) -> usize { self.node.start_position().row + 1 }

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
    pub(super) fn part(&self) -> Result<Option<Part<'a>>> {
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

    /// The declaration up to its body, on one line.
    pub(super) fn signature(&self) -> Result<String> {
        header(self.node, self.body()?, self.source)
    }

    pub(super) fn body(&self) -> Result<Node<'a>> {
        self.node
            .child_by_field_name("body")
            .context("Python declaration has no body")
    }
}

/// The text of `node` before its `body`, on one line and without comments.
pub(super) fn header(
    node: Node<'_>,
    body: Node<'_>,
    source: &str,
) -> Result<String> {
    let mut comments = Vec::new(); // bounded: one 256 KiB source file.
    let mut nodes = vec![node]; // bounded: as above.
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
    let mut start = node.start_byte();
    for comment in comments {
        if comment.start >= start && comment.end <= body.start_byte() {
            text.push_str(&source[start..comment.start]);
            start = comment.end;
        }
    }
    text.push_str(&source[start..body.start_byte()]);
    let mut signature = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with([')', ']']) {
            let kept = signature.trim_end_matches(',').len();
            signature.truncate(kept);
        } else if !signature.is_empty() && !signature.ends_with(['(', '[']) {
            signature.push(' ');
        }
        signature.push_str(line);
    }
    Ok(signature.trim_end_matches(':').trim_end().to_owned())
}
