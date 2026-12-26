mod auth;
mod config;
mod db;
mod models;
mod qr;
mod rate_limit;
mod routes_gallery;
mod routes_operator;
mod storage;

use anyhow::{anyhow, Context, Result};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

use crate::auth::{generate_base62_token, hash_password, sha256_hex};
use crate::config::AppConfig;
use crate::db::Database;
use crate::rate_limit::RateLimiter;
use crate::routes_gallery::build_gallery_router;
use crate::routes_operator::{build_operator_router, AppState};
use crate::storage::{dir_size_bytes, remove_dir_if_exists};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "rustbooth=info,tower_http=warn".into()),
        )
        .init();

    let config = AppConfig::from_env();
    config.ensure_dirs().context("Gagal membuat direktori data")?;
    let db = Database::open(&config.db_path())?;

    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 {
        return handle_cli(&args[1..], &config, &db);
    }

    // Optional non-interactive bootstrap via environment variables
    if !db.has_admin()? {
        if let (Ok(u), Ok(p)) = (
            std::env::var("RUSTBOOTH_ADMIN_USER"),
            std::env::var("RUSTBOOTH_ADMIN_PASS"),
        ) {
            if !u.trim().is_empty() && p.len() >= 4 {
                let hash = hash_password(&p)?;
                db.upsert_admin(u.trim(), &hash)?;
                info!("Akun admin '{}' dibuat dari environment variable.", u.trim());
            }
        }
    }

    if !db.has_admin()? {
        warn!("Belum ada akun Admin! Jalankan `./manage.sh` atau `rustbooth set-admin <user> <pass>` terlebih dahulu.");
    }

    let state = AppState {
        config: config.clone(),
        db: db.clone(),
        login_limiter: Arc::new(RateLimiter::new(12, 60)),
        gallery_limiter: Arc::new(RateLimiter::new(90, 60)),
    };

    // Background retention cleanup every 6 hours
    let cleanup_db = db.clone();
    let cleanup_cfg = config.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60 * 60 * 6));
        interval.tick().await; // skip immediate first tick
        loop {
            interval.tick().await;
            let enabled = cleanup_db
                .get_settings(cleanup_cfg.public_base_url_env.as_deref())
                .map(|s| s.auto_cleanup_enabled)
                .unwrap_or(true);
            if enabled {
                let ids = cleanup_db.find_expired_session_ids().unwrap_or_default();
                let mut count = 0usize;
                for sid in ids {
                    if cleanup_db.delete_session(&sid).unwrap_or(false) {
                        remove_dir_if_exists(&cleanup_cfg.sessions_dir().join(&sid));
                        count += 1;
                    }
                }
                if count > 0 {
                    info!("Auto-cleanup menghapus {count} sesi kedaluwarsa.");
                }
            }
        }
    });

    let op_addr: SocketAddr = format!("{}:{}", config.host, config.operator_port)
        .parse()
        .context("Alamat Operator tidak valid")?;
    let gal_addr: SocketAddr = format!("{}:{}", config.host, config.gallery_port)
        .parse()
        .context("Alamat Gallery tidak valid")?;

    let op_listener = TcpListener::bind(op_addr)
        .await
        .with_context(|| format!("Gagal bind port Operator {op_addr}"))?;
    let gal_listener = TcpListener::bind(gal_addr)
        .await
        .with_context(|| format!("Gagal bind port Gallery {gal_addr}"))?;

    let op_app = build_operator_router(state.clone());
    let gal_app = build_gallery_router(state);

    info!(
        "RustBooth Operator / Capture Studio aktif di http://{} (PORT {})",
        op_addr, config.operator_port
    );
    info!(
        "RustBooth Public Gallery aktif di http://{} (PORT {})",
        gal_addr, config.gallery_port
    );

    let op_server = axum::serve(
        op_listener,
        op_app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal());

    let gal_server = axum::serve(
        gal_listener,
        gal_app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal());

    let (r1, r2) = tokio::join!(op_server, gal_server);
    if let Err(e) = r1 {
        error!("Operator server error: {e}");
    }
    if let Err(e) = r2 {
        error!("Gallery server error: {e}");
    }
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("Menerima sinyal berhenti, menutup RustBooth dengan aman...");
}

