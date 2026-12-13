//! Restore one collected publication artifact, checking its size and digest.
use {
    crate::publication::renderers::engine::model::Plan,
    anyhow::{Result, ensure},
    base64::{Engine, engine::general_purpose::STANDARD},
    oxrdf::{NamedNode, Term},
    sha2::{Digest, Sha256},
    std::path::Path,
    tokio::io::AsyncWriteExt,
};

pub(super) async fn write(
    plan: &Plan,
    id: &NamedNode,
    output: &Path,
) -> Result<()> {
    let mut file = async_fs_io::AsyncFile::create(output).await?;
    restore(plan, id, &mut file).await?;
    file.flush().await?;
    Ok(())
}

async fn restore(
    plan: &Plan,
    id: &NamedNode,
    file: &mut (impl tokio::io::AsyncWrite + Unpin),
) -> Result<()> {
    let expected_size: u64 =
        plan.source.text(id, "contentSize").await?.parse()?;
    ensure!(
        expected_size <=
            crate::publication::core::family_limits::ARTIFACT_BYTES,
        "collected artifact exceeds byte budget"
    );
    let expected_digest = plan.source.text(id, "contentDigest").await?;
    let pattern = plan.source.pattern(
        &format!(
            "{id} {} ?chunk . ?chunk {} ?order ; {} ?data",
            crate::publication::core::namespace::term("chunk"),
            crate::publication::core::namespace::term("order"),
            crate::publication::core::namespace::term("base64")
        ),
        0,
    );
    let mut rows = plan
        .dataset
        .select(format!(
            "SELECT DISTINCT ?order ?data WHERE {{ {pattern} }} ORDER BY \
             ?order"
        ))
        .await?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut order = 0u64;
    while let Some(row) = rows.next().await? {
        let Term::Literal(position) = &row["order"] else {
            anyhow::bail!("artifact chunk order must be a literal")
        };
        ensure!(
            position.value().parse::<u64>()? == order,
            "artifact chunks must have consecutive orders"
        );
        let Term::Literal(data) = &row["data"] else {
            anyhow::bail!("artifact data must be a literal")
        };
        ensure!(
            data.value().len() <= 64 * 1024,
            "artifact chunk exceeds byte budget"
        );
        let data = STANDARD.decode(data.value())?;
        bytes += data.len() as u64;
        ensure!(
            bytes <= expected_size,
            "artifact exceeds declared size"
        );
        hash.update(&data);
        file.write_all(&data).await?;
        order += 1;
    }
    ensure!(
        bytes == expected_size &&
            hex::encode(hash.finalize()) == expected_digest,
        "artifact size or digest mismatch"
    );
    Ok(())
}
