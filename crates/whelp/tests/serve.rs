use std::process::Command;

fn whelp(url: &str) -> String {
    let bin = env!("CARGO_BIN_EXE_whelp");
    let out = Command::new(bin)
        .args(["serve", url])
        .output()
        .expect("failed to run whelp");
    assert!(out.status.success(), "whelp exited non-zero for {url}");
    String::from_utf8(out.stdout).expect("stdout not utf-8")
}

#[test]
fn home_page() {
    let out = whelp("gemini://i-am.love/");
    assert!(out.starts_with("TTL: 60\n20 text/gemini"), "home: {out}");
    assert!(out.contains("---\n"));
    assert!(out.contains("gemspace"), "home body: {out}");
}

#[test]
fn about_page() {
    let out = whelp("gemini://i-am.love/about");
    assert!(out.starts_with("TTL: 60\n20 text/gemini"), "about: {out}");
    assert!(out.contains("---\n"));
    assert!(out.contains("programmer"), "about body: {out}");
}

#[test]
fn posts_index() {
    let out = whelp("gemini://i-am.love/posts");
    assert!(out.starts_with("TTL: 60\n20 text/gemini"), "posts: {out}");
    assert!(out.contains("---\n"));
}

#[test]
fn posts_trailing_slash_stripped() {
    let out = whelp("gemini://i-am.love/posts/");
    assert!(out.starts_with("TTL: 60\n20 text/gemini"), "posts/: {out}");
    assert!(out.contains("---\n"));
}

#[test]
fn hello_post() {
    let out = whelp("gemini://i-am.love/posts/2026-04-30-hello");
    assert!(out.starts_with("TTL: 60\n20 text/gemini"), "hello post: {out}");
    assert!(out.contains("---\n"));
    assert!(out.contains("hello, geminispace"), "hello body: {out}");
}

#[test]
fn echo_with_query() {
    let out = whelp("gemini://i-am.love/echo?msg=hi");
    assert!(out.starts_with("TTL: 0\n20 text/gemini"), "echo: {out}");
    assert!(out.contains("query: msg=hi"), "echo body: {out}");
}

#[test]
fn echo_no_query() {
    let out = whelp("gemini://i-am.love/echo");
    assert!(out.starts_with("TTL: 0\n20 text/gemini"), "echo no query: {out}");
    assert!(out.contains("---\n"));
}

#[test]
fn about_query_rejected() {
    let out = whelp("gemini://i-am.love/about?ignored=1");
    assert!(out.starts_with("TTL: 0\n59 "), "about?x=1: {out}");
    assert!(out.contains("---\n"));
}

#[test]
fn not_found() {
    let out = whelp("gemini://i-am.love/missing");
    assert!(out.starts_with("TTL: 60\n51 not found"), "not-found: {out}");
}

#[test]
fn invalid_url_emits_valid_wire() {
    let bin = env!("CARGO_BIN_EXE_whelp");
    let out = Command::new(bin)
        .args(["serve", "not-a-url"])
        .output()
        .expect("failed to run whelp");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.starts_with("TTL: 0\n59 "), "bad-url: {stdout}");
    assert!(stdout.contains("---\n"));
}

#[test]
fn static_page_has_header_sentinel() {
    let out = whelp("gemini://i-am.love/");
    assert!(out.contains("=== CAPSULE HEADER ==="), "header sentinel missing from /: {out}");
}

#[test]
fn static_page_has_footer_sentinel() {
    let out = whelp("gemini://i-am.love/");
    assert!(out.contains("made up by hand"), "footer sentinel missing from /: {out}");
}

#[test]
fn dynamic_page_has_header_sentinel() {
    let out = whelp("gemini://i-am.love/echo");
    assert!(out.contains("=== CAPSULE HEADER ==="), "header sentinel missing from /echo: {out}");
}

#[test]
fn dynamic_page_has_footer_sentinel() {
    let out = whelp("gemini://i-am.love/echo");
    assert!(out.contains("made up by hand"), "footer sentinel missing from /echo: {out}");
}

#[test]
fn error_response_no_header_sentinel() {
    let out = whelp("gemini://i-am.love/missing");
    assert!(!out.contains("=== CAPSULE HEADER ==="), "51 response must not have header: {out}");
}

#[test]
fn bad_request_no_header_sentinel() {
    let out = whelp("gemini://i-am.love/about?x=1");
    assert!(!out.contains("=== CAPSULE HEADER ==="), "59 response must not have header: {out}");
}
