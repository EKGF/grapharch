//! First-parent history of a set of files, from HEAD to the oldest commit.
//!
//! The files form a tree of their own. At each commit it is compared with the
//! tree of the parent, and a directory with the same object in both is not
//! read, so a commit costs what it changed, not the number of files.
use {
    super::PageRevision,
    anyhow::{Context, Result, ensure},
    gix::ObjectId,
    jiff::Timestamp,
    std::{collections::BTreeMap, path::Path},
};

/// Most commits examined for one repository.
const MAX_COMMITS: usize = 1_000_000;
/// Memory for objects that consecutive commits share.
const OBJECT_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// A file or directory in which the history of some files is wanted.
#[derive(Default)]
struct Wanted {
    /// The index of the file with this path.
    file:    Option<usize>,
    // bounded: the parts of the wanted paths.
    entries: BTreeMap<Vec<u8>, Wanted>,
}

impl Wanted {
    fn new(paths: &[String]) -> Self {
        let mut root = Self::default();
        for (index, path) in paths.iter().enumerate() {
            let mut at = &mut root;
            for part in path.split('/') {
                at = at.entries.entry(part.into()).or_default();
            }
            at.file = Some(index);
        }
        root
    }

    /// The wanted entries of the tree `id`; none when there is no such tree.
    fn read(
        &self,
        repo: &gix::Repository,
        id: Option<ObjectId>,
    ) -> Result<BTreeMap<&[u8], ObjectId>> {
        let mut entries = BTreeMap::new(); // bounded: the wanted entries.
        let Some(id) = id else { return Ok(entries) };
        // A file may have been a directory before, or the reverse.
        let Ok(tree) = repo.find_object(id)?.try_into_tree() else {
            return Ok(entries)
        };
        for entry in tree.iter() {
            let entry = entry?;
            if let Some((name, _)) =
                self.entries.get_key_value::<[u8]>(entry.filename())
            {
                entries.insert(name.as_slice(), entry.object_id());
            }
        }
        Ok(entries)
    }

    /// Add to `changed` the files in the tree `here` whose content is not
    /// that in the tree `before`.
    fn changed(
        &self,
        repo: &gix::Repository,
        here: ObjectId,
        before: Option<ObjectId>,
        changed: &mut Vec<usize>,
    ) -> Result<()> {
        let now = self.read(repo, Some(here))?;
        let then = self.read(repo, before)?;
        for (name, id) in now {
            let previous = then.get(name).copied();
            if previous == Some(id) {
                continue
            }
            let wanted = &self.entries[name];
            changed.extend(wanted.file);
            if !wanted.entries.is_empty() {
                wanted.changed(repo, id, previous, changed)?;
            }
        }
        Ok(())
    }
}

/// The oldest and the newest change of each repository-relative path that
/// exists at HEAD of `root` or did before.
pub(super) fn changes(
    root: &Path,
    paths: &[String],
) -> Result<BTreeMap<String, PageRevision>> {
    let mut repo = gix::open(root).context("open Git repository")?;
    repo.object_cache_size_if_unset(OBJECT_CACHE_BYTES);
    let wanted = Wanted::new(paths);
    let mut found: BTreeMap<String, PageRevision> = BTreeMap::new(); // bounded: paths.
    let mut current = Some(repo.head_commit()?.id);
    let mut walked = 0;
    let mut changed = Vec::new(); // bounded: paths.
    while let Some(id) = current.take() {
        walked += 1;
        ensure!(
            walked <= MAX_COMMITS,
            "Git history exceeds {MAX_COMMITS} commits"
        );
        let commit = repo.find_commit(id)?;
        let tree = commit.tree_id()?.detach();
        let parent = commit.parent_ids().next().map(|id| id.detach());
        // Without the parent, at a shallow boundary, the oldest observed
        // commit owns the rest.
        let parent_tree = match parent.map(|id| repo.find_commit(id)) {
            Some(Ok(parent)) => Some(parent.tree_id()?.detach()),
            _ => None,
        };
        changed.clear();
        if parent_tree != Some(tree) {
            wanted.changed(&repo, tree, parent_tree, &mut changed)?;
        }
        if !changed.is_empty() {
            let signature = commit.author()?;
            let date = Timestamp::from_second(signature.time()?.seconds)
                .context("invalid Git timestamp")?;
            for index in &changed {
                found
                    .entry(paths[*index].clone())
                    .and_modify(|revision| revision.created = date)
                    .or_insert_with(|| {
                        PageRevision {
                            date,
                            author: signature.name.to_string(),
                            created: date,
                        }
                    });
            }
        }
        current = parent_tree.and(parent);
    }
    Ok(found)
}