fn handle_cli(args: &[String], config: &AppConfig, db: &Database) -> Result<()> {
    match args[0].as_str() {
        "check-init" => {
            if db.has_admin()? {
                println!("OK");
                Ok(())
            } else {
                Err(anyhow!("NOT_INITIALIZED"))
            }
        }
        "set-admin" => {
            if args.len() < 3 {
                return Err(anyhow!("Penggunaan: rustbooth set-admin <username> <password>"));
            }
            let hash = hash_password(&args[2])?;
            db.upsert_admin(args[1].trim(), &hash)?;
            println!("Admin '{}' berhasil disimpan.", args[1].trim());
            Ok(())
        }
        "add-operator" => {
            if args.len() < 3 {
                return Err(anyhow!("Penggunaan: rustbooth add-operator <username> <password>"));
            }
            let hash = hash_password(&args[2])?;
            db.create_user(args[1].trim(), &hash, "operator")?;
            println!("Operator '{}' berhasil ditambahkan.", args[1].trim());
            Ok(())
        }
        "list-users" => {
            let users = db.list_users()?;
            if users.is_empty() {
                println!("Belum ada akun terdaftar.");
            } else {
                for u in users {
                    println!("- {} [{}] (id: {})", u.username, u.role, u.id);
                }
            }
            Ok(())
        }
        "delete-user" => {
            if args.len() < 2 {
                return Err(anyhow!("Penggunaan: rustbooth delete-user <username>"));
            }
            let target = args[1].trim();
            let users = db.list_users()?;
            if let Some(u) = users.iter().find(|x| x.username == target) {
                if u.role == "admin" && db.count_admins()? <= 1 {
                    return Err(anyhow!("Tidak bisa menghapus admin terakhir."));
                }
            }
            if db.delete_user_by_username(target)? {
                println!("Akun '{}' berhasil dihapus.", target);
            } else {
                println!("Akun '{}' tidak ditemukan.", target);
            }
            Ok(())
        }
        "create-device-token" => {
            if args.len() < 2 {
                return Err(anyhow!("Penggunaan: rustbooth create-device-token <label>"));
            }
            let label = args[1..].join(" ");
            let raw = format!("rbk_{}", generate_base62_token(32));
            let hash = sha256_hex(&raw);
            let rec = db.create_device_token(label.trim(), &hash, "cli")?;
            println!("Device Token dibuat:");
            println!("  Label : {}", rec.label);
            println!("  ID    : {}", rec.id);
            println!("  Token : {}  (simpan sekarang, tidak ditampilkan lagi!)", raw);
            Ok(())
        }
        "list-tokens" => {
            let tokens = db.list_device_tokens()?;
            if tokens.is_empty() {
                println!("Belum ada device token.");
            } else {
                for t in tokens {
                    let st = if t.revoked { "REVOKED" } else { "ACTIVE" };
                    println!("- {} [{}] (id: {})", t.label, st, t.id);
                }
            }
            Ok(())
        }
        "revoke-token" => {
            if args.len() < 2 {
                return Err(anyhow!("Penggunaan: rustbooth revoke-token <token_id>"));
            }
            if db.revoke_device_token(args[1].trim())? {
                println!("Token '{}' dicabut.", args[1].trim());
            } else {
                println!("Token '{}' tidak ditemukan.", args[1].trim());
            }
            Ok(())
        }
        "stats" => {
            let (total, ready, pending, tpls, bytes_db) = db.count_summary()?;
            let disk = dir_size_bytes(&config.data_dir);
            println!("RustBooth Storage & Status:");
            println!("  Sesi total   : {total} (ready: {ready}, pending: {pending})");
            println!("  Template     : {tpls}");
            println!("  Total DB     : {:.2} MB", bytes_db as f64 / 1_048_576.0);
            println!("  Disk data/   : {:.2} MB", disk as f64 / 1_048_576.0);
            Ok(())
        }
        "cleanup" => {
            let ids = if args.len() >= 2 {
                let days: i64 = args[1].parse().context("Jumlah hari tidak valid")?;
                db.find_sessions_older_than_days(days)?
            } else {
                db.find_expired_session_ids()?
            };
            let mut deleted = 0usize;
            for sid in ids {
                if db.delete_session(&sid)? {
                    remove_dir_if_exists(&config.sessions_dir().join(&sid));
                    deleted += 1;
                }
            }
            println!("Cleanup selesai: {deleted} sesi dihapus.");
            Ok(())
        }
        other => Err(anyhow!(
            "Perintah tidak dikenal: {other}. Pilihan: check-init, set-admin, add-operator, list-users, delete-user, create-device-token, list-tokens, revoke-token, stats, cleanup"
        )),
    }
}
