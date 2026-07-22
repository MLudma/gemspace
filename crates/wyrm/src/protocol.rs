use url::Url;

const MAX_REQUEST_BYTES: usize = 1026;

#[derive(Debug)]
pub struct Request {
    pub url: String,
    pub path: String,
    pub peer_cert_fingerprint: Option<String>,
}

#[derive(Debug)]
pub enum ParseError {
    Overflow,
    MissingCrlf,
    InvalidUtf8,
    InvalidUrl,
    WrongScheme,
    HostnameMismatch,
}

pub fn parse_request(buf: &[u8], hostname: &str) -> Result<Request, ParseError> {
    if buf.len() > MAX_REQUEST_BYTES {
        return Err(ParseError::Overflow);
    }

    let crlf_pos = find_crlf(buf).ok_or(ParseError::MissingCrlf)?;
    let line = std::str::from_utf8(&buf[..crlf_pos]).map_err(|_| ParseError::InvalidUtf8)?;

    let url = Url::parse(line).map_err(|_| ParseError::InvalidUrl)?;

    if url.scheme() != "gemini" {
        return Err(ParseError::WrongScheme);
    }

    let url_host = url.host_str().unwrap_or("");
    if !url_host.eq_ignore_ascii_case(hostname) {
        return Err(ParseError::HostnameMismatch);
    }

    let path = {
        let p = url.path();
        if p.is_empty() {
            "/".to_owned()
        } else {
            p.to_owned()
        }
    };

    let url_string = url.as_str().to_owned();

    Ok(Request {
        url: url_string,
        path,
        peer_cert_fingerprint: None,
    })
}

fn find_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| w == b"\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(line: &str) -> Vec<u8> {
        format!("{line}\r\n").into_bytes()
    }

    #[test]
    fn well_formed_request() {
        let buf = req("gemini://example.com/foo/bar");
        let r = parse_request(&buf, "example.com").unwrap();
        assert_eq!(r.path, "/foo/bar");
        assert_eq!(r.url, "gemini://example.com/foo/bar");
    }

    #[test]
    fn root_path() {
        let buf = req("gemini://example.com/");
        let r = parse_request(&buf, "example.com").unwrap();
        assert_eq!(r.path, "/");
    }

    #[test]
    fn empty_path() {
        let buf = req("gemini://example.com");
        let r = parse_request(&buf, "example.com").unwrap();
        assert_eq!(r.path, "/");
    }

    #[test]
    fn hostname_case_insensitive() {
        let buf = req("gemini://EXAMPLE.COM/");
        let r = parse_request(&buf, "example.com").unwrap();
        assert_eq!(r.path, "/");
    }

    #[test]
    fn query_string_preserved_in_url() {
        let buf = req("gemini://example.com/api/echo?x=1");
        let r = parse_request(&buf, "example.com").unwrap();
        assert_eq!(r.url, "gemini://example.com/api/echo?x=1");
        assert_eq!(r.path, "/api/echo");
    }

    #[test]
    fn oversized_url() {
        let long = "gemini://example.com/".to_owned() + &"a".repeat(1025);
        let buf: Vec<u8> = format!("{long}\r\n").into_bytes();
        assert!(matches!(
            parse_request(&buf, "example.com"),
            Err(ParseError::Overflow)
        ));
    }

    #[test]
    fn exactly_at_limit_no_crlf() {
        let buf = vec![b'x'; MAX_REQUEST_BYTES];
        assert!(matches!(
            parse_request(&buf, "example.com"),
            Err(ParseError::MissingCrlf)
        ));
    }

    #[test]
    fn missing_crlf() {
        let buf = b"gemini://example.com/".to_vec();
        assert!(matches!(
            parse_request(&buf, "example.com"),
            Err(ParseError::MissingCrlf)
        ));
    }

    #[test]
    fn wrong_scheme() {
        let buf = req("https://example.com/");
        assert!(matches!(
            parse_request(&buf, "example.com"),
            Err(ParseError::WrongScheme)
        ));
    }

    #[test]
    fn hostname_mismatch_returns_53() {
        let buf = req("gemini://other.com/");
        assert!(matches!(
            parse_request(&buf, "example.com"),
            Err(ParseError::HostnameMismatch)
        ));
    }
}
