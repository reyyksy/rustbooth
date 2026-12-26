use axum::{
    body::Body,
    extract::{ConnectInfo, DefaultBodyLimit, Multipart, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::fs;
use uuid::Uuid;

use crate::auth::{
    authenticate_request, build_session_cookie, clear_session_cookie, extract_cookie_token,
    generate_base62_token, generate_hex_token, hash_password, passes_csrf_check, sha256_hex,
    verify_password, AuthPrincipal,
};
use crate::config::AppConfig;
use crate::db::Database;
use crate::models::{AppSettings, StorageStats, TemplateSpec};
use crate::qr::{generate_qr_png, generate_qr_svg};
use crate::rate_limit::RateLimiter;
use crate::storage::{
    allowed_media_extension, allowed_template_asset_extension, content_type_for_filename,
    dir_size_bytes, is_safe_filename, is_safe_id, remove_dir_if_exists, resolve_safe_child,
    sanitize_svg_if_needed,
};

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db: Database,
    pub login_limiter: Arc<RateLimiter>,
    pub gallery_limiter: Arc<RateLimiter>,
}

impl AppState {
    pub fn resolve_public_base(&self, headers: &HeaderMap) -> String {
        if let Ok(settings) = self.db.get_settings(self.config.public_base_url_env.as_deref()) {
            let trimmed = settings.public_base_url.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let scheme = headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .filter(|s| *s == "https" || *s == "http")
            .unwrap_or("http");
        let host_raw = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("localhost");

        // Strip existing port cleanly (handles IPv6 bracketed hosts too)
        let host_only = if host_raw.starts_with('[') {
            host_raw
                .find(']')
                .map(|i| &host_raw[..=i])
                .unwrap_or(host_raw)
        } else {
            host_raw.split(':').next().unwrap_or(host_raw)
        };

        let safe_host: String = host_only
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'))
            .collect();
        let final_host = if safe_host.is_empty() {
            "localhost"
        } else {
            safe_host.as_str()
        };
        format!("{scheme}://{final_host}:{}", self.config.gallery_port)
    }
}

pub fn build_operator_router(state: AppState) -> Router {
    let max_bytes = state.config.max_upload_bytes;
    Router::new()
        // Health check
        .route("/api/health", get(api_health))
        // Auth routes
        .route("/login", get(page_login))
        .route("/api/auth/login", post(api_login))
        .route("/api/auth/logout", post(api_logout))
        .route("/api/auth/me", get(api_me))
        // Protected HTML pages
        .route("/", get(page_capture))
        .route("/templates", get(page_templates))
        .route("/sessions", get(page_sessions))
        .route("/settings", get(page_settings))
        .route("/client", get(page_client))
        // Operator static assets
        .route("/assets/*path", get(serve_operator_asset))
        // Templates API
        .route("/api/templates", get(api_list_templates).post(api_create_template))
        .route(
            "/api/templates/:id",
            get(api_get_template)
                .put(api_update_template)
                .delete(api_delete_template),
        )
        .route("/api/templates/:id/duplicate", post(api_duplicate_template))
        .route(
            "/api/templates/:id/assets/:kind",
            post(api_upload_template_asset)
                .delete(api_delete_template_asset)
                .layer(DefaultBodyLimit::max(15 * 1024 * 1024)),
        )
        .route(
            "/api/templates/:id/file/:filename",
            get(api_serve_template_asset),
        )
        // Sessions API (Two-phase: Init QR -> Upload Assets)
        .route("/api/sessions", get(api_list_sessions).post(api_create_session))
        .route(
            "/api/sessions/:id",
            get(api_get_session).delete(api_delete_session),
        )
        .route(
            "/api/sessions/:id/assets",
            post(api_upload_session_assets).layer(DefaultBodyLimit::max(max_bytes)),
        )
        .route("/api/sessions/:id/qr.svg", get(api_session_qr_svg))
        .route("/api/sessions/:id/qr.png", get(api_session_qr_png))
        .route("/api/sessions/:id/file/:filename", get(api_serve_session_file))
        // Settings, Storage & Cleanup
        .route("/api/settings", get(api_get_settings).put(api_save_settings))
        .route("/api/storage/stats", get(api_storage_stats))
        .route("/api/storage/cleanup", post(api_storage_cleanup))
        // Admin Users & Device Tokens
        .route("/api/users", get(api_list_users).post(api_create_user))
        .route("/api/users/:id", delete(api_delete_user))
        .route(
            "/api/device-tokens",
            get(api_list_device_tokens).post(api_create_device_token),
        )
        .route("/api/device-tokens/:id", delete(api_revoke_device_token))
        .with_state(state)
}

// ---- Helpers ----

fn add_security_headers(mut resp: Response) -> Response {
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
        HeaderValue::from_static("same-origin"),
    );
    resp
}

fn json_error(status: StatusCode, msg: impl Into<String>) -> Response {
    add_security_headers((status, Json(json!({ "error": msg.into() }))).into_response())
}

fn require_auth(state: &AppState, headers: &HeaderMap, mutating: bool) -> Result<AuthPrincipal, Response> {
    let principal = authenticate_request(&state.db, headers)
        .ok_or_else(|| json_error(StatusCode::UNAUTHORIZED, "Silakan login terlebih dahulu."))?;
    if mutating && !passes_csrf_check(headers, &principal) {
        return Err(json_error(
            StatusCode::FORBIDDEN,
            "Origin permintaan tidak cocok (CSRF protection).",
        ));
    }
    Ok(principal)
}

fn require_admin(state: &AppState, headers: &HeaderMap, mutating: bool) -> Result<AuthPrincipal, Response> {
    let principal = require_auth(state, headers, mutating)?;
    if !principal.is_admin() {
        return Err(json_error(
            StatusCode::FORBIDDEN,
            "Aksi ini memerlukan hak akses Admin.",
        ));
    }
    Ok(principal)
}

async fn serve_html_file(path: std::path::PathBuf) -> Response {
    match fs::read_to_string(&path).await {
        Ok(content) => add_security_headers(Html(content).into_response()),
        Err(_) => json_error(StatusCode::NOT_FOUND, "Halaman tidak ditemukan."),
    }
}

async fn serve_protected_page(state: &AppState, headers: &HeaderMap, filename: &str) -> Response {
    if authenticate_request(&state.db, headers).is_none() {
        return Redirect::temporary("/login").into_response();
    }
    serve_html_file(state.config.operator_web_dir().join(filename)).await
}

// ---- Health & Auth Routes ----

async fn api_health(State(state): State<AppState>) -> Response {
    let has_admin = state.db.has_admin().unwrap_or(false);
    add_security_headers(
        Json(json!({
            "status": "ok",
            "service": "rustbooth-operator",
            "operator_port": state.config.operator_port,
            "gallery_port": state.config.gallery_port,
            "initialized": has_admin
        }))
        .into_response(),
    )
}

async fn page_login(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate_request(&state.db, &headers).is_some() {
        return Redirect::temporary("/").into_response();
    }
    serve_html_file(state.config.operator_web_dir().join("login.html")).await
}

async fn page_capture(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_protected_page(&state, &headers, "index.html").await
}

async fn page_templates(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_protected_page(&state, &headers, "templates.html").await
}

async fn page_sessions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_protected_page(&state, &headers, "sessions.html").await
}

