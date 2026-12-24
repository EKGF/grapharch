//! FastAPI decorators and router composition parsed with tree-sitter, never
//! imported.
use {
    super::model::{Api, Findings, Operation, SourceBudget, method},
    anyhow::{Context, Result, ensure},
    std::collections::{BTreeMap, BTreeSet},
    tree_sitter::Node,
};
fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}
fn field<'a>(node: Node<'a>, name: &str) -> Result<Node<'a>> {
    node.child_by_field_name(name)
        .with_context(|| format!("Python {} has no {name}", node.kind()))
}
fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
} // bounded: one capped syntax tree.
fn literal(node: Node<'_>, source: &str) -> Option<String> {
    if node.kind() != "string" ||
        children(node).iter().any(|n| n.kind() == "interpolation")
    {
        return None
    }
    let value = text(node, source);
    if value.starts_with("\"\"\"") ||
        value.starts_with("'''") ||
        !matches!(value.as_bytes().first(), Some(b'\'' | b'"'))
    {
        return None
    }
    // Python escape evaluation is intentionally not approximated.
    let value = &value[1..value.len() - 1];
    (!value.contains('\\')).then(|| value.into())
}
fn arguments<'a>(
    call: Node<'a>,
    source: &str,
) -> Result<(Vec<Node<'a>>, BTreeMap<String, Node<'a>>)> {
    let mut positional = Vec::new();
    let mut keywords = BTreeMap::new(); // bounded: one call's arguments.
    for node in children(field(call, "arguments")?) {
        if node.kind() == "keyword_argument" {
            keywords.insert(
                text(field(node, "name")?, source).into(),
                field(node, "value")?,
            );
        } else {
            positional.push(node);
        }
    }
    Ok((positional, keywords))
}
fn canonical(name: &str, imports: &BTreeMap<String, String>) -> String {
    let (first, rest) = name.split_once('.').unwrap_or((name, ""));
    let prefix = imports.get(first).map(String::as_str).unwrap_or(first);
    if rest.is_empty() {
        prefix.into()
    } else {
        format!("{prefix}.{rest}")
    }
}
struct Router {
    /// The declaration itself; its operations are listed when it is expanded.
    api:        Api,
    prefix:     String,
    operations: Vec<Operation>, // bounded: decorators in one source.
    mounts:     Vec<(String, String)>,
    resolved:   bool,
} // bounded: declarations in one source.

/// One root router with the local routers it includes.
struct Expansion<'a> {
    routers: &'a BTreeMap<String, Router>,
    budget:  &'a mut SourceBudget,
    active:  BTreeSet<String>, // bounded: MAX_NESTING.
}

impl Expansion<'_> {
    /// Most routers included in one another.
    const MAX_NESTING: usize = 64;

    fn run(&mut self, key: &str, prefix: &str, output: &mut Api) {
        if self.active.contains(key) {
            output.findings.omitted(format!(
                "Router {key} includes itself; the cycle is not followed"
            ));
            return
        }
        if self.active.len() == Self::MAX_NESTING {
            output.findings.limit(format!(
                "This API includes routers more than {} deep",
                Self::MAX_NESTING
            ));
            return
        }
        let router = &self.routers[key];
        output.findings.extend(&router.api.findings);
        if !router.resolved {
            return
        }
        if router.api.key != output.key {
            let context = format!("\n\nRouter {key}:\n{}", router.api.detail);
            if !self.budget.take(context.len()) {
                output.findings.limit(SourceBudget::EXHAUSTED);
                return
            }
            output.detail.push_str(&context);
        }
        self.active.insert(key.into());
        let prefix = format!("{prefix}{}", router.prefix);
        for op in &router.operations {
            output.push(
                Operation {
                    method:  op.method.clone(),
                    path:    format!("{prefix}{}", op.path),
                    summary: op.summary.clone(),
                    detail:  op.detail.clone(),
                    handler: op.handler.clone(),
                    line:    op.line,
                },
                self.budget,
            );
        }
        for (child, mount) in &router.mounts {
            if output.findings.is_limited() {
                break
            }
            let mount = format!("{prefix}{mount}");
            if self.routers.contains_key(child) {
                self.run(child, &mount, output);
            } else if self.budget.take(child.len() + mount.len()) {
                output.mounts.push((child.clone(), mount));
            } else {
                output.findings.limit(SourceBudget::EXHAUSTED);
            }
        }
        self.active.remove(key);
    }
}

