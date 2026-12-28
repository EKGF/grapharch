//! A test that needs an environment of its own: the variables of a process
//! cannot change safely while other tests run in it.
use {
    anyhow::{Result, ensure},
    std::process::Output,
    tokio::process::Command,
};

const CHILD: &str = "GRAPHARCH_TEST_IN_OWN_PROCESS";

/// Run the test `name` of `module` again, which is the caller's
/// `module_path!()`, in a process that `environment` prepares, and return what
/// it printed. In that process this returns `None`, and the test does its work.
pub async fn output_of(
    module: &str,
    name: &str,
    environment: impl FnOnce(&mut Command),
) -> Result<Option<Output>> {
    if std::env::var_os(CHILD).is_some() {
        return Ok(None);
    }
    // The name of a test has no program in it.
    let name = match module.split_once("::") {
        Some((_, module)) => format!("{module}::{name}"),
        None => name.to_owned(),
    };
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args([name.as_str(), "--exact", "--nocapture"])
        .env(CHILD, "1");
    environment(&mut command);
    let output = command.output().await?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    ensure!(
        output.status.success() && stdout.contains("1 passed"),
        "{name} failed in its own process:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(Some(output))
}
