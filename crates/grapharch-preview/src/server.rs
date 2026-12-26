//! The HTTP side: files of the current site, with the live reload script in
//! its pages, and the event stream those pages listen to.
use {
    super::{
        deferred_pdf::DeferredPdf,
        generation::Generation,
        live_reload::LiveReload,
        status::Status,
    },
    anyhow::{Context, Result},
    axum::{
        Router,
        body::{Body, to_bytes},
        extract::{Request, State},
        http::{HeaderMap, HeaderValue, StatusCode, header},
        middleware::{self, Next},
        response::{
            IntoResponse,
            Response,
            sse::{Event, KeepAlive, Sse},
        },
        routing::get,
    },
    futures::{Stream, stream},
    std::sync::Arc,
    tokio::{
        net::TcpListener,
        sync::{mpsc, oneshot, watch},
    },
    tower::ServiceExt,
    tower_http::services::{ServeDir, ServeFile},
};

/// Largest page the live reload script is added to.
const PAGE_BYTES: usize = 64 * 1024 * 1024;

/// A request for the site with its PDFs compiled.
pub(crate) type PdfRequest =
    oneshot::Sender<std::result::Result<Arc<Generation>, String>>;

/// The preview server. Clones share one state.
#[derive(Clone)]
pub(crate) struct Server {
    /// Tells this run from an earlier one on the same port.
    session: Arc<str>,
    status:  watch::Receiver<Status>,
    pdfs:    mpsc::Sender<PdfRequest>,
}

impl Server {
    pub(crate) fn new(
        status: watch::Receiver<Status>,
        pdfs: mpsc::Sender<PdfRequest>,
    ) -> Self {
        Self {
            session: uuid::Uuid::new_v4().to_string().into(),
            status,
            pdfs,
        }
    }

    /// Serve until the builds end, then tell the open pages how they ended.
    pub(crate) async fn run(self, listener: TcpListener) -> Result<()> {
        let mut status = self.status.clone();
        let router = Router::new()
            .route(LiveReload::EVENTS, get(Self::events))
            .fallback(Self::file)
            .layer(middleware::from_fn(Self::local_only))
            .with_state(self);
        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                // An error means the builds have ended.
                while status.changed().await.is_ok() {}
            })
            .await
            .context("serve the preview")
    }

    /// Refuse requests that name another host. The server listens on this
    /// computer only, but a web page can point a domain of its own at it and
    /// would then read the site as its own.
    async fn local_only(request: Request, next: Next) -> Response {
        if !Self::names_this_computer(request.headers()) {
            return (
                StatusCode::FORBIDDEN,
                "grapharch serve answers requests to localhost only\n",
            )
                .into_response();
        }
        let mut response = next.run(request).await;
        // Every rebuild may change every file.
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        );
        response
    }

    fn names_this_computer(headers: &HeaderMap) -> bool {
        let Some(host) = headers
            .get(header::HOST)
            .and_then(|host| host.to_str().ok())
        else {
            return false;
        };
        let name = match host.rsplit_once(':') {
            Some((name, port))
                if port.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                name
            },
            _ => host,
        };
        name.eq_ignore_ascii_case("localhost") ||
            matches!(name, "127.0.0.1" | "[::1]")
    }

    async fn events(
        State(server): State<Self>,
    ) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
        let session = server.session;
        let mut status = server.status;
        // A new page first hears the current state.
        status.mark_changed();
        let events = stream::unfold(status, move |mut status| {
            let session = session.clone();
            async move {
                status.changed().await.ok()?;
                let event = status.borrow_and_update().event(&session);
                Some((Event::default().json_data(event), status))
            }
        });
        Sse::new(events).keep_alive(KeepAlive::default())
    }

    async fn file(
        State(server): State<Self>,
        mut request: Request,
    ) -> Response {
        // Times in seconds cannot tell two quick rebuilds apart.
        for name in [
            header::IF_MODIFIED_SINCE,
            header::IF_UNMODIFIED_SINCE,
            header::IF_RANGE,
        ] {
            request.headers_mut().remove(name);
        }
        let status = server.status.borrow().clone();
        let reload = LiveReload::new(status.version(&server.session));
        if let Some(waiting) = status.waiting() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                reload.inject(waiting.page(status.failure())),
            )
                .into_response();
        }
        let Some(site) = status.site else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let result = if request.uri().path().ends_with(".pdf") {
            server.pdf(&site, request).await
        } else {
            Self::from_site(&site, request).await
        };
        match result {
            Ok(response) => Self::with_reload(response, &reload).await,
            Err(error) => {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("{error:#}\n"),
                )
                    .into_response()
            },
        }
    }

    async fn from_site(
        site: &Generation,
        request: Request,
    ) -> Result<Response> {
        let _in_place = site.opening().await;
        let missing = ServeFile::new(site.site().join("404.html"));
        Ok(ServeDir::new(site.site())
            .not_found_service(missing)
            .oneshot(request)
            .await?
            .map(Body::new))
    }

    /// A PDF, compiled now if the preview build deferred it.
    async fn pdf(
        &self,
        site: &Generation,
        request: Request,
    ) -> Result<Response> {
        let mut probe = Request::new(Body::empty());
        *probe.uri_mut() = request.uri().clone();
        let response = Self::from_site(site, probe).await?;
        let length = response
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok()?.parse().ok());
        let deferred = length.is_some_and(DeferredPdf::has_length) &&
            to_bytes(response.into_body(), DeferredPdf::BYTES.len()).await? ==
                DeferredPdf::BYTES;
        if !deferred {
            return Self::from_site(site, request).await;
        }
        let (reply, compiled) = oneshot::channel();
        self.pdfs.send(reply).await.context("the preview stopped")?;
        let compiled = compiled
            .await
            .context("the preview stopped")?
            .map_err(anyhow::Error::msg)
            .context("the PDF could not be built")?;
        Self::from_site(&compiled, request).await
    }

    /// Add the live reload script to a complete HTML page.
    async fn with_reload(response: Response, reload: &LiveReload) -> Response {
        let html = response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"));
        if !html || response.status() == StatusCode::PARTIAL_CONTENT {
            return response;
        }
        let (mut parts, body) = response.into_parts();
        match to_bytes(body, PAGE_BYTES).await {
            Ok(page) => {
                parts.headers.remove(header::CONTENT_LENGTH);
                parts.headers.remove(header::ACCEPT_RANGES);
                Response::from_parts(
                    parts,
                    Body::from(reload.inject(page.into())),
                )
            },
            Err(error) => {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("read the page: {error}\n"),
                )
                    .into_response()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepted(host: &str) -> bool {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        Server::names_this_computer(&headers)
    }

    #[test]
    fn only_names_of_this_computer_are_answered() {
        for host in [
            "localhost:8770",
            "LOCALHOST",
            "127.0.0.1:1",
            "[::1]:80",
            "[::1]",
        ] {
            assert!(accepted(host), "{host}");
        }
        for host in [
            "example.org",
            "localhost.example.org:8770",
            "127.0.0.1.example.org",
        ] {
            assert!(!accepted(host), "{host}");
        }
        assert!(!Server::names_this_computer(&HeaderMap::new()));
    }
}
