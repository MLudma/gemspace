use url::{Host, Url};

pub fn is_valid_gemini_uri_or_domain(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }

    let full = if s.starts_with("gemini://") {
        s.to_string()
    } else if s.starts_with("//") {
        format!("gemini:{}", s)
    } else {
        format!("gemini://{}", s)
    };

    let url = match Url::parse(&full) {
        Ok(u) => u,
        Err(_) => return false,
    };

    url.scheme() == "gemini"
        && matches!(url.host(), Some(Host::Domain(domain)) if is_valid_domain(domain))
}

fn is_valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.split('.').count() >= 2
        && d.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.chars().next().unwrap().is_ascii_alphanumeric()
                && label.chars().last().unwrap().is_ascii_alphanumeric()
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}
