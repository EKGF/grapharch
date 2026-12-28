use {
    super::{Network, NetworkError, ResponseCache},
    crate::dataset::Dataset,
    anyhow::Result,
    std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    tokio::io::{AsyncReadExt, AsyncWriteExt},
    url::Url,
};

/// A host that gives every request the same `head`, and counts them.
async fn host(head: &'static str) -> Result<(Url, Arc<AtomicUsize>)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = Url::parse(&format!("http://{}/a", listener.local_addr()?))?;
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            seen.fetch_add(1, Ordering::SeqCst);
            let mut request = [0; 4096];
            let _ = stream.read(&mut request).await;
            let response = format!(
                "HTTP/1.1 {head}\r\nContent-Length: 0\r\nConnection: \
                 close\r\n\r\n"
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    Ok((url, count))
}

/// A path that forgets to pass the network on shows as an offline issue, not
/// as requests that nobody notices.
#[tokio::test]
async fn a_dataset_without_a_network_is_offline() -> Result<()> {
    let directory = tempfile::tempdir()?;
    for dataset in [
        Dataset::memory()?,
        Dataset::open(directory.path().join("store")).await?,
    ] {
        assert!(dataset.network().is_offline());
        let online = dataset.with_network(Network::online());
        assert!(!online.network().is_offline());
    }
    Ok(())
}

#[tokio::test]
async fn an_offline_build_sends_nothing() -> Result<()> {
    let (url, requests) = host("200 OK").await?;
    let error = Network::offline()
        .send(reqwest::Client::new().get(url.clone()))
        .await
        .unwrap_err();
    assert!(
        matches!(&error, NetworkError::Offline(refused) if *refused == url)
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn an_exhausted_rate_limit_ends_the_requests_to_that_host() -> Result<()>
{
    for head in [
        "403 Forbidden\r\nx-ratelimit-remaining: 0\r\nx-ratelimit-reset: \
         1798259709",
        "429 Too Many Requests\r\nx-ratelimit-reset: 1798259709",
    ] {
        let (url, requests) = host(head).await?;
        let (other, answered) = host("200 OK").await?;
        let network = Network::online();
        for _ in 0..3 {
            // A clone is the same build.
            let error = network
                .clone()
                .send(reqwest::Client::new().get(url.clone()))
                .await
                .unwrap_err();
            assert!(
                error.to_string().contains("resets at 2026-12-26T"),
                "{error}"
            );
        }
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        network
            .send(reqwest::Client::new().get(other))
            .await?
            .error_for_status()?;
        assert_eq!(answered.load(Ordering::SeqCst), 1);
    }
    Ok(())
}

#[tokio::test]
async fn a_refusal_for_another_reason_is_no_rate_limit() -> Result<()> {
    let (url, requests) =
        host("403 Forbidden\r\nx-ratelimit-remaining: 12").await?;
    let network = Network::online();
    for _ in 0..2 {
        let response = network
            .send(reqwest::Client::new().get(url.clone()))
            .await?;
        assert_eq!(response.status(), 403);
    }
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    Ok(())
}

#[tokio::test]
async fn recorded_answers_are_verified() -> Result<()> {
    let directory = async_fs_io::TempDir::create(std::env::temp_dir()).await?;
    let cache = ResponseCache::at(directory.path());
    let url = Url::parse("https://api.example.org/users/a")?;
    let base = Url::parse("https://api.example.org/users/b")?;
    assert_eq!(cache.lookup(&url).await?, None);
    let latin_1 = "text/plain; charset=ISO-8859-1";
    cache.store(&url, &base, Some(latin_1), b"answer").await?;
    let found = cache.lookup(&url).await?.expect("a recorded answer");
    assert_eq!(
        (
            found.body.as_slice(),
            found.base,
            found.content_type.as_deref()
        ),
        (&b"answer"[..], base, Some(latin_1))
    );
    let path = cache.record(&url);
    let record =
        async_fs_io::read_string_bounded_if_exists(&path, 4096).await?;
    let changed = record.expect("the record").replace("YW5zd2Vy", "b3RoZXIh");
    async_fs_io::write_bytes(&path, changed.as_bytes()).await?;
    let result = cache.lookup(&url).await;
    directory.remove().await?;
    assert!(result.is_err());
    Ok(())
}

/// Logins are for a project's own sources, in a build that may send them.
#[test]
fn only_a_build_that_asks_for_logins_uses_them() {
    assert!(!Network::online().uses_logins());
    assert!(!Network::offline().with_logins().uses_logins());
    let own = Network::online().with_logins();
    assert!(own.uses_logins() && own.clone().uses_logins());
    assert!(!own.without_logins().uses_logins());
}