async fn page_settings(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_protected_page(&state, &headers, "settings.html").await
}

async fn page_client(State(state): State<AppState>, headers: HeaderMap) -> Response {
    serve_protected_page(&state, &headers, "client.html").await
}

async fn serve_operator_asset(
    State(state): State<AppState>,
    Path(asset_path): Path<String>,
) -> Response {
    let root = state.config.operator_web_dir().join("assets");
    let Some(target) = resolve_safe_child(&root, &asset_path) else {
        return json_error(StatusCode::NOT_FOUND, "Asset tidak ditemukan.");
    };
    let bytes = match fs::read(&target).await {
        Ok(b) => b,
        Err(_) => return json_error(StatusCode::NOT_FOUND, "Asset gagal dibaca."),
    };
    let ctype = content_type_for_filename(&asset_path);
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype)
        .header(header::CACHE_CONTROL, "public, max-age=300")
        .body(Body::from(bytes))
        .unwrap();
    add_security_headers(resp)
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

async fn api_login(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(payload): Json<LoginRequest>,
) -> Response {
    if !state.login_limiter.allow(addr.ip()) {
        return json_error(
            StatusCode::TOO_MANY_REQUESTS,
            "Terlalu banyak percobaan login. Tunggu sebentar lalu coba lagi.",
        );
    }

    let username = payload.username.trim();
    if username.is_empty() || payload.password.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "Username dan password wajib diisi.");
    }

    let user_opt = match state.db.find_user_for_login(username) {
        Ok(u) => u,
        Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Database error."),
    };

    let Some((user_id, uname, hash, role)) = user_opt else {
        return json_error(StatusCode::UNAUTHORIZED, "Username atau password salah.");
    };

    if !verify_password(&payload.password, &hash) {
        return json_error(StatusCode::UNAUTHORIZED, "Username atau password salah.");
    }

    let raw_token = generate_hex_token(32);
    let token_hash = sha256_hex(&raw_token);
    if state.db.create_auth_session(&token_hash, &user_id, 24 * 7).is_err() {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat sesi login.");
    }

    let cookie = build_session_cookie(&raw_token, 60 * 60 * 24 * 7, state.config.cookie_secure);
    let mut resp = Json(json!({
        "ok": true,
        "user": { "id": user_id, "username": uname, "role": role }
    }))
    .into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    add_security_headers(resp)
}

