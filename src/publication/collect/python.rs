//! Static Python declaration collector. The repository's code is never run.
use {
    super::{Collector, SourceIdentity, source::FileInput},
    crate::publication::{dataset::identity, term, writer::ContributionStream},
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    oxrdf::{Literal, NamedNode},
    std::path::{Path, PathBuf},
    tree_sitter::Node,
};

pub(crate) fn supported(relative: &Path) -> bool {
    relative
        .extension()
        .is_some_and(|extension| extension == "py")
}

pub(crate) struct PythonFile {
    input:    FileInput,
    relative: String,
}

impl PythonFile {
    pub(crate) fn new(
        project: &NamedNode,
        collector: &NamedNode,
        path: PathBuf,
        relative: String,
    ) -> Result<Self> {
        Ok(Self {
            input: FileInput::new(project.as_str(), collector.as_str(), path)?,
            relative,
        })
    }
}

struct Declaration {
    name: String,
    kind: &'static str,
    line: usize,
}

fn declarations(source: &str, path: &str) -> Result<Vec<Declaration>> {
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
    let mut records = Vec::new(); // bounded: one 256 KiB source file.
    let mut scopes = vec![(root, String::new())]; // bounded: class declarations in one source file.
    while let Some((scope, prefix)) = scopes.pop() {
        let mut cursor = scope.walk();
        for node in scope.named_children(&mut cursor) {
            let node = if node.kind() == "decorated_definition" {
                node.child_by_field_name("definition")
                    .context("decorated declaration has no definition")?
            } else {
                node
            };
            let kind = match node.kind() {
                "class_definition" => "class",
                "function_definition" => function_kind(node, &prefix),
                _ => continue,
            };
            let name = node
                .child_by_field_name("name")
                .context("Python declaration has no name")?
                .utf8_text(source.as_bytes())?;
            ensure!(
                records.len() < 4096 && prefix.len() + name.len() <= 2048,
                "Python declarations exceed count or name budget in {path}"
            );
            let qualified = format!("{prefix}{name}");
            records.push(Declaration {
                name: qualified.clone(),
                kind,
                line: node.start_position().row + 1,
            });
            if kind == "class" {
                let body = node
                    .child_by_field_name("body")
                    .context("Python class has no body")?;
                scopes.push((body, format!("{qualified}.")));
            }
        }
    }
    Ok(records)
}

fn function_kind(node: Node<'_>, prefix: &str) -> &'static str {
    match (
        node.child(0).is_some_and(|child| child.kind() == "async"),
        prefix.is_empty(),
    ) {
        (true, true) => "async function",
        (true, false) => "async method",
        (false, true) => "function",
        (false, false) => "method",
    }
}

#[async_trait]
impl Collector for PythonFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> { self.input.identity() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (source, revision) = self.input.authored().await?;
        let path = &self.relative;
        let declarations = declarations(&source, path)?;
        let mut root = self.input.path.clone();
        for _ in Path::new(path).components() {
            root.pop();
        }
        let src_is_package =
            async_fs_io::try_exists(root.join("src/__init__.py")).await?;
        let qualified_name = module_name(path, src_is_package)?;
        let input = &self.input;
        let module = identity("python-module", &[input.project.as_str(), path]);
        stream
            .push(vec![
                input.quad(&input.project, "pythonCodeModule", module.clone()),
                input.quad(&module, "type", term("PythonCodeModule")),
                input.quad(
                    &module,
                    "pythonQualifiedName",
                    Literal::new_simple_literal(qualified_name.clone()),
                ),
                input.quad(
                    &module,
                    "sourcePath",
                    Literal::new_simple_literal(path),
                ),
            ])
            .await?;
        for item in declarations {
            let line = item.line.to_string();
            let declaration = identity("python-declaration", &[
                module.as_str(),
                &item.name,
                &line,
            ]);
            stream
                .push(vec![
                    input.quad(
                        &module,
                        "pythonCodeDeclaration",
                        declaration.clone(),
                    ),
                    input.quad(
                        &declaration,
                        "type",
                        term("PythonCodeDeclaration"),
                    ),
                    input.quad(
                        &declaration,
                        "declarationName",
                        Literal::new_simple_literal(item.name),
                    ),
                    input.quad(
                        &declaration,
                        "declarationKind",
                        Literal::new_simple_literal(item.kind),
                    ),
                    input.quad(
                        &declaration,
                        "declarationLine",
                        Literal::from(u64::try_from(item.line)?),
                    ),
                ])
                .await?;
        }
        Ok(format!(
            "python-syntax-v2:{path}:{qualified_name}:{revision}"
        ))
    }
}

fn module_name(path: &str, src_is_package: bool) -> Result<String> {
    let relative = if src_is_package {
        path
    } else {
        path.strip_prefix("src/").unwrap_or(path)
    };
    let relative = relative
        .strip_suffix(".py")
        .context("Python source must end in .py")?;
    let relative = relative.strip_suffix("/__init__").unwrap_or(relative);
    ensure!(
        !relative.is_empty(),
        "Python module requires a name"
    );
    Ok(relative.replace('/', "."))
}
