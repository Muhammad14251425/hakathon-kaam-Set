use std::time::Duration;

use anyhow::Context;
use kaarigar::{config::Config, db, telemetry, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;

/// `kaarigar [serve|migrate|seed]` (default: serve).
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load .env from the backend dir or the repo root (dev only; ignored if missing).
    let _ = dotenvy::dotenv();
    let _ = dotenvy::from_filename("../.env");
    telemetry::init();

    let cmd = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let cfg = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await
        .context("connecting to Postgres")?;
    MIGRATOR.run(&db).await.context("running migrations")?;
    db::seed::ensure_trades(&db).await?;

    match cmd.as_str() {
        "migrate" => {
            tracing::info!("migrations applied");
            Ok(())
        }
        "seed" => db::seed::seed_demo(&db).await,
        "serve" => serve(cfg, db).await,
        other => anyhow::bail!("unknown command `{other}` (expected serve, migrate or seed)"),
    }
}

async fn serve(cfg: Config, db: sqlx::PgPool) -> anyhow::Result<()> {
    let bind = cfg.bind_addr.clone();
    let state = AppState::new(cfg, db).await?;
    state.start_background().await;
    let app = kaarigar::router(state);
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("binding {bind}"))?;
    tracing::info!(addr = %bind, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("shutting down");
}
