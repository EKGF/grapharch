use {
    super::*,
    crate::{
        files::{promote, register},
        output_claim::OutputClaim,
        publication::Publication,
        staging::Staging,
    },
    std::sync::Arc,
    tokio::sync::Mutex,
};

/// Where a build is interrupted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Registered,
    Announced,
    SetAside,
    Placed,
    Carried,
    PartlyCleared,
    Cleared,
    /// While the specifications and further addresses of a website are
    /// added, which happens after the exchange.
    PartlyAdded,
}

const STEPS: [Step; 8] = [
    Step::Registered,
    Step::Announced,
    Step::SetAside,
    Step::Placed,
    Step::Carried,
    Step::PartlyCleared,
    Step::Cleared,
    Step::PartlyAdded,
];

/// The page of a specification and a further address of it.
const ADDED: [&str; 2] = ["spec/index.html", "specification/index.html"];

/// A folder in which a target is published again and again.
struct Site {
    root:         async_fs_io::TempDir,
    destination:  PathBuf,
    coordination: Arc<Mutex<()>>,
    // bounded: the fixture's contained target.
    nested:       Vec<String>,
}

impl Site {
    async fn new(nested: &[&str]) -> Result<Self> {
        let root = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
        Ok(Self {
            destination: root.path().join("spec"),
            root,
            coordination: Arc::new(Mutex::new(())),
            nested: nested.iter().map(|path| (*path).to_owned()).collect(),
        })
    }

    fn ticket() -> Ticket {
        Ticket {
            session:   Uuid::new_v4().to_string(),
            sequence:  1,
            job:       Uuid::new_v4().to_string(),
            project:   "urn:project".into(),
            target:    "urn:target".into(),
            source:    None,
            replaces:  None,
            successor: None,
        }
    }

    async fn register(&self, ticket: &Ticket) -> Result<()> {
        ensure!(
            register(
                self.destination.clone(),
                ticket.clone(),
                OutputClaim::default(),
                self.coordination.clone(),
                self.nested.clone(),
            )
            .await?
        );
        Ok(())
    }

    /// Write a generation with `page` to `folder`, all under one published
    /// name. The input revision stands for content that the name lacks.
    async fn generation(folder: &Path, page: &str) -> Result<()> {
        let manifest = PublicationManifest {
            version:        1,
            project:        "urn:project".into(),
            target:         "urn:target".into(),
            input_revision: format!("urn:revision:{page}"),
            plan:           "urn:plan".into(),
            plan_snapshot:  "urn:snapshot".into(),
            scope:          None,
            profile:        None,
            renderer:       "website".into(),
            job:            "the-same-name".into(),
            diagnostics:    Vec::new(),
            policy:         Default::default(),
            books:          Vec::new(),
            pdf:            None,
            rdf:            None,
            files:          vec!["index.html".into()], // bounded: one page.
        };
        async_fs_io::ensure_dir(folder).await?;
        async_fs_io::write_bytes(
            folder.join(MANIFEST),
            grapharch_yaml::to_string(&manifest)?.as_bytes(),
        )
        .await?;
        async_fs_io::write_bytes(folder.join("index.html"), page.as_bytes())
            .await?;
        Ok(())
    }

    async fn publish(&self, page: &str) -> Result<()> {
        let ticket = Self::ticket();
        self.register(&ticket).await?;
        let stage = Staging::new(&self.destination).await?;
        Self::generation(&stage.path, page).await?;
        let result = promote(
            &stage,
            self.destination.clone(),
            ticket,
            self.coordination.clone(),
            self.nested.clone(),
        )
        .await;
        ensure!(stage.finish(result).await?);
        Ok(())
    }

    /// Add the files that a website gets after the exchange: all are listed,
    /// and then `written` of them are written.
    async fn add(&self, page: &str, written: usize) -> Result<()> {
        let bytes = async_fs_io::read_bounded(
            self.destination.join(MANIFEST),
            METADATA_LIMIT as usize,
        )
        .await?;
        let mut website = Publication {
            directory:   self.destination.clone(),
            manifest:    grapharch_yaml::from_slice(&bytes)?,
            source:      self.destination.clone(),
            later_links: None,
        };
        website.adopt(ADDED.map(str::to_owned)).await?;
        for file in &ADDED[..written] {
            let path = self.destination.join(file);
            async_fs_io::ensure_dir(path.parent().expect("a folder")).await?;
            async_fs_io::write_bytes(path, page.as_bytes()).await?;
        }
        Ok(())
    }