async fn api_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(raw_token) = extract_cookie_token(&headers) {
        let hash = sha256_hex(&raw_token);
        let _ = state.db.delete_auth_session(&hash);
    }
    let mut resp = Json(json!({ "ok": true })).into_response();
    if let Ok(val) = HeaderValue::from_str(&clear_session_cookie(state.config.cookie_secure)) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    add_security_headers(resp)
}

async fn api_me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let principal = match require_auth(&state, &headers, false) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let public_base = state.resolve_public_base(&headers);
    add_security_headers(
        Json(json!({
            "user_id": principal.user_id,
            "username": principal.username,
            "role": principal.role,
            "is_device_token": principal.is_device_token,
            "operator_port": state.config.operator_port,
            "gallery_port": state.config.gallery_port,
            "resolved_public_base_url": public_base
        }))
        .into_response(),
    )
}

// ---- Templates API ----

#[derive(Deserialize)]
struct TemplatePayload {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default = "default_tpl_cat")]
    category: String,
    spec: TemplateSpec,
}

fn default_tpl_cat() -> String {
    "custom".to_string()
}

fn validate_template_spec(spec: &TemplateSpec) -> Result<(), &'static str> {
    if spec.canvas.width < 200 || spec.canvas.width > 4800 || spec.canvas.height < 200 || spec.canvas.height > 4800 {
        return Err("Ukuran kanvas harus di antara 200 sampai 4800 piksel.");
    }
    if spec.slots.is_empty() || spec.slots.len() > 16 {
        return Err("Jumlah slot foto harus di antara 1 sampai 16.");
    }
    if spec.print.paper_width_mm < 20.0 || spec.print.paper_width_mm > 450.0
        || spec.print.paper_height_mm < 20.0 || spec.print.paper_height_mm > 600.0
    {
        return Err("Ukuran kertas cetak (mm) tidak valid.");
    }
    if spec.print.copies == 0 || spec.print.copies > 8 {
        return Err("Jumlah salinan di kertas cetak harus antara 1 sampai 8.");
    }
    Ok(())
}

