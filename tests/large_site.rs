//! A repository with many authored pages and many model files gets a
//! complete website: discovery decides how many sources a site has, and no
//! later stage accepts fewer.
use {
    anyhow::Result,
    std::{
        collections::{BTreeSet, VecDeque},
        fmt::Write as _,
        path::Path,
    },
    tokio::process::Command,
};

const MODELS: usize = 300;
const FILES: usize = 1100;

struct Harbour {
    directory: tempfile::TempDir,
}

impl Harbour {
    fn new() -> Result<Self> {
        let harbour = Self { directory: tempfile::tempdir()? };
        harbour.write("README.md", "# Harbour\n\nThe quays.\n")?;
        Ok(harbour)
    }

    fn write(&self, path: &str, body: &str) -> Result<()> {
        let path = self.directory.path().join("source").join(Path::new(path));
        std::fs::create_dir_all(path.parent().expect("a file has a folder"))?;
        Ok(std::fs::write(path, body)?)
    }

    async fn build(&self) -> Result<std::path::PathBuf> {
        let output = self.directory.path().join("output");
        let result = Command::new(env!("CARGO_BIN_EXE_grapharch"))
            .args(["build", "--offline"])
            .arg(self.directory.path().join("source"))
            .arg("--output")
            .arg(&output)
            .output()
            .await?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(output.join("site"))
    }
}

/// A route of a website after following the relative link `href` on it.
fn followed(route: &str, href: &str) -> Option<String> {
    let path = href.split('#').next()?;
    if path.is_empty() || path.starts_with('/') || path.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = route.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." => {},
            ".." => {
                parts.pop()?;
            },
            part => parts.push(part),
        }
    }
    let route = parts.join("/");
    Some(
        if route.is_empty() || route.ends_with('/') {
            format!("{route}index.html")
        } else {
            route
        },
    )
}

/// The pages that following links from the home page leads to.
fn reached(site: &Path) -> Result<BTreeSet<String>> {
    let mut reached = BTreeSet::from(["index.html".to_owned()]);
    let mut open = VecDeque::from(["index.html".to_owned()]);
    while let Some(route) = open.pop_front() {
        let page = std::fs::read_to_string(site.join(&route))?;
        for href in page
            .split("<a ")
            .skip(1)
            .filter_map(|tag| tag.split('>').next())
            .filter_map(|tag| tag.split("href=\"").nth(1))
            .filter_map(|rest| rest.split('"').next())
        {
            if let Some(next) = followed(&route, href) &&
                next.ends_with(".html") &&
                site.join(&next).exists() &&
                reached.insert(next.clone())
            {
                open.push_back(next);
            }
        }
    }
    Ok(reached)
}

#[tokio::test]
async fn many_authored_pages_are_all_published() -> Result<()> {
    let harbour = Harbour::new()?;
    for quay in 0..FILES {
        harbour.write(
            &format!("docs/area-{}/quay-{quay}.md", quay % 10),
            &format!("# Quay {quay}\n\nMoor here.\n"),
        )?;
    }
    let site = harbour.build().await?;
    let reached = reached(&site)?;
    for quay in 0..FILES {
        let page = format!("docs/area-{}/quay-{quay}/index.html", quay % 10);
        assert!(site.join(&page).exists(), "{page} is missing");
        assert!(reached.contains(&page), "no links lead to {page}");
    }
    Ok(())
}

#[tokio::test]
async fn many_model_files_are_all_listed() -> Result<()> {
    let harbour = Harbour::new()?;
    for quay in 0..MODELS {
        let mut shape = String::from(
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n@prefix q: \
             <https://example.org/quay/> .\n",
        );
        writeln!(
            shape,
            "q:Shape{quay} a sh:NodeShape ; sh:targetClass q:Quay{quay} ."
        )?;
        harbour.write(&format!("shapes/quay-{quay}.ttl"), &shape)?;
    }
    let site = harbour.build().await?;
    let index = std::fs::read_to_string(site.join("data/shapes/index.html"))?;
    for quay in 0..MODELS {
        assert!(
            index.contains(&format!("shapes/quay-{quay}.ttl")),
            "quay-{quay} is not listed"
        );
    }
    Ok(())
}
