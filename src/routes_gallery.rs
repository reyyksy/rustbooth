use axum::{
    body::Body,
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use std::io::{Cursor, Write};
use std::net::SocketAddr;
use tokio::fs;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::models::{PublicFileInfo, PublicSessionMeta};
use crate::qr::{generate_qr_png, generate_qr_svg};
use crate::routes_operator::AppState;
use crate::storage::{content_type_for_filename, is_safe_filename, is_safe_id, resolve_safe_child};

/// Strictly isolated Public Gallery Router (Port 8081).
/// Contains ZERO operator routes, ZERO session listings, and ZERO authentication leaks.
pub fn build_gallery_router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(gallery_health))
        .route("/", get(page_landing))
        .route("/gallery-assets/*path", get(serve_gallery_asset))
        .route("/p/:token", get(page_gallery))
        .route("/p/:token/meta", get(api_gallery_meta))
        .route("/p/:token/file/:filename", get(api_gallery_file))
        .route("/p/:token/qr.svg", get(api_gallery_qr_svg))
        .route("/p/:token/qr.png", get(api_gallery_qr_png))
        .route("/p/:token/download-all.zip", get(api_gallery_zip))
        .with_state(state)
}

fn add_public_security_headers(mut resp: Response) -> Response {
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; base-uri 'none'; frame-ancestors 'none'",
        ),
    );
    resp
}

fn is_expired(expires_at: Option<&str>) -> bool {
    if let Some(exp_str) = expires_at {
        if let Ok(dt) = DateTime::parse_from_rfc3339(exp_str) {
            return dt.with_timezone(&Utc) < Utc::now();
        }
    }
    false
}

fn not_found_response(msg: &str) -> Response {
    add_public_security_headers((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response())
}

async fn gallery_health(State(state): State<AppState>) -> Response {
    add_public_security_headers(
        Json(json!({
            "status": "ok",
            "service": "rustbooth-gallery",
            "gallery_port": state.config.gallery_port
        }))
        .into_response(),
    )
}

async fn page_landing(State(state): State<AppState>) -> Response {
    let path = state.config.gallery_web_dir().join("index.html");
    match fs::read_to_string(path).await {
        Ok(html) => add_public_security_headers(Html(html).into_response()),
        Err(_) => not_found_response("Halaman tidak ditemukan."),
    }
}

async fn serve_gallery_asset(
    State(state): State<AppState>,
    Path(asset_path): Path<String>,
) -> Response {
    let root = state.config.gallery_web_dir().join("assets");
    let Some(target) = resolve_safe_child(&root, &asset_path) else {
        return not_found_response("Asset tidak ditemukan.");
    };
    let bytes = match fs::read(&target).await {
        Ok(b) => b,
        Err(_) => return not_found_response("Asset gagal dibaca."),
    };
    let ctype = content_type_for_filename(&asset_path);
    add_public_security_headers(
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, ctype)
            .header(header::CACHE_CONTROL, "public, max-age=600")
            .body(Body::from(bytes))
            .unwrap(),
    )
}

async fn page_gallery(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Path(token): Path<String>,
) -> Response {
    if !state.gallery_limiter.allow(addr.ip()) {
        return add_public_security_headers(
            (StatusCode::TOO_MANY_REQUESTS, Html("<h1>Terlalu banyak permintaan</h1><p>Tunggu sebentar lalu muat ulang halaman.</p>")).into_response(),
        );
    }
    if !is_safe_id(&token) || token.len() < 8 {
        return add_public_security_headers(
            (StatusCode::NOT_FOUND, Html("<h1>Galeri tidak ditemukan</h1>")).into_response(),
        );
    }
    let path = state.config.gallery_web_dir().join("gallery.html");
    match fs::read_to_string(path).await {
        Ok(html) => add_public_security_headers(Html(html).into_response()),
        Err(_) => not_found_response("Template galeri tidak ditemukan."),
    }
}

async fn api_gallery_meta(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
    Path(token): Path<String>,
) -> Response {
    if !state.gallery_limiter.allow(addr.ip()) {
        return add_public_security_headers(
            (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "Rate limit terlampaui." }))).into_response(),
        );
    }
    if !is_safe_id(&token) || token.len() < 8 {
        return not_found_response("Galeri tidak ditemukan.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_gallery_token(&token, &public_base) else {
        return not_found_response("Link galeri tidak valid atau sudah dihapus.");
    };
    if is_expired(session.expires_at.as_deref()) {
        return add_public_security_headers(
            (StatusCode::GONE, Json(json!({ "error": "Masa simpan galeri ini sudah berakhir." }))).into_response(),
        );
    }

    let files: Vec<PublicFileInfo> = session
        .files
        .into_iter()
        .map(|f| PublicFileInfo {
            url: format!("/p/{token}/file/{}", f.filename),
            download_url: format!("/p/{token}/file/{}?download=1", f.filename),
            filename: f.filename,
            kind: f.kind,
            mime_type: f.mime_type,
            size_bytes: f.size_bytes,
        })
        .collect();

    let meta = PublicSessionMeta {
        gallery_token: session.gallery_token,
        event_name: session.event_name,
        template_name: session.template_name,
        filter_used: session.filter_used,
        photo_count: session.photo_count,
        has_gif: session.has_gif,
        has_print: session.has_print,
        created_at: session.created_at,
        expires_at: session.expires_at,
        files,
    };
    add_public_security_headers(Json(meta).into_response())
}

