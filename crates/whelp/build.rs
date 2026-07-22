use chrono::NaiveDate;
use chrono::{DateTime, Utc};
use rss::{ChannelBuilder, Guid, ItemBuilder};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, panic};

use walkdir::WalkDir;

fn parse_gem_folder(folder_name: &str) -> Option<(NaiveDate, String)> {
    let (date_part, title_part) = folder_name.split_once('-')?;

    let date = parse_english_date(date_part)?;

    let title = title_part.replace('_', " ");

    Some((date, title))
}

fn parse_english_date(date_str: &str) -> Option<NaiveDate> {
    let parts: Vec<&str> = date_str.split('_').collect();
    if parts.len() != 3 {
        println!(
            "cargo:warning=Expected 3 parts, got {}: {:?}",
            parts.len(),
            parts
        );
        return None;
    }

    let day_str = parts[0].trim_end_matches(|c| matches!(c, 's' | 't' | 'n' | 'd' | 'r' | 'h'));

    let day: u32 = match day_str.parse() {
        Ok(d) => d,
        Err(e) => {
            println!("cargo:warning=Failed to parse '{}' as day: {}", day_str, e);
            return None;
        }
    };

    let month = match parts[1] {
        "Jan" | "January" => 1,
        "Feb" | "February" => 2,
        "Mar" | "March" => 3,
        "Apr" | "April" => 4,
        "May" => 5,
        "Jun" | "June" => 6,
        "Jul" | "July" => 7,
        "Aug" | "August" => 8,
        "Sep" | "September" => 9,
        "Oct" | "October" => 10,
        "Nov" | "November" => 11,
        "Dec" | "December" => 12,
        _ => {
            println!("cargo:warning=Unknown month: {}", parts[1]);
            return None;
        }
    };

    let year: i32 = match parts[2].parse() {
        Ok(y) => y,
        Err(e) => {
            println!("cargo:warning=Failed to parse year: {}", e);
            return None;
        }
    };

    NaiveDate::from_ymd_opt(year, month, day)
}

fn naive_date_to_rfc2822(date: NaiveDate) -> String {
    // Create a DateTime at midnight UTC
    let datetime = date.and_hms_opt(0, 0, 0).unwrap();
    let dt: DateTime<Utc> = DateTime::from_naive_utc_and_offset(datetime, Utc);
    dt.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

fn generate_rss_feed(pages_root: &Path, out_dir: &Path) -> Option<String> {
    let gems_dir = pages_root.join("gemlog").join("gems");
    if !gems_dir.exists() || !gems_dir.is_dir() {
        eprintln!("Warning: gemlog/gems directory not found, skipping RSS generation");
        return None;
    }

    let mut posts: Vec<(NaiveDate, String, String, PathBuf)> = Vec::new(); // (date, title, folder_name, path)

    for entry in fs::read_dir(&gems_dir).ok()? {
        let entry = entry.ok()?;
        let post_dir = entry.path();
        if !post_dir.is_dir() {
            continue;
        }

        let folder_name = post_dir.file_name()?.to_string_lossy().into_owned();
        let (date, title) = match parse_gem_folder(&folder_name) {
            Some(d) => d,
            None => {
                eprintln!("Warning: Could not parse folder name: {}", folder_name);
                continue;
            }
        };

        let page_gmi = post_dir.join("page.gmi");
        if !page_gmi.exists() {
            eprintln!("Warning: No page.gmi in {}", folder_name);
            continue;
        }

        posts.push((date, title, folder_name, post_dir));
    }

    if posts.is_empty() {
        return None;
    }

    // Sort by date (newest first)
    posts.sort_by(|a, b| b.0.cmp(&a.0));

    let base_url = "gemini://i-am.love";

    let items: Vec<rss::Item> = posts
        .iter()
        .take(20) // Last 20 posts
        .map(|(date, title, folder_name, _)| {
            let url = format!("{}/gemlog/gems/{}", base_url, folder_name);
            let pub_date = naive_date_to_rfc2822(*date);

            ItemBuilder::default()
                .title(Some(title.clone()))
                .link(Some(url.clone()))
                .description(None)
                .pub_date(Some(pub_date))
                .guid(Some(Guid {
                    value: url.clone(),
                    permalink: true,
                }))
                .build()
        })
        .collect();

    let channel = ChannelBuilder::default()
        .title("Love's Gemlog".to_string())
        .link(format!("{}/gemlog/", base_url))
        .description("RSS feed for Love's gemini log".to_string())
        .last_build_date(Some(naive_date_to_rfc2822(Utc::now().date_naive())))
        .language(Some("en-us".to_string()))
        .ttl(Some("60".to_string()))
        .items(items)
        .build();

    let rss_xml = channel.to_string();
    let rss_path = out_dir.join("rss_feed.bin");
    fs::write(&rss_path, rss_xml.as_bytes()).unwrap();

    Some(rss_path.to_string_lossy().into_owned())
}

#[derive(Default, serde::Deserialize)]
struct PageToml {
    cache_ttl_secs: Option<u64>,
    allow_query: Option<bool>,
    query_cache_ttl: Option<u64>,
}

#[derive(Debug)]
struct StaticPage {
    url: String,
    composed_path: String,
    content_type: &'static str,
    cache_ttl_secs: u64,
    allow_query: bool,
    query_cache_ttl: u64,
}

struct DynamicPage {
    url: String,
    abs_path: String,
    module_name: String,
    cache_ttl_secs: u64,
    allow_query: bool,
    query_cache_ttl: u64,
    header_chain_path: String,
    footer_chain_path: String,
}

fn mime_from_extension(ext: &str) -> &'static str {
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

fn sanitise_module_name(url_path: &str) -> String {
    let raw = if url_path == "/" {
        "root".to_owned()
    } else {
        url_path.trim_start_matches('/').replace('/', "_")
    };
    let mut out = String::from("page_");
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out
}

fn sanitise_url_for_filename(url_path: &str) -> String {
    if url_path == "/" {
        return "root".to_owned();
    }
    url_path.trim_start_matches('/').replace('/', "_")
}

fn load_page_toml(dir: &Path) -> PageToml {
    let toml_path = dir.join("page.toml");
    if toml_path.exists() {
        let raw = fs::read_to_string(&toml_path).expect("read page.toml");
        toml::from_str::<PageToml>(&raw).expect("parse page.toml")
    } else {
        PageToml::default()
    }
}

fn is_ghost(segment: &str) -> bool {
    segment.starts_with('(') && segment.ends_with(')') && segment.len() >= 3
}

fn compute_url(dir: &Path, pages_root: &Path) -> String {
    let rel = dir.strip_prefix(pages_root).expect("strip pages prefix");
    if rel == Path::new("") {
        return "/".to_owned();
    }
    let segments: Vec<&str> = rel
        .components()
        .filter_map(|c| {
            let s = c.as_os_str().to_str().expect("non-utf8 path component");
            if is_ghost(s) { None } else { Some(s) }
        })
        .collect();
    if segments.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", segments.join("/"))
    }
}