pub(super) fn parse(source: &str) -> Result<Vec<Api>> {
    if !source.contains("fastapi") {
        return Ok(Vec::new())
    }
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    let tree = parser
        .parse(source, None)
        .context("Python parser returned no tree")?;
    ensure!(
        !tree.root_node().has_error(),
        "invalid Python API source syntax"
    );
    let nodes = children(tree.root_node());
    let mut imports = BTreeMap::new(); // bounded: one capped source's imports.
    for node in &nodes {
        if node.kind() == "import_from_statement" {
            let module = node
                .child_by_field_name("module_name")
                .map(|n| text(n, source))
                .unwrap_or("");
            for child in children(*node)
                .into_iter()
                .filter(|n| Some(*n) != node.child_by_field_name("module_name"))
            {
                match child.kind() {
                    "dotted_name" => {
                        let name = text(child, source);
                        imports.insert(name.into(), format!("{module}.{name}"));
                    },
                    "aliased_import" => {
                        imports.insert(
                            text(field(child, "alias")?, source).into(),
                            format!(
                                "{module}.{}",
                                text(field(child, "name")?, source)
                            ),
                        );
                    },
                    _ => {},
                }
            }
        } else if node.kind() == "import_statement" {
            for child in children(*node) {
                if child.kind() == "dotted_name" {
                    let name = text(child, source).split('.').next().unwrap();
                    imports.insert(name.into(), name.into());
                } else if child.kind() == "aliased_import" {
                    imports.insert(
                        text(field(child, "alias")?, source).into(),
                        text(field(child, "name")?, source).into(),
                    );
                }
            }
        }
    }
    // bounded: bindings in one source capped at one MiB by the collector.
    let mut assignments = BTreeMap::<&str, usize>::new();
    let mut definitions = BTreeSet::new();
    for node in &nodes {
        let statement = if node.kind() == "expression_statement" {
            node.named_child(0).unwrap_or(*node)
        } else if node.kind() == "decorated_definition" {
            field(*node, "definition")?
        } else {
            *node
        };
        if statement.kind() == "assignment" &&
            statement.child_by_field_name("right").is_some()
        {
            *assignments
                .entry(text(field(statement, "left")?, source))
                .or_default() += 1;
        } else if matches!(
            statement.kind(),
            "function_definition" | "class_definition"
        ) {
            definitions.insert(text(field(statement, "name")?, source));
        }
    }
    let mut routers = BTreeMap::new(); // bounded: assignments in one capped source.
    let mut ambiguous = Findings::default();
    let mut models = String::new(); // bounded: class declarations in one capped source.
    for node in &nodes {
        if node.kind() == "class_definition" {
            models.push_str(text(*node, source));
            models.push_str("\n\n");
        }
        let statement = if node.kind() == "expression_statement" {
            node.named_child(0).unwrap_or(*node)
        } else {
            *node
        };
        if statement.kind() != "assignment" {
            continue
        }
        let Some(right) = statement.child_by_field_name("right") else {
            continue
        };
        if right.kind() != "call" {
            continue
        }
        let callable = text(field(right, "function")?, source);
        let root = callable.split('.').next().unwrap();
        if !imports.contains_key(root) {
            continue
        }
        let constructor = canonical(callable, &imports);
        if !matches!(
            constructor.as_str(),
            "fastapi.FastAPI" | "fastapi.APIRouter"
        ) {
            continue
        }
        let left = field(statement, "left")?;
        let key = text(left, source);
        if left.kind() != "identifier" ||
            assignments.get(key) != Some(&1) ||
            definitions.contains(key) ||
            assignments.contains_key(root) ||
            definitions.contains(root)
        {
            ambiguous.omitted(format!(
                "ambiguous FastAPI binding: router {key} or constructor \
                 {root} is rebound or shadowed"
            ));
            continue
        }
        let (_, kwargs) = arguments(right, source)?;
        let mut api = Api::new(key, "FastAPI");
        if let Some(title) =
            kwargs.get("title").and_then(|n| literal(*n, source))
        {
            api.name = title;
        }
        let mut resolved = true;
        let prefix = match kwargs.get("prefix") {
            Some(value) => {
                match literal(*value, source) {
                    Some(p) => p,
                    None => {
                        resolved = false;
                        api.findings.omitted(
                            "Unresolved dynamic router prefix; operations \
                             omitted rather than publishing guessed paths.",
                        );
                        String::new()
                    },
                }
            },
            None => String::new(),
        };
        api.detail = text(right, source).into();
        routers.insert(key.to_owned(), Router {
            api,
            prefix,
            operations: Vec::new(),
            mounts: Vec::new(),
            resolved,
        });
    }
    if routers.is_empty() {
        let findings = ambiguous.into_all();
        ensure!(findings.is_empty(), "{}", findings[0].text());
        return Ok(Vec::new())
    }
    let mut observed = SourceBudget::new();
    let mut mounted = BTreeSet::new(); // bounded: local include_router calls.
    for node in &nodes {
        if node.kind() == "decorated_definition" {
            let definition = field(*node, "definition")?;
            if definition.kind() != "function_definition" {
                continue
            }
            for decorator in children(*node)
                .into_iter()
                .filter(|n| n.kind() == "decorator")
            {
                let Some(call) =
                    decorator.named_child(0).filter(|n| n.kind() == "call")
                else {
                    continue
                };
                let function = text(field(call, "function")?, source);
                let Some((key, verb)) = function.rsplit_once('.') else {
                    continue
                };
                let Some(router) = routers.get_mut(key) else {
                    continue
                };
                if !method(verb) {
                    router.api.findings.omitted(format!(
                        "Unresolved FastAPI decorator {function}"
                    ));
                    continue
                }
                let (args, kwargs) = arguments(call, source)?;
                let path = args
                    .first()
                    .copied()
                    .or_else(|| kwargs.get("path").copied())
                    .and_then(|n| literal(n, source));
                let Some(path) = path else {
                    router.api.findings.omitted(format!(
                        "Unresolved dynamic path for {function}"
                    ));
                    continue
                };
                let signature_end = field(definition, "body")?.start_byte();
                let mut detail =
                    source[definition.start_byte()..signature_end].to_owned();
                if let Some(first) = field(definition, "body")?.named_child(0) &&
                    first.kind() == "expression_statement" &&
                    first
                        .named_child(0)
                        .is_some_and(|n| n.kind() == "string")
                {
                    detail.push_str("\n\nHandler documentation:\n");
                    detail.push_str(text(first, source));
                }
                detail.push_str("\n\nDeclared route metadata:\n");
                detail.push_str(text(call, source));
                detail.push_str(
                    "\n\nObserved class declarations (not runtime-resolved \
                     schemas):\n",
                );
                detail.push_str(&models);
                let summary = kwargs
                    .get("summary")
                    .and_then(|n| literal(*n, source))
                    .unwrap_or_default();
                let operation = Operation {
                    method: verb.into(),
                    path,
                    summary,
                    handler: text(field(definition, "name")?, source).into(),
                    line: definition.start_position().row + 1,
                    detail,
                };
                if observed.take(operation.bytes()) {
                    router.operations.push(operation);
                } else {
                    router.api.findings.limit(SourceBudget::EXHAUSTED);
                }
            }
        }
        let statement = if node.kind() == "expression_statement" {
            node.named_child(0).unwrap_or(*node)
        } else {
            *node
        };
        if statement.kind() != "call" {
            continue
        }
        let function = text(field(statement, "function")?, source);
        let Some(key) = function.strip_suffix(".include_router") else {
            continue
        };
        let Some(router) = routers.get_mut(key) else {
            continue
        };
        let (args, kwargs) = arguments(statement, source)?;
        let child = args
            .first()
            .map(|n| text(*n, source))
            .or_else(|| kwargs.get("router").map(|n| text(*n, source)))
            .unwrap_or("");
        let prefix = match kwargs.get("prefix") {
            Some(n) => {
                match literal(*n, source) {
                    Some(p) => p,
                    None => {
                        router.api.findings.omitted(format!(
                            "Unresolved include_router prefix for {child}; \
                             mount omitted."
                        ));
                        continue
                    },
                }
            },
            None => String::new(),
        };
        router.api.detail.push('\n');
        router.api.detail.push_str(text(statement, source));
        mounted.insert(child.to_owned());
        router.mounts.push((child.into(), prefix));
    }
    let mut budget = SourceBudget::new();
    let mut result = Vec::new(); // bounded: local routers.
    for (key, router) in &routers {
        if mounted.contains(key) {
            continue
        }
        let mut api = Api::new(key, "FastAPI");
        api.name = router.api.name.clone();
        api.detail = router.api.detail.clone();
        Expansion {
            routers: &routers,
            budget:  &mut budget,
            active:  BTreeSet::new(),
        }
        .run(key, "", &mut api);
        // Any API of the file may be the one that lost the router.
        api.findings.extend(&ambiguous);
        for (symbol, _) in &mut api.mounts {
            *symbol = canonical(symbol, &imports);
        }
        result.push(api);
    }
    ensure!(
        !result.is_empty(),
        "cyclic FastAPI router composition has no root"
    );
    Ok(result)
}