    /// Publish `page` up to and including `last`, and stop there.
    async fn interrupt(&self, page: &str, last: Step) -> Result<()> {
        let ticket = Self::ticket();
        self.register(&ticket).await?;
        let stage = self.root.path().join(format!("stage-{}", ticket.job));
        Self::generation(&stage, page).await?;
        let (destination, nested) =
            (self.destination.clone(), self.nested.clone());
        async_fs_io::with_blocking_fs(move |filesystem| {
            let request =
                destination.with_file_name(".grapharch-spec.request.yaml");
            let exchange =
                Exchange::new(filesystem, &destination, &request, &ticket)?;
            if last >= Step::Announced {
                exchange.announce(&stage, &nested)?;
            }
            if last >= Step::SetAside {
                exchange.set_aside()?;
            }
            if last >= Step::Placed {
                exchange.place(&stage)?;
            }
            if last >= Step::Carried {
                Nested::new(&nested).carry(
                    filesystem,
                    &exchange.backup,
                    &destination,
                )?;
            }
            if last >= Step::PartlyCleared {
                filesystem.remove_file(exchange.backup.join(MANIFEST))?;
            }
            if last >= Step::Cleared {
                exchange.clear()?;
            }
            Ok::<_, anyhow::Error>(())
        })
        .await?;
        if last == Step::PartlyAdded {
            self.add(page, 1).await?;
        }
        Ok(())
    }

    async fn read(&self, path: &str) -> Result<String> {
        Ok(
            async_fs_io::read_string_bounded(self.destination.join(path), 1024)
                .await?,
        )
    }

    fn backups(&self) -> Result<usize> {
        Ok(std::fs::read_dir(self.root.path())?
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".grapharch-backup-")
            })
            .count())
    }
}

/// Both generations have the same published name, so only the digest of the
/// manifest tells them apart.
#[tokio::test]
async fn a_build_recovers_from_an_interruption_at_every_step() -> Result<()> {
    for step in STEPS {
        let site = Site::new(&["inner"]).await?;
        site.publish("first").await?;
        site.add("first", 2).await?;
        // The output of a contained target, which is not in the manifest.
        async_fs_io::create_dir(site.destination.join("inner")).await?;
        async_fs_io::write_bytes(
            site.destination.join("inner/page.html"),
            b"contained",
        )
        .await?;
        site.interrupt("second", step).await?;
        site.register(&Site::ticket()).await?;
        let expected = if step >= Step::Placed {
            "second"
        } else {
            "first"
        };
        assert_eq!(
            site.read("index.html").await?,
            expected,
            "{step:?}"
        );
        assert_eq!(
            site.read("inner/page.html").await?,
            "contained",
            "{step:?}"
        );
        assert_eq!(site.backups()?, 0, "{step:?}");
        if step < Step::Placed {
            for file in ADDED {
                assert_eq!(site.read(file).await?, "first", "{step:?}");
            }
        }
        site.publish("third").await?;
        assert_eq!(
            site.read("index.html").await?,
            "third",
            "{step:?}"
        );
        // The next build adds its own.
        assert!(site.read(ADDED[0]).await.is_err(), "{step:?}");
        site.add("third", 2).await?;
        assert_eq!(site.read(ADDED[1]).await?, "third", "{step:?}");
        assert_eq!(
            site.read("inner/page.html").await?,
            "contained",
            "{step:?}"
        );
        site.root.remove().await?;
    }
    Ok(())
}

#[tokio::test]
async fn an_output_with_the_same_name_but_other_content_is_not_taken_for_the_new_one()
-> Result<()> {
    let site = Site::new(&[]).await?;
    site.publish("first").await?;
    site.interrupt("second", Step::Placed).await?;
    Site::generation(&site.destination, "another").await?;
    let error = site.register(&Site::ticket()).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("inconsistent generation metadata"),
        "{error:#}"
    );
    // Neither of the two is removed.
    assert_eq!(site.read("index.html").await?, "another");
    assert_eq!(site.backups()?, 1);
    site.root.remove().await?;
    Ok(())
}
