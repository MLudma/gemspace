#[allow(dead_code)]
pub fn from_extension(ext: &str) -> &'static str {
    match ext {
        "gmi" | "gemini" => "text/gemini; charset=utf-8",
        "txt" | "md" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}
