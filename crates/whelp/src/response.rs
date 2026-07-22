pub struct Response {
    pub status: u16,
    pub meta: String,
    pub body: Vec<u8>,
    pub ttl: Option<u64>,
}

impl Response {
    pub fn gemtext(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 20,
            meta: "text/gemini; charset=utf-8".to_owned(),
            body: body.into(),
            ttl: None,
        }
    }

    pub fn raw(status: u16, meta: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            meta: meta.into(),
            body: body.into(),
            ttl: None,
        }
    }

    pub fn not_found() -> Self {
        Self {
            status: 51,
            meta: "not found".to_owned(),
            body: Vec::new(),
            ttl: Some(60),
        }
    }

    pub fn server_error() -> Self {
        Self {
            status: 59,
            meta: "Internal Server Error".to_owned(),
            body: Vec::new(),
            ttl: None,
        }
    }

    pub fn bad_request(reason: &str) -> Self {
        Self {
            status: 59,
            meta: reason.to_owned(),
            body: Vec::new(),
            ttl: None,
        }
    }

    #[allow(dead_code)]
    pub fn redirect_temporary(target: impl Into<String>) -> Self {
        Self {
            status: 30,
            meta: target.into(),
            body: Vec::new(),
            ttl: Some(0),
        }
    }

    #[allow(dead_code)]
    pub fn redirect_permanent(target: impl Into<String>) -> Self {
        Self {
            status: 31,
            meta: target.into(),
            body: Vec::new(),
            ttl: Some(86400),
        }
    }

    pub fn with_ttl(mut self, ttl: u64) -> Self {
        self.ttl = Some(ttl);
        self
    }

    pub fn input(prompt: impl Into<String>) -> Self {
        Self {
            status: 10,
            meta: prompt.into(),
            body: Vec::new(),
            ttl: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_ttl_sets_ttl() {
        let r = Response::gemtext("hello").with_ttl(999);
        assert_eq!(r.ttl, Some(999));
    }

    #[test]
    fn gemtext_ttl_is_none() {
        let r = Response::gemtext("hello");
        assert_eq!(r.ttl, None);
    }

    #[test]
    fn not_found_ttl() {
        assert_eq!(Response::not_found().ttl, Some(60));
    }

    #[test]
    fn redirect_ttls() {
        assert_eq!(Response::redirect_temporary("/foo").ttl, Some(0));
        assert_eq!(Response::redirect_permanent("/foo").ttl, Some(86400));
    }
}