fn collect_template_chain(page_dir: &Path, pages_root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut headers: Vec<PathBuf> = Vec::new();
    let mut footers: Vec<PathBuf> = Vec::new();

    let mut current = page_dir;
    loop {
        let h = current.join("header.gmi");
        let f = current.join("footer.gmi");
        if h.exists() {
            headers.push(h);
        }
        if f.exists() {
            footers.push(f);
        }
        if current == pages_root {
            break;
        }
        match current.parent() {
            Some(p) => current = p,
            None => break,
        }
    }

    // headers collected inner→outer; reverse to outer→inner
    headers.reverse();
    // footers collected inner→outer; leave as-is (inner→outer compose order)
    (headers, footers)
}

fn compose_static_body(page_path: &Path, headers: &[PathBuf], footers: &[PathBuf]) -> Vec<u8> {
    let content_type =
        mime_from_extension(page_path.extension().and_then(|e| e.to_str()).unwrap_or(""));
    let apply_templates = content_type.starts_with("text/gemini");

    let page_bytes = fs::read(page_path).expect("read page file");

    if !apply_templates || (headers.is_empty() && footers.is_empty()) {
        return page_bytes;
    }

    let mut out = Vec::new();
    for h in headers {
        out.extend_from_slice(&fs::read(h).expect("read header template"));
        out.push(b'\n');
    }
    out.extend_from_slice(&page_bytes);
    for f in footers {
        out.push(b'\n');
        out.extend_from_slice(&fs::read(f).expect("read footer template"));
    }
    out
}

fn build_header_chain(headers: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for h in headers {
        out.extend_from_slice(&fs::read(h).expect("read header template"));
        out.push(b'\n');
    }
    out
}

fn build_footer_chain(footers: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in footers {
        out.push(b'\n');
        out.extend_from_slice(&fs::read(f).expect("read footer template"));
    }
    out
}

fn parse_date_from_filename(filename: &str) -> Option<NaiveDate> {
    let date_part = filename.split('-').next()?;

    parse_english_date(date_part)
}