async fn api_list_templates(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    match state.db.list_templates() {
        Ok(list) => add_security_headers(Json(list).into_response()),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_get_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID template tidak valid.");
    }
    match state.db.get_template(&id) {
        Ok(Some(t)) => add_security_headers(Json(t).into_response()),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_create_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<TemplatePayload>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    let name = payload.name.trim();
    if name.is_empty() || name.len() > 80 {
        return json_error(StatusCode::BAD_REQUEST, "Nama template harus 1-80 karakter.");
    }
    if let Err(msg) = validate_template_spec(&payload.spec) {
        return json_error(StatusCode::BAD_REQUEST, msg);
    }
    match state
        .db
        .create_template(name, payload.description.trim(), payload.category.trim(), &payload.spec)
    {
        Ok(tpl) => add_security_headers((StatusCode::CREATED, Json(tpl)).into_response()),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_update_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(payload): Json<TemplatePayload>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID template tidak valid.");
    }
    let name = payload.name.trim();
    if name.is_empty() || name.len() > 80 {
        return json_error(StatusCode::BAD_REQUEST, "Nama template harus 1-80 karakter.");
    }
    if let Err(msg) = validate_template_spec(&payload.spec) {
        return json_error(StatusCode::BAD_REQUEST, msg);
    }
    match state.db.update_template(
        &id,
        name,
        payload.description.trim(),
        payload.category.trim(),
        &payload.spec,
    ) {
        Ok(Some(tpl)) => add_security_headers(Json(tpl).into_response()),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_duplicate_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID template tidak valid.");
    }
    let orig = match state.db.get_template(&id) {
        Ok(Some(t)) => t,
        Ok(None) => return json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan."),
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let copy_name = format!("{} (Salinan)", orig.name);
    let created = match state
        .db
        .create_template(&copy_name, &orig.description, &orig.category, &orig.spec)
    {
        Ok(t) => t,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    // Copy overlay/logo assets if present
    let src_dir = state.config.templates_dir().join(&orig.id);
    let dst_dir = state.config.templates_dir().join(&created.id);
    if orig.overlay_file.is_some() || orig.logo_file.is_some() {
        let _ = fs::create_dir_all(&dst_dir).await;
    }
    if let Some(ref ov) = orig.overlay_file {
        if fs::copy(src_dir.join(ov), dst_dir.join(ov)).await.is_ok() {
            let _ = state.db.set_template_asset(&created.id, "overlay", Some(ov));
        }
    }
    if let Some(ref lg) = orig.logo_file {
        if fs::copy(src_dir.join(lg), dst_dir.join(lg)).await.is_ok() {
            let _ = state.db.set_template_asset(&created.id, "logo", Some(lg));
        }
    }
    let final_tpl = state.db.get_template(&created.id).ok().flatten().unwrap_or(created);
    add_security_headers((StatusCode::CREATED, Json(final_tpl)).into_response())
}

async fn api_delete_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID template tidak valid.");
    }
    match state.db.delete_template(&id) {
        Ok(true) => {
            remove_dir_if_exists(&state.config.templates_dir().join(&id));
            add_security_headers(Json(json!({ "ok": true })).into_response())
        }
        Ok(false) => json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_upload_template_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, kind)): Path<(String, String)>,
    mut multipart: Multipart,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) || (kind != "overlay" && kind != "logo") {
        return json_error(StatusCode::BAD_REQUEST, "Parameter template/asset tidak valid.");
    }
    let Ok(Some(tpl)) = state.db.get_template(&id) else {
        return json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan.");
    };

    while let Ok(Some(field)) = multipart.next_field().await {
        let orig_name = field.file_name().unwrap_or("asset.png").to_string();
        let Some(ext) = allowed_template_asset_extension(&orig_name) else {
            return json_error(
                StatusCode::BAD_REQUEST,
                "Format file tidak didukung. Gunakan PNG, SVG, JPG, WEBP, atau GIF.",
            );
        };
        let raw_bytes = match field.bytes().await {
            Ok(b) => b,
            Err(_) => return json_error(StatusCode::BAD_REQUEST, "Gagal membaca upload file."),
        };
        if raw_bytes.len() > 12 * 1024 * 1024 {
            return json_error(StatusCode::PAYLOAD_TOO_LARGE, "Ukuran file maksimal 12 MB.");
        }

        let bytes = if ext == "svg" {
            match sanitize_svg_if_needed(&raw_bytes) {
                Ok(clean) => clean,
                Err(msg) => return json_error(StatusCode::BAD_REQUEST, msg),
            }
        } else {
            raw_bytes.to_vec()
        };

        let tpl_dir = state.config.templates_dir().join(&id);
        if fs::create_dir_all(&tpl_dir).await.is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat folder asset template.");
        }

        // Clean previous asset of this kind
        let old_file = if kind == "overlay" {
            tpl.overlay_file.as_deref()
        } else {
            tpl.logo_file.as_deref()
        };
        if let Some(old_name) = old_file {
            if is_safe_filename(old_name) {
                let _ = fs::remove_file(tpl_dir.join(old_name)).await;
            }
        }

        let filename = format!("{kind}-{}.{}", &Uuid::new_v4().to_string()[..8], ext);
        if fs::write(tpl_dir.join(&filename), &bytes).await.is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menyimpan file asset.");
        }

        if state.db.set_template_asset(&id, &kind, Some(&filename)).is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal mencatat asset di database.");
        }

        return add_security_headers(
            Json(json!({
                "ok": true,
                "kind": kind,
                "filename": filename,
                "url": format!("/api/templates/{id}/file/{filename}")
            }))
            .into_response(),
        );
    }

    json_error(StatusCode::BAD_REQUEST, "Tidak ada file yang dikirim.")
}

