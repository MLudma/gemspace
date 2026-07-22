use std::io;
use std::io::Write;

use crate::response::Response;

pub fn write<W: Write>(out: &mut W, r: &Response) -> io::Result<()> {
    debug_assert!(r.ttl.is_some(), "ttl must be resolved before wire emission");
    let ttl = r.ttl.unwrap_or(0);
    writeln!(out, "TTL: {ttl}")?;
    writeln!(out, "{} {}", r.status, r.meta)?;
    out.write_all(b"---\n")?;
    out.write_all(&r.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emit(r: &Response) -> Vec<u8> {
        let mut buf = Vec::new();
        write(&mut buf, r).unwrap();
        buf
    }

    #[test]
    fn gemtext_response() {
        let r = Response::gemtext("# Hello\n").with_ttl(60);
        let out = emit(&r);
        assert_eq!(
            out,
            b"TTL: 60\n20 text/gemini; charset=utf-8\n---\n# Hello\n"
        );
    }

    #[test]
    fn not_found_response() {
        let r = Response::not_found();
        let out = emit(&r);
        assert_eq!(out, b"TTL: 60\n51 not found\n---\n");
    }

    #[test]
    fn redirect_temporary() {
        let r = Response::redirect_temporary("gemini://i-am.love/new");
        let out = emit(&r);
        assert_eq!(out, b"TTL: 0\n30 gemini://i-am.love/new\n---\n");
    }

    #[test]
    fn redirect_permanent() {
        let r = Response::redirect_permanent("gemini://i-am.love/new");
        let out = emit(&r);
        assert_eq!(out, b"TTL: 86400\n31 gemini://i-am.love/new\n---\n");
    }
}
