//! Static Python declaration collector. The repository's code is never run.
mod branch;
mod declaration;
mod found;

use {
    self::declaration::Declaration,
    crate::data_schema::SchemaLanguage,
    anyhow::{Context, Result, ensure},
    async_trait::async_trait,
    grapharch_collector_support::source::FileInput,
    grapharch_core::{
        Collector,
        SourceIdentity,
        dataset::identity,
        namespace::term,
        source_file::SourceFile,
        writer::ContributionStream,
    },
    oxrdf::{Literal, NamedNode, Quad},
    std::path::Path,
};

pub fn supported(relative: &Path) -> bool {
    relative
        .extension()
        .is_some_and(|extension| extension == "py")
}

pub struct PythonFile {
    input:         FileInput,
    relative:      String,
    leaves_models: bool,
}

impl PythonFile {
    pub fn new(
        project: &NamedNode,
        collector: &NamedNode,
        file: SourceFile,
        relative: String,
    ) -> Result<Self> {
        Ok(Self {
            input: FileInput::new(project.as_str(), collector.as_str(), file)?,
            relative,
            leaves_models: false,
        })
    }

    /// Whether a file of database models is left to its schema.
    pub fn leaving_models(mut self, leaves: bool) -> Self {
        self.leaves_models = leaves;
        self
    }

    /// What is stated of a declaration of `module`, and of its variants.
    fn quads(
        &self,
        module: &NamedNode,
        item: &Declaration,
    ) -> Result<Vec<Quad>> {
        let input = &self.input;
        let named = |kind: &str, name: &str, line: usize| {
            identity(kind, &[module.as_str(), name, &line.to_string()])
        };
        let facts = |id: &NamedNode, name: &str, kind: &str, line: usize| {
            anyhow::Ok([
                input.quad(id, "type", term("PythonCodeDeclaration")),
                input.quad(
                    id,
                    "declarationName",
                    Literal::new_simple_literal(name),
                ),
                input.quad(
                    id,
                    "declarationKind",
                    Literal::new_simple_literal(kind),
                ),
                input.quad(
                    id,
                    "declarationLine",
                    Literal::from(u64::try_from(line)?),
                ),
            ])
        };
        let declaration = named("python-declaration", &item.name, item.line);
        // bounded: the variants in one 256 KiB source file.
        let mut quads = vec![input.quad(
            module,
            "pythonCodeDeclaration",
            declaration.clone(),
        )];
        quads.extend(facts(
            &declaration,
            &item.name,
            item.kind,
            item.line,
        )?);
        let condition = |id: &NamedNode, condition: &Option<String>| {
            condition.as_deref().map(|condition| {
                input.quad(
                    id,
                    "declarationCondition",
                    Literal::new_simple_literal(condition),
                )
            })
        };
        quads.extend(condition(&declaration, &item.condition));
        if item.checkers {
            quads.push(input.quad(
                &declaration,
                "forTypeCheckersOnly",
                Literal::from(true),
            ));
        }
        for variant in &item.variants {
            let id = named(
                "python-declaration-variant",
                &variant.name,
                variant.line,
            );
            quads.extend(facts(
                &id,
                &variant.name,
                variant.kind,
                variant.line,
            )?);
            quads.push(input.quad(
                &id,
                "declarationSignature",
                Literal::new_simple_literal(variant.signature.as_str()),
            ));
            quads.extend(condition(&id, &variant.condition));
            quads.push(input.quad(&declaration, "declarationVariant", id));
        }
        Ok(quads)
    }

    fn is_schema(&self, source: &str) -> Result<bool> {
        Ok(self.leaves_models &&
            SchemaLanguage::holds_models(Path::new(&self.relative), source)?)
    }
}

#[async_trait]
impl Collector for PythonFile {
    fn identity(&self) -> Result<SourceIdentity<'_>> { self.input.identity() }

    async fn produce(&self, stream: &mut ContributionStream) -> Result<String> {
        let (source, revision) = self.input.authored().await?;
        let path = &self.relative;
        if self.is_schema(&source)? {
            return Ok(format!("python-models-v1:{path}:{revision}"))
        }
        let declarations = Declaration::read(&source, path)?;
        let mut root = self.input.path().to_owned();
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
            stream.push(self.quads(&module, &item)?).await?;
        }
        Ok(format!(
            "python-syntax-v5:{path}:{qualified_name}:{revision}"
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
