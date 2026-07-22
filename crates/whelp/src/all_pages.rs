use url::Url;

use crate::response::Response;

pub struct StaticEntry {
    pub path: &'static str,
    pub composed_body: &'static [u8],
    pub content_type: &'static str,
    pub cache_ttl_secs: u64,
    pub allow_query: bool,
    pub query_cache_ttl: u64,
}

pub struct DynamicMeta {
    pub cache_ttl_secs: u64,
    pub allow_query: bool,
    pub query_cache_ttl: u64,
    pub header_chain: &'static [u8],
    pub footer_chain: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/all_pages_generated.rs"));

fn compose_dynamic(meta: &DynamicMeta, response: Response) -> Response {
    if response.status != 20 || !response.meta.starts_with("text/gemini") {
        return response;
    }
    if meta.header_chain.is_empty() && meta.footer_chain.is_empty() {
        return response;
    }
    let mut composed =
        Vec::with_capacity(meta.header_chain.len() + response.body.len() + meta.footer_chain.len());
    composed.extend_from_slice(meta.header_chain);
    composed.extend_from_slice(&response.body);
    composed.extend_from_slice(meta.footer_chain);
    Response {
        body: composed,
        ..response
    }
}

pub fn route(url: &Url) -> Response {
    let raw = url.path();
    let path = if raw != "/" && raw.ends_with('/') {
        raw.trim_end_matches('/')
    } else {
        raw
    };

    let has_query = url.query().is_some();

    let prefix = "─────────────────\n=> / Go Back Home \n─────────────────\n\n";
    let prefix = prefix.as_bytes();
    let gemlog_prefix = "──────────────────────\n=> / Go Back Home \n=> /gemlog Go Back To Gemlog \n──────────────────────\n\n";
    let gemlog_prefix = gemlog_prefix.as_bytes();

    if let Some(resp) = dispatch_dynamic(path, url) {
        let meta = dynamic_meta(path).expect("dispatch hit implies meta hit");
        if !meta.allow_query && has_query {
            return Response::bad_request("query not allowed").with_ttl(0);
        }
        let resolved_ttl = resp.ttl.unwrap_or(if has_query {
            meta.query_cache_ttl
        } else {
            meta.cache_ttl_secs
        });
        let mut resp = compose_dynamic(&meta, resp);
        resp.ttl = Some(resolved_ttl);

        if url.path() != "/" {
            resp.body.splice(0..0, prefix.iter().copied());
        }

        return resp;
    }

    if let Some(entry) = STATIC_PAGES.iter().find(|e| e.path == path) {
        if !entry.allow_query && has_query {
            return Response::bad_request("query not allowed").with_ttl(0);
        }
        let mut resp = Response::raw(20, entry.content_type, entry.composed_body.to_vec());
        let resolved_ttl = resp.ttl.unwrap_or(if has_query {
            entry.query_cache_ttl
        } else {
            entry.cache_ttl_secs
        });
        resp.ttl = Some(resolved_ttl);

        if entry.content_type != "application/rss+xml" {
            if url.path() != "/" && !url.path().starts_with("/gemlog/gems") {
                resp.body.splice(0..0, prefix.iter().copied());
            } else if url.path().starts_with("/gemlog/gems") {
                resp.body.splice(0..0, gemlog_prefix.iter().copied());
            }
        }

        return resp;
    }

    Response::not_found()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_ttl_overrides_meta() {
        let url = Url::parse("gemini://i-am.love/echo").unwrap();
        let resp = route(&url);
        assert_eq!(resp.ttl, Some(0));
    }

    #[test]
    fn trailing_slash_stripped() {
        let url = Url::parse("gemini://i-am.love/posts/").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
    }

    #[test]
    fn root_not_stripped() {
        let url = Url::parse("gemini://i-am.love/").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
    }

    #[test]
    fn query_blocked_on_static() {
        let url = Url::parse("gemini://i-am.love/about?x=1").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 59);
    }

    #[test]
    fn query_allowed_on_echo() {
        let url = Url::parse("gemini://i-am.love/echo?msg=hi").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(body.contains("query: msg=hi"));
    }

    #[test]
    fn missing_returns_not_found() {
        let url = Url::parse("gemini://i-am.love/does-not-exist").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 51);
        assert_eq!(resp.ttl, Some(60));
    }

    #[test]
    fn static_page_has_header_sentinel() {
        let url = Url::parse("gemini://i-am.love/").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            body.contains("=== CAPSULE HEADER ==="),
            "missing header sentinel: {body}"
        );
    }

    #[test]
    fn static_page_has_footer_sentinel() {
        let url = Url::parse("gemini://i-am.love/").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            body.contains("made up by hand"),
            "missing footer sentinel: {body}"
        );
    }

    #[test]
    fn dynamic_page_has_header_sentinel() {
        let url = Url::parse("gemini://i-am.love/echo").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            body.contains("=== CAPSULE HEADER ==="),
            "echo missing header: {body}"
        );
    }

    #[test]
    fn dynamic_page_has_footer_sentinel() {
        let url = Url::parse("gemini://i-am.love/echo").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 20);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            body.contains("made up by hand"),
            "echo missing footer: {body}"
        );
    }

    #[test]
    fn not_found_no_header_sentinel() {
        let url = Url::parse("gemini://i-am.love/missing").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 51);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            !body.contains("=== CAPSULE HEADER ==="),
            "error response must not have header"
        );
    }

    #[test]
    fn bad_request_no_header_sentinel() {
        let url = Url::parse("gemini://i-am.love/about?x=1").unwrap();
        let resp = route(&url);
        assert_eq!(resp.status, 59);
        let body = String::from_utf8(resp.body).unwrap();
        assert!(
            !body.contains("=== CAPSULE HEADER ==="),
            "59 response must not have header"
        );
    }

    #[test]
    fn static_query_cache_ttl_used_when_query_present() {
        // Build a StaticEntry directly to exercise the TTL resolution logic
        // without needing a live page with allow_query=true.
        let entry = StaticEntry {
            path: "/fake",
            composed_body: b"hello",
            content_type: "text/plain",
            cache_ttl_secs: 60,
            allow_query: true,
            query_cache_ttl: 30,
        };
        // Simulate what route() does for a static page with a query string.
        let has_query = true;
        let mut resp = Response::raw(20, entry.content_type, entry.composed_body.to_vec());
        let resolved_ttl = resp.ttl.unwrap_or(if has_query {
            entry.query_cache_ttl
        } else {
            entry.cache_ttl_secs
        });
        resp.ttl = Some(resolved_ttl);
        assert_eq!(
            resp.ttl,
            Some(30),
            "query_cache_ttl must be used when has_query=true"
        );
    }

    #[test]
    fn static_cache_ttl_used_when_no_query() {
        let entry = StaticEntry {
            path: "/fake",
            composed_body: b"hello",
            content_type: "text/plain",
            cache_ttl_secs: 60,
            allow_query: true,
            query_cache_ttl: 30,
        };
        let has_query = false;
        let mut resp = Response::raw(20, entry.content_type, entry.composed_body.to_vec());
        let resolved_ttl = resp.ttl.unwrap_or(if has_query {
            entry.query_cache_ttl
        } else {
            entry.cache_ttl_secs
        });
        resp.ttl = Some(resolved_ttl);
        assert_eq!(
            resp.ttl,
            Some(60),
            "cache_ttl_secs must be used when has_query=false"
        );
    }
}
