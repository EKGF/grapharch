//! Collect a finite, root-confined closure of local Typst source files.
use {
    anyhow::{Context, Result, ensure},
    std::{collections::BTreeMap, path::Path},
    tokio::io::AsyncReadExt,
    typst::syntax::{VirtualPath, ast, parse},
};

pub(super) async fn read(
    root: &Path,
    main: &Path,
) -> Result<BTreeMap<String, String>> {
    let main = crate::publication::collect::page::source_path(root, main)?;
    let mut pending = vec![VirtualPath::new(main)?]; // bounded by the import and file limits.
    let mut files = BTreeMap::new();
    let mut bytes_left = super::MAX_SOURCE;
    while let Some(relative) = pending.pop() {
        let name = relative.get_without_slash();
        if files.contains_key(name) {
            continue;
        }
        ensure!(
            files.len() < 32,
            "Typst source exceeds 32-file budget"
        );
        let path = relative.realize(root)?;
        let canonical = async_fs_io::canonicalize(&path)
            .await
            .with_context(|| format!("resolve Typst source {name}"))?;
        ensure!(
            canonical == path &&
                async_fs_io::metadata(&canonical).await?.is_file(),
            "Typst source must be a regular file without symlinks: {name}"
        );
        let mut text = String::new();
        async_fs_io::AsyncFile::open(canonical)
            .await?
            .take((bytes_left + 1) as u64)
            .read_to_string(&mut text)
            .await?;
        ensure!(
            text.len() <= bytes_left,
            "Typst source closure exceeds 128 KiB"
        );
        bytes_left -= text.len();
        let syntax = parse(&text);
        let mut nodes = vec![&syntax]; // bounded by the source byte limit.
        while let Some(node) = nodes.pop() {
            let source = node
                .cast::<ast::ModuleImport>()
                .map(|node| node.source())
                .or_else(|| {
                    node.cast::<ast::ModuleInclude>().map(|node| node.source())
                });
            if let Some(ast::Expr::Str(value)) = source {
                let value = value.get();
                if !value.starts_with('@') {
                    ensure!(
                        value.ends_with(".typ"),
                        "Typst local imports require .typ source files: \
                         {value}"
                    );
                    let imported = if value.starts_with('/') {
                        VirtualPath::new(value)?
                    } else {
                        relative
                            .parent()
                            .expect("source path has a parent")
                            .join(value.as_str())?
                    };
                    ensure!(
                        pending.len() < 128,
                        "Typst source exceeds import queue budget"
                    );
                    pending.push(imported);
                }
            }
            nodes.extend(node.children());
        }
        files.insert(name.to_owned(), text);
    }
    Ok(files)
}