async fn api_delete_template_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, kind)): Path<(String, String)>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) || (kind != "overlay" && kind != "logo") {
        return json_error(StatusCode::BAD_REQUEST, "Parameter tidak valid.");
    }
    let Ok(Some(tpl)) = state.db.get_template(&id) else {
        return json_error(StatusCode::NOT_FOUND, "Template tidak ditemukan.");
    };
    let old_file = if kind == "overlay" {
        tpl.overlay_file
    } else {
        tpl.logo_file
    };
    if let Some(old_name) = old_file {
        if is_safe_filename(&old_name) {
            let _ = fs::remove_file(state.config.templates_dir().join(&id).join(old_name)).await;
        }
    }
    let _ = state.db.set_template_asset(&id, &kind, None);
    add_security_headers(Json(json!({ "ok": true })).into_response())
}

async fn api_serve_template_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, filename)): Path<(String, String)>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) || !is_safe_filename(&filename) {
        return json_error(StatusCode::BAD_REQUEST, "Path tidak valid.");
    }
    let root = state.config.templates_dir().join(&id);
    let Some(target) = resolve_safe_child(&root, &filename) else {
        return json_error(StatusCode::NOT_FOUND, "File template tidak ditemukan.");
    };
    let bytes = match fs::read(&target).await {
        Ok(b) => b,
        Err(_) => return json_error(StatusCode::NOT_FOUND, "File gagal dibaca."),
    };
    let ctype = content_type_for_filename(&filename);
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype)
        .header(header::CACHE_CONTROL, "public, max-age=3600");
    if ctype == "image/svg+xml" {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }
    add_security_headers(builder.body(Body::from(bytes)).unwrap())
}

// ---- Sessions API ----

#[derive(Deserialize)]
struct CreateSessionRequest {
    #[serde(default)]
    event_name: String,
    template_id: Option<String>,
    #[serde(default = "default_filter")]
    filter_used: String,
    #[serde(default)]
    template_snapshot: Option<TemplateSpec>,
}

fn default_filter() -> String {
    "none".to_string()
}

async fn api_create_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateSessionRequest>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    let settings = state
        .db
        .get_settings(state.config.public_base_url_env.as_deref())
        .unwrap_or(AppSettings {
            public_base_url: String::new(),
            default_event_name: "RustBooth Session".into(),
            default_countdown_sec: 3,
            retention_days: 30,
            gif_enabled_default: true,
            auto_cleanup_enabled: true,
        });

    let event_name = if payload.event_name.trim().is_empty() {
        settings.default_event_name.clone()
    } else {
        payload.event_name.trim().chars().take(80).collect()
    };

    let mut template_name = "Custom".to_string();
    let mut template_version = 1i64;
    let mut snapshot_json: Option<String> = payload
        .template_snapshot
        .as_ref()
        .and_then(|s| serde_json::to_string(s).ok());

    if let Some(ref tid) = payload.template_id {
        if is_safe_id(tid) {
            if let Ok(Some(tpl)) = state.db.get_template(tid) {
                template_name = tpl.name;
                template_version = tpl.version;
                if snapshot_json.is_none() {
                    snapshot_json = serde_json::to_string(&tpl.spec).ok();
                }
            }
        }
    }

    let session_id = Uuid::new_v4().to_string();
    let gallery_token = generate_base62_token(12); // ~71 bits entropy

    let seq_number = match state.db.create_session(
        &session_id,
        &gallery_token,
        &event_name,
        payload.template_id.as_deref(),
        &template_name,
        template_version,
        snapshot_json.as_deref(),
        payload.filter_used.trim(),
        settings.retention_days,
    ) {
        Ok(n) => n,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let public_base = state.resolve_public_base(&headers);
    let gallery_url = format!("{}/p/{gallery_token}", public_base.trim_end_matches('/'));

    add_security_headers(
        (
            StatusCode::CREATED,
            Json(json!({
                "session_id": session_id,
                "seq_number": seq_number,
                "gallery_token": gallery_token,
                "gallery_url": gallery_url,
                "qr_svg_url": format!("/api/sessions/{session_id}/qr.svg"),
                "qr_png_url": format!("/api/sessions/{session_id}/qr.png"),
                "status": "pending"
            })),
        )
            .into_response(),
    )
}

