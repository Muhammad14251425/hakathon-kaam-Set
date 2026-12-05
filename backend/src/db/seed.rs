//! Seed data. `ensure_trades` is idempotent reference data and also runs at server start;
//! `seed_demo` (the `kaarigar seed` command) adds demo workers and a demo customer.

use sqlx::PgPool;

pub const TRADES: [(&str, &str); 6] = [
    ("ac", "AC technician"),
    ("plumber", "Plumber"),
    ("electrician", "Electrician"),
    ("mechanic", "Mechanic"),
    ("carpenter", "Carpenter"),
    ("painter", "Painter"),
];

/// Insert the 6 trades if they are missing.
pub async fn ensure_trades(db: &PgPool) -> anyhow::Result<()> {
    for (slug, name) in TRADES {
        sqlx::query!(
            "insert into trades (slug, name) values ($1, $2)
             on conflict (slug) do update set name = excluded.name",
            slug,
            name
        )
        .execute(db)
        .await?;
    }
    Ok(())
}

/// Demo data for local testing. Filled in at milestone 6.
pub async fn seed_demo(db: &PgPool) -> anyhow::Result<()> {
    ensure_trades(db).await?;
    tracing::info!("seeded trades");
    Ok(())
}