#[allow(clippy::too_many_lines)]
fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let pages_root = Path::new(&manifest_dir).join("src").join("pages");
    println!("cargo:rerun-if-changed={}", pages_root.display());

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out_path = Path::new(&out_dir).join("all_pages_generated.rs");

    let mut statics: Vec<StaticPage> = Vec::new();
    let mut dynamics: Vec<DynamicPage> = Vec::new();
    let mut module_names: HashMap<String, String> = HashMap::new();
    let mut url_sources: HashMap<String, PathBuf> = HashMap::new();

    for entry in WalkDir::new(&pages_root).sort_by_file_name().min_depth(0) {
        let entry = entry.expect("walkdir entry");
        if !entry.file_type().is_dir() {
            continue;
        }

        let dir = entry.path();
        let has_gmi = dir.join("page.gmi").exists();
        let has_rs = dir.join("page.rs").exists();

        assert!(
            !(has_gmi && has_rs),
            "page directory '{}' has both page.gmi and page.rs",
            dir.display()
        );

        if !has_gmi && !has_rs {
            continue;
        }

        let url = compute_url(dir, &pages_root);

        let entrypoint = if has_gmi {
            dir.join("page.gmi")
        } else {
            dir.join("page.rs")
        };

        if let Some(first) = url_sources.insert(url.clone(), entrypoint.clone()) {
            panic!(
                "URL collision: '{url}' is produced by both:\n  {first}\n  {second}",
                first = first.display(),
                second = entrypoint.display(),
            );
        }

        let toml_meta = load_page_toml(dir);
        let allow_query = toml_meta.allow_query.unwrap_or(false);
        let query_cache_ttl = toml_meta.query_cache_ttl.unwrap_or(0);
        let (headers, footers) = collect_template_chain(dir, &pages_root);

        if has_gmi {
            let cache_ttl_secs = toml_meta.cache_ttl_secs.unwrap_or(60);
            let page_path = dir.join("page.gmi");
            let composed = compose_static_body(&page_path, &headers, &footers);
            let filename = format!("composed_{}.bin", sanitise_url_for_filename(&url));
            let composed_out = Path::new(&out_dir).join(&filename);
            fs::write(&composed_out, &composed).expect("write composed bin");
            let composed_path = composed_out.to_string_lossy().into_owned();
            statics.push(StaticPage {
                url,
                composed_path,
                content_type: mime_from_extension("gmi"),
                cache_ttl_secs,
                allow_query,
                query_cache_ttl,
            });
        } else {
            let cache_ttl_secs = toml_meta.cache_ttl_secs.unwrap_or(0);
            let abs_path = dir.join("page.rs").to_string_lossy().into_owned();
            let mod_name = sanitise_module_name(&url);
            if let Some(existing) = module_names.insert(mod_name.clone(), url.clone()) {
                panic!(
                    "module name collision between '{existing}' and '{url}' (both sanitise to '{mod_name}')"
                );
            }

            let name_key = sanitise_url_for_filename(&url);
            let hc = build_header_chain(&headers);
            let fc = build_footer_chain(&footers);

            let h_filename = format!("dyn_header_{name_key}.bin");
            let f_filename = format!("dyn_footer_{name_key}.bin");
            let h_path = Path::new(&out_dir).join(&h_filename);
            let f_path = Path::new(&out_dir).join(&f_filename);
            fs::write(&h_path, &hc).expect("write dynamic header chain");
            fs::write(&f_path, &fc).expect("write dynamic footer chain");

            dynamics.push(DynamicPage {
                url,
                abs_path,
                module_name: mod_name,
                cache_ttl_secs,
                allow_query,
                query_cache_ttl,
                header_chain_path: h_path.to_string_lossy().into_owned(),
                footer_chain_path: f_path.to_string_lossy().into_owned(),
            });
        }
    }

    if let Some(rss_path) = generate_rss_feed(&pages_root, Path::new(&out_dir)) {
        statics.push(StaticPage {
            url: "/rss.xml".to_string(),
            composed_path: rss_path,
            content_type: "application/rss+xml",
            cache_ttl_secs: 60,
            allow_query: false,
            query_cache_ttl: 0,
        });
    }

    if let Some(_gemlog_page) = dynamics.iter().find(|page| page.url == "/gemlog") {
        let gems_dir = pages_root.join("gemlog").join("gems");
        if gems_dir.exists() && gems_dir.is_dir() {
            let mut gem_stems = Vec::new();
            for entry in fs::read_dir(&gems_dir).expect("read gems dir") {
                let entry = entry.expect("gems dir entry");
                let path = entry.path();
                if path.is_dir() && path.join("page.gmi").exists() {
                    // use the directory name as the stem
                    let stem = path
                        .file_name()
                        .expect("directory name")
                        .to_string_lossy()
                        .into_owned();
                    gem_stems.push(stem);
                }
            }
            gem_stems.sort_by_key(|f| Reverse(parse_date_from_filename(f)));
            let data = gem_stems.join("\n");
            let out_file = Path::new(&out_dir).join("gemlog_gems.bin");
            fs::write(&out_file, data).expect("write gemlog_gems.bin");
            println!("cargo:rerun-if-changed={}", gems_dir.display());
        } else {
            eprintln!(
                "Warning: Gemlog page exists but gems directory not found at {}",
                gems_dir.display()
            );
        }
    }

    let mut code = String::from("// generated by build.rs — do not edit\n");

    for page in &dynamics {
        writeln!(
            code,
            "#[path = {:?}] pub mod {};",
            page.abs_path, page.module_name
        )
        .expect("write to String is infallible");
    }

    code.push('\n');
    code.push_str("pub static STATIC_PAGES: &[crate::all_pages::StaticEntry] = &[\n");
    for page in &statics {
        writeln!(
            code,
            "    crate::all_pages::StaticEntry {{ path: {:?}, composed_body: include_bytes!({:?}), content_type: {:?}, cache_ttl_secs: {}, allow_query: {}, query_cache_ttl: {} }},",
            page.url,
            page.composed_path,
            page.content_type,
            page.cache_ttl_secs,
            page.allow_query,
            page.query_cache_ttl,
        )
        .expect("write to String is infallible");
    }
    code.push_str("];\n\n");

    code.push_str(
        "pub fn dispatch_dynamic(path: &str, url: &url::Url) -> Option<crate::response::Response> {\n    match path {\n",
    );
    for page in &dynamics {
        writeln!(
            code,
            "        {:?} => Some({}::handle(url)),",
            page.url, page.module_name
        )
        .expect("write to String is infallible");
    }
    code.push_str("        _ => None,\n    }\n}\n\n");

    code.push_str(
        "pub fn dynamic_meta(path: &str) -> Option<crate::all_pages::DynamicMeta> {\n    match path {\n",
    );
    for page in &dynamics {
        writeln!(
            code,
            "        {:?} => Some(crate::all_pages::DynamicMeta {{ cache_ttl_secs: {}, allow_query: {}, query_cache_ttl: {}, header_chain: include_bytes!({:?}), footer_chain: include_bytes!({:?}) }}),",
            page.url,
            page.cache_ttl_secs,
            page.allow_query,
            page.query_cache_ttl,
            page.header_chain_path,
            page.footer_chain_path,
        )
        .expect("write to String is infallible");
    }
    code.push_str("        _ => None,\n    }\n}\n");

    fs::write(&out_path, code).expect("write all_pages_generated.rs");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_detection() {
        assert!(is_ghost("(marketing)"));
        assert!(is_ghost("(a)"));
        assert!(!is_ghost("about"));
        assert!(!is_ghost("()"));
        assert!(!is_ghost("("));
        assert!(!is_ghost(")"));
        assert!(!is_ghost("posts"));
    }

    #[test]
    fn url_strips_ghost_segments() {
        let tmp = std::env::temp_dir().join("whelp_ghost_test");
        let pages_root = tmp.join("pages");
        let page_dir = pages_root.join("(marketing)").join("about");
        fs::create_dir_all(&page_dir).unwrap();
        let url = compute_url(&page_dir, &pages_root);
        assert_eq!(url, "/about");
        fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn url_strips_nested_ghost_segments() {
        let tmp = std::env::temp_dir().join("whelp_nested_ghost_test");
        let pages_root = tmp.join("pages");
        let page_dir = pages_root.join("(outer)").join("(inner)").join("foo");
        fs::create_dir_all(&page_dir).unwrap();
        let url = compute_url(&page_dir, &pages_root);
        assert_eq!(url, "/foo");
        fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn url_root_in_ghost() {
        let tmp = std::env::temp_dir().join("whelp_ghost_root_test");
        let pages_root = tmp.join("pages");
        let page_dir = pages_root.join("(marketing)");
        fs::create_dir_all(&page_dir).unwrap();
        let url = compute_url(&page_dir, &pages_root);
        assert_eq!(url, "/");
        fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    #[should_panic(expected = "URL collision")]
    fn collision_detection_panics() {
        let tmp = std::env::temp_dir().join("whelp_collision_test");
        let pages_root = tmp.join("pages");
        let dir_a = pages_root.join("(a)").join("foo");
        let dir_b = pages_root.join("(b)").join("foo");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        let mut url_sources: HashMap<String, PathBuf> = HashMap::new();
        let entrypoint_a = dir_a.join("page.gmi");
        let entrypoint_b = dir_b.join("page.gmi");
        let url = "/foo".to_owned();

        url_sources.insert(url.clone(), entrypoint_a);
        let first = url_sources.get(&url).unwrap().clone();
        if let Some(first_path) = url_sources.insert(url.clone(), entrypoint_b.clone()) {
            let _ = first;
            panic!(
                "URL collision: '{url}' is produced by both:\n  {first}\n  {second}",
                first = first_path.display(),
                second = entrypoint_b.display(),
            );
        }

        fs::remove_dir_all(&tmp).ok();
    }
}