#[derive(Deserialize)]
struct SessionListQuery {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    limit: Option<i64>,
}

async fn api_list_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SessionListQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    let public_base = state.resolve_public_base(&headers);
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    match state.db.list_sessions(&public_base, limit, q.status.as_deref()) {
        Ok(list) => add_security_headers(Json(list).into_response()),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_get_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID sesi tidak valid.");
    }
    let public_base = state.resolve_public_base(&headers);
    match state.db.get_session_by_id(&id, &public_base) {
        Ok(Some(rec)) => add_security_headers(Json(rec).into_response()),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Sesi tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_delete_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID sesi tidak valid.");
    }
    match state.db.delete_session(&id) {
        Ok(true) => {
            remove_dir_if_exists(&state.config.sessions_dir().join(&id));
            add_security_headers(Json(json!({ "ok": true })).into_response())
        }
        Ok(false) => json_error(StatusCode::NOT_FOUND, "Sesi tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_upload_session_assets(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, true) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID sesi tidak valid.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(_)) = state.db.get_session_by_id(&id, &public_base) else {
        return json_error(StatusCode::NOT_FOUND, "Sesi tidak ditemukan.");
    };

    let session_dir = state.config.sessions_dir().join(&id);
    if fs::create_dir_all(&session_dir).await.is_err() {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal membuat folder sesi.");
    }

    let mut uploaded: Vec<Value> = Vec::new();
    let mut finalize = true;
    let mut raw_idx = 1usize;

    while let Ok(Some(field)) = multipart.next_field().await {
        let field_name = field.name().unwrap_or("").to_string();

        if field_name == "finalize" {
            if let Ok(txt) = field.text().await {
                finalize = !matches!(txt.trim().to_ascii_lowercase().as_str(), "false" | "0" | "no");
            }
            continue;
        }

        let orig_name = field.file_name().unwrap_or("").to_string();
        let bytes = match field.bytes().await {
            Ok(b) => b,
            Err(_) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    format!("Gagal membaca file pada field '{field_name}'."),
                )
            }
        };
        if bytes.is_empty() {
            continue;
        }

        // Determine kind and safe canonical filename
        let ext = allowed_media_extension(&orig_name).unwrap_or_else(|| {
            if field_name.contains("gif") {
                "gif"
            } else if field_name.starts_with("raw") {
                "jpg"
            } else {
                "png"
            }
        });

        let (kind, filename) = if field_name == "final" {
            ("final", format!("final.{ext}"))
        } else if field_name == "print" {
            ("print", format!("print.{ext}"))
        } else if field_name == "gif" || ext == "gif" {
            ("gif", "animation.gif".to_string())
        } else if field_name.starts_with("raw") {
            let clean = if is_safe_filename(&orig_name) && orig_name.starts_with("raw_") {
                orig_name
            } else {
                let name = format!("raw_{raw_idx}.{ext}");
                raw_idx += 1;
                name
            };
            ("raw", clean)
        } else {
            let clean = if is_safe_filename(&orig_name) && allowed_media_extension(&orig_name).is_some() {
                orig_name
            } else {
                format!("asset_{}.{}", &Uuid::new_v4().to_string()[..6], ext)
            };
            ("other", clean)
        };

        let target_path = session_dir.join(&filename);
        if fs::write(&target_path, &bytes).await.is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal menyimpan file ke disk VPS.");
        }
        let mime = content_type_for_filename(&filename);
        let size = bytes.len() as i64;
        if state
            .db
            .record_session_file(&id, &filename, kind, mime, size)
            .is_err()
        {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Gagal mencatat file ke database.");
        }
        uploaded.push(json!({ "filename": filename, "kind": kind, "size_bytes": size }));
    }

    if uploaded.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "Tidak ada file foto valid yang diterima.");
    }

    let _ = state.db.finalize_session_stats(&id, finalize);
    let updated = state.db.get_session_by_id(&id, &public_base).ok().flatten();
    add_security_headers(
        Json(json!({
            "ok": true,
            "uploaded_count": uploaded.len(),
            "uploaded": uploaded,
            "session": updated
        }))
        .into_response(),
    )
}

