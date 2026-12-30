//! Answers go to the browser compressed (gzip). The model of a whole plant is 24 MB of text,
//! which takes ten seconds over a slow connection; compressed it is about a twentieth.

use axum::http::{header, Extensions, HeaderMap, StatusCode, Version};
use tower_http::compression::predicate::{And, SizeAbove};
use tower_http::compression::{CompressionLayer, Predicate};
use tower_http::CompressionLevel;

type TextOnly = fn(StatusCode, Version, &HeaderMap, &Extensions) -> bool;

/// The fastest level: the servers have better things to do, and the next levels win little.
pub fn layer() -> CompressionLayer<And<SizeAbove, TextOnly>> {
    CompressionLayer::new()
        .quality(CompressionLevel::Fastest)
        .compress_when(SizeAbove::new(1024).and(text as TextOnly))
}

/// Pictures, PDF, Excel and programs are compressed already, and a stream of events must
/// not wait until there is enough to compress.
fn text(_: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim();
    kind != "text/event-stream"
        && (kind.starts_with("text/")
            || matches!(
                kind,
                "application/json" | "application/javascript" | "image/svg+xml"
            ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    async fn encoding(kind: &'static str, size: usize, accept: &str) -> Option<String> {
        let app = Router::new()
            .route(
                "/",
                get(move || async move { ([(header::CONTENT_TYPE, kind)], "x".repeat(size)) }),
            )
            .layer(layer());
        let req = Request::get("/")
            .header(header::ACCEPT_ENCODING, accept)
            .body(Body::empty())
            .unwrap_or_else(|e| panic!("{e}"));
        let r = app.oneshot(req).await.unwrap_or_else(|e| match e {});
        r.headers()
            .get(header::CONTENT_ENCODING)
            .map(|v| v.to_str().unwrap_or_default().to_string())
    }

    #[tokio::test]
    async fn only_large_text_and_only_when_asked() {
        let gzip = Some("gzip".to_string());
        assert_eq!(encoding("application/json", 5000, "gzip, br").await, gzip);
        assert_eq!(
            encoding("text/html; charset=utf-8", 5000, "gzip").await,
            gzip
        );
        assert_eq!(encoding("application/json", 5000, "identity").await, None);
        assert_eq!(encoding("application/json", 100, "gzip").await, None);
        assert_eq!(encoding("image/png", 5000, "gzip").await, None);
        assert_eq!(encoding("text/event-stream", 5000, "gzip").await, None);
    }
}