#[derive(Deserialize)]
struct FileQuery {
    #[serde(default)]
    download: Option<String>,
}

async fn api_gallery_file(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
    Path((token, filename)): Path<(String, String)>,
    Query(q): Query<FileQuery>,
) -> Response {
    if !state.gallery_limiter.allow(addr.ip()) {
        return add_public_security_headers(
            (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "Rate limit terlampaui." }))).into_response(),
        );
    }
    if !is_safe_id(&token) || token.len() < 8 || !is_safe_filename(&filename) {
        return not_found_response("File tidak ditemukan.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_gallery_token(&token, &public_base) else {
        return not_found_response("Galeri tidak ditemukan.");
    };
    if is_expired(session.expires_at.as_deref()) {
        return add_public_security_headers((StatusCode::GONE, "Galeri kedaluwarsa").into_response());
    }

    let root = state.config.sessions_dir().join(&session.id);
    let Some(target) = resolve_safe_child(&root, &filename) else {
        return not_found_response("File tidak ditemukan.");
    };
    let bytes = match fs::read(&target).await {
        Ok(b) => b,
        Err(_) => return not_found_response("File gagal dibaca."),
    };
    let ctype = content_type_for_filename(&filename);
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype)
        .header(header::CACHE_CONTROL, "public, max-age=86400, immutable");

    if q.download.as_deref() == Some("1") {
        let dl_name = format!("rustbooth-{token}-{filename}");
        builder = builder.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{dl_name}\""),
        );
    }
    add_public_security_headers(builder.body(Body::from(bytes)).unwrap())
}

async fn api_gallery_qr_svg(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(token): Path<String>,
) -> Response {
    if !is_safe_id(&token) || token.len() < 8 {
        return not_found_response("Galeri tidak ditemukan.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_gallery_token(&token, &public_base) else {
        return not_found_response("Galeri tidak ditemukan.");
    };
    match generate_qr_svg(&session.gallery_url, "#1A1918", "#FFFFFF") {
        Ok(svg) => add_public_security_headers(
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")
                .header(header::CACHE_CONTROL, "public, max-age=3600")
                .body(Body::from(svg))
                .unwrap(),
        ),
        Err(_) => not_found_response("Gagal membuat QR."),
    }
}

async fn api_gallery_qr_png(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(token): Path<String>,
) -> Response {
    if !is_safe_id(&token) || token.len() < 8 {
        return not_found_response("Galeri tidak ditemukan.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_gallery_token(&token, &public_base) else {
        return not_found_response("Galeri tidak ditemukan.");
    };
    match generate_qr_png(&session.gallery_url, 10) {
        Ok(png) => add_public_security_headers(
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/png")
                .header(header::CACHE_CONTROL, "public, max-age=3600")
                .body(Body::from(png))
                .unwrap(),
        ),
        Err(_) => not_found_response("Gagal membuat QR PNG."),
    }
}

async fn api_gallery_zip(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: axum::http::HeaderMap,
    Path(token): Path<String>,
) -> Response {
    if !state.gallery_limiter.allow(addr.ip()) {
        return add_public_security_headers(
            (StatusCode::TOO_MANY_REQUESTS, "Rate limit terlampaui").into_response(),
        );
    }
    if !is_safe_id(&token) || token.len() < 8 {
        return not_found_response("Galeri tidak ditemukan.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_gallery_token(&token, &public_base) else {
        return not_found_response("Galeri tidak ditemukan.");
    };
    if is_expired(session.expires_at.as_deref()) {
        return add_public_security_headers((StatusCode::GONE, "Galeri kedaluwarsa").into_response());
    }
    if session.files.is_empty() {
        return not_found_response("Belum ada file pada galeri ini.");
    }

    let session_dir = state.config.sessions_dir().join(&session.id);
    let files = session.files;
    let zip_bytes = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            for f in files {
                if !is_safe_filename(&f.filename) {
                    continue;
                }
                let path = session_dir.join(&f.filename);
                if let Ok(data) = std::fs::read(&path) {
                    zip.start_file(&f.filename, opts)?;
                    zip.write_all(&data)?;
                }
            }
            zip.finish()?;
        }
        Ok(cursor.into_inner())
    })
    .await;

    match zip_bytes {
        Ok(Ok(bytes)) => add_public_security_headers(
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "application/zip")
                .header(
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"rustbooth-{token}.zip\""),
                )
                .body(Body::from(bytes))
                .unwrap(),
        ),
        _ => add_public_security_headers(
            (StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat arsip ZIP").into_response(),
        ),
    }
}