async fn api_session_qr_svg(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID sesi tidak valid.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_id(&id, &public_base) else {
        return json_error(StatusCode::NOT_FOUND, "Sesi tidak ditemukan.");
    };
    match generate_qr_svg(&session.gallery_url, "#1A1918", "#FFFFFF") {
        Ok(svg) => add_security_headers(
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")
                .header(header::CACHE_CONTROL, "no-store")
                .body(Body::from(svg))
                .unwrap(),
        ),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_session_qr_png(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "ID sesi tidak valid.");
    }
    let public_base = state.resolve_public_base(&headers);
    let Ok(Some(session)) = state.db.get_session_by_id(&id, &public_base) else {
        return json_error(StatusCode::NOT_FOUND, "Sesi tidak ditemukan.");
    };
    match generate_qr_png(&session.gallery_url, 10) {
        Ok(png) => add_security_headers(
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/png")
                .header(header::CACHE_CONTROL, "no-store")
                .body(Body::from(png))
                .unwrap(),
        ),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct SessionFileQuery {
    #[serde(default)]
    download: Option<String>,
}

async fn api_serve_session_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, filename)): Path<(String, String)>,
    Query(q): Query<SessionFileQuery>,
) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    if !is_safe_id(&id) || !is_safe_filename(&filename) {
        return json_error(StatusCode::BAD_REQUEST, "Path tidak valid.");
    }
    let root = state.config.sessions_dir().join(&id);
    let Some(target) = resolve_safe_child(&root, &filename) else {
        return json_error(StatusCode::NOT_FOUND, "File tidak ditemukan.");
    };
    let bytes = match fs::read(&target).await {
        Ok(b) => b,
        Err(_) => return json_error(StatusCode::NOT_FOUND, "File gagal dibaca."),
    };
    let ctype = content_type_for_filename(&filename);
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype);
    if q.download.as_deref() == Some("1") {
        let dl_name = format!("rustbooth-{filename}");
        builder = builder.header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{dl_name}\""),
        );
    }
    add_security_headers(builder.body(Body::from(bytes)).unwrap())
}

// ---- Settings & Storage ----

async fn api_get_settings(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    match state.db.get_settings(state.config.public_base_url_env.as_deref()) {
        Ok(s) => add_security_headers(
            Json(json!({
                "settings": s,
                "resolved_public_base_url": state.resolve_public_base(&headers),
                "operator_port": state.config.operator_port,
                "gallery_port": state.config.gallery_port,
                "max_upload_mb": state.config.max_upload_bytes / (1024 * 1024),
                "cookie_secure": state.config.cookie_secure
            }))
            .into_response(),
        ),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_save_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AppSettings>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers, true) {
        return r;
    }
    let trimmed_url = payload.public_base_url.trim();
    if !trimmed_url.is_empty()
        && !trimmed_url.starts_with("http://")
        && !trimmed_url.starts_with("https://")
    {
        return json_error(
            StatusCode::BAD_REQUEST,
            "Public Gallery Base URL harus diawali http:// atau https://",
        );
    }
    match state.db.save_settings(&payload) {
        Ok(_) => add_security_headers(
            Json(json!({
                "ok": true,
                "resolved_public_base_url": state.resolve_public_base(&headers)
            }))
            .into_response(),
        ),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_storage_stats(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_auth(&state, &headers, false) {
        return r;
    }
    let (total_sessions, ready_sessions, pending_sessions, total_templates, total_bytes_db) =
        state.db.count_summary().unwrap_or((0, 0, 0, 0, 0));
    let total_files = state.db.count_session_files().unwrap_or(0);
    let sessions_disk = dir_size_bytes(&state.config.sessions_dir());
    let templates_disk = dir_size_bytes(&state.config.templates_dir());
    let data_disk = dir_size_bytes(&state.config.data_dir);

    let stats = StorageStats {
        total_sessions,
        ready_sessions,
        pending_sessions,
        total_templates,
        total_files,
        total_bytes_db,
        sessions_disk_bytes: sessions_disk,
        templates_disk_bytes: templates_disk,
        data_disk_bytes: data_disk,
    };
    add_security_headers(Json(stats).into_response())
}

#[derive(Deserialize)]
struct CleanupRequest {
    #[serde(default)]
    older_than_days: Option<u32>,
}

async fn api_storage_cleanup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CleanupRequest>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers, true) {
        return r;
    }
    let ids = if let Some(days) = payload.older_than_days {
        state.db.find_sessions_older_than_days(days as i64).unwrap_or_default()
    } else {
        state.db.find_expired_session_ids().unwrap_or_default()
    };

    let mut deleted = 0usize;
    for sid in ids {
        if state.db.delete_session(&sid).unwrap_or(false) {
            remove_dir_if_exists(&state.config.sessions_dir().join(&sid));
            deleted += 1;
        }
    }
    add_security_headers(Json(json!({ "ok": true, "deleted_sessions": deleted })).into_response())
}

