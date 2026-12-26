use std::path::{Path, PathBuf};

/// Validates a single filename segment so path traversal is impossible.
pub fn is_safe_filename(name: &str) -> bool {
    if name.is_empty() || name.len() > 128 {
        return false;
    }
    if name.starts_with('.') || name.contains("..") || name.contains('/') || name.contains('\\') {
        return false;
    }
    name.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')
    })
}

/// Validates ID strings used as directory names (UUIDs, slugs, tokens).
pub fn is_safe_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 80 {
        return false;
    }
    id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn allowed_media_extension(filename: &str) -> Option<&'static str> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".png") {
        Some("png")
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Some("jpg")
    } else if lower.ends_with(".webp") {
        Some("webp")
    } else if lower.ends_with(".gif") {
        Some("gif")
    } else {
        None
    }
}

pub fn allowed_template_asset_extension(filename: &str) -> Option<&'static str> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".svg") {
        Some("svg")
    } else {
        allowed_media_extension(filename)
    }
}

pub fn content_type_for_filename(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".js") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

/// Basic defensive sanitizer for uploaded SVG files to strip script/event handler risks.
pub fn sanitize_svg_if_needed(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    let text = std::str::from_utf8(bytes).map_err(|_| "SVG file must be valid UTF-8")?;
    let lower = text.to_ascii_lowercase();
    if lower.contains("<script")
        || lower.contains("javascript:")
        || lower.contains("<foreignobject")
        || lower.contains("onload=")
        || lower.contains("onerror=")
        || lower.contains("onclick=")
        || lower.contains("onmouseover=")
    {
        return Err("SVG mengandung tag atau atribut berisiko (script/event handler). Gunakan SVG statis murni.");
    }
    if !lower.contains("<svg") {
        return Err("File bukan dokumen SVG yang valid.");
    }
    Ok(bytes.to_vec())
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Resolve a static asset path strictly inside `root` without escaping via `..` or symlinks.
pub fn resolve_safe_child(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() || rel.contains('\0') {
        return None;
    }
    let mut candidate = root.to_path_buf();
    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment.contains('\\') {
            return None;
        }
        candidate.push(segment);
    }
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_target = std::fs::canonicalize(&candidate).ok()?;
    if canon_target.starts_with(&canon_root) && canon_target.is_file() {
        Some(canon_target)
    } else {
        None
    }
}

pub fn remove_dir_if_exists(path: &Path) {
    if path.exists() {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_validation() {
        assert!(is_safe_filename("final_strip.png"));
        assert!(is_safe_filename("raw-1.jpg"));
        assert!(!is_safe_filename("../etc/passwd"));
        assert!(!is_safe_filename(".secret"));
        assert!(!is_safe_filename("a/b.png"));
    }

    #[test]
    fn svg_sanitizer_blocks_script() {
        assert!(sanitize_svg_if_needed(b"<svg><rect/></svg>").is_ok());
        assert!(sanitize_svg_if_needed(b"<svg><script>alert(1)</script></svg>").is_err());
        assert!(sanitize_svg_if_needed(b"<svg onload=alert(1)></svg>").is_err());
    }
}