// ---- Admin Users & Device Tokens ----

async fn api_list_users(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_admin(&state, &headers, false) {
        return r;
    }
    match state.db.list_users() {
        Ok(users) => add_security_headers(Json(users).into_response()),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct CreateUserRequest {
    username: String,
    password: String,
    #[serde(default = "default_role")]
    role: String,
}

fn default_role() -> String {
    "operator".to_string()
}

async fn api_create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateUserRequest>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers, true) {
        return r;
    }
    let username = payload.username.trim();
    if username.len() < 3 || username.len() > 32 || !username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return json_error(StatusCode::BAD_REQUEST, "Username 3-32 karakter (huruf, angka, _ atau -).");
    }
    let hash = match hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    match state.db.create_user(username, &hash, &payload.role) {
        Ok(u) => add_security_headers((StatusCode::CREATED, Json(u)).into_response()),
        Err(_) => json_error(StatusCode::CONFLICT, "Username sudah terdaftar."),
    }
}

async fn api_delete_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let principal = match require_admin(&state, &headers, true) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if principal.user_id == id {
        return json_error(StatusCode::BAD_REQUEST, "Tidak dapat menghapus akun yang sedang digunakan.");
    }
    let users = state.db.list_users().unwrap_or_default();
    if let Some(target) = users.iter().find(|u| u.id == id) {
        if target.role == "admin" && state.db.count_admins().unwrap_or(0) <= 1 {
            return json_error(StatusCode::BAD_REQUEST, "Harus ada minimal 1 akun Admin aktif.");
        }
    }
    match state.db.delete_user_by_id(&id) {
        Ok(true) => add_security_headers(Json(json!({ "ok": true })).into_response()),
        Ok(false) => json_error(StatusCode::NOT_FOUND, "Akun tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_list_device_tokens(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = require_admin(&state, &headers, false) {
        return r;
    }
    match state.db.list_device_tokens() {
        Ok(tokens) => add_security_headers(Json(tokens).into_response()),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct CreateTokenRequest {
    label: String,
}

#[derive(Serialize)]
struct CreatedTokenResponse {
    id: String,
    label: String,
    raw_token: String,
}

async fn api_create_device_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CreateTokenRequest>,
) -> Response {
    let principal = match require_admin(&state, &headers, true) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let label = payload.label.trim();
    if label.is_empty() || label.len() > 60 {
        return json_error(StatusCode::BAD_REQUEST, "Label device harus 1-60 karakter.");
    }
    let raw_token = format!("rbk_{}", generate_base62_token(32));
    let hash = sha256_hex(&raw_token);
    match state.db.create_device_token(label, &hash, &principal.username) {
        Ok(rec) => add_security_headers(
            (
                StatusCode::CREATED,
                Json(CreatedTokenResponse {
                    id: rec.id,
                    label: rec.label,
                    raw_token,
                }),
            )
                .into_response(),
        ),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_revoke_device_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers, true) {
        return r;
    }
    match state.db.revoke_device_token(&id) {
        Ok(true) => add_security_headers(Json(json!({ "ok": true })).into_response()),
        Ok(false) => json_error(StatusCode::NOT_FOUND, "Token tidak ditemukan."),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}
