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

pub const DEMO_CUSTOMER: (&str, &str) = ("+923000000000", "Ayesha Khan");

/// (phone, name, trade, lat, lng, area, radius, up, down, jobs, experience)
#[allow(clippy::type_complexity)]
pub const DEMO_WORKERS: [(&str, &str, &str, f64, f64, &str, i16, i32, i32, i32, i16); 12] = [
    (
        "+923000000001",
        "Imran Ali",
        "ac",
        24.9215,
        67.0935,
        "Gulshan-e-Iqbal, Block 13",
        5,
        46,
        3,
        52,
        8,
    ),
    (
        "+923000000002",
        "Bilal Ahmed",
        "ac",
        24.9180,
        67.0990,
        "Gulshan-e-Iqbal, Block 10",
        3,
        31,
        4,
        37,
        6,
    ),
    (
        "+923000000003",
        "Kashif Raza",
        "plumber",
        24.9250,
        67.0880,
        "Gulshan-e-Iqbal, Block 6",
        5,
        58,
        2,
        63,
        12,
    ),
    (
        "+923000000004",
        "Shahid Hussain",
        "plumber",
        24.9105,
        67.1250,
        "Gulistan-e-Johar, Block 15",
        3,
        22,
        3,
        26,
        5,
    ),
    (
        "+923000000005",
        "Naveed Khan",
        "electrician",
        24.9160,
        67.0920,
        "Gulshan-e-Iqbal, Block 13-D",
        3,
        40,
        5,
        47,
        10,
    ),
    (
        "+923000000006",
        "Faisal Iqbal",
        "electrician",
        24.9050,
        67.1300,
        "Gulistan-e-Johar, Block 7",
        5,
        12,
        1,
        14,
        3,
    ),
    (
        "+923000000007",
        "Asif Mehmood",
        "mechanic",
        24.9300,
        67.0950,
        "Gulshan-e-Iqbal, Block 2",
        5,
        35,
        6,
        42,
        15,
    ),
    (
        "+923000000008",
        "Usman Ghani",
        "mechanic",
        24.9000,
        67.1200,
        "Gulistan-e-Johar, Block 12",
        3,
        0,
        0,
        0,
        2,
    ),
    (
        "+923000000009",
        "Zahid Qureshi",
        "carpenter",
        24.9220,
        67.1010,
        "Gulshan-e-Iqbal, Block 11",
        5,
        27,
        2,
        30,
        20,
    ),
    (
        "+923000000010",
        "Rashid Baloch",
        "carpenter",
        24.9080,
        67.1350,
        "Gulistan-e-Johar, Block 18",
        3,
        9,
        2,
        11,
        4,
    ),
    (
        "+923000000011",
        "Tariq Jamil",
        "painter",
        24.9190,
        67.0860,
        "Gulshan-e-Iqbal, Block 5",
        5,
        19,
        1,
        21,
        9,
    ),
    (
        "+923000000012",
        "Sajid Ali",
        "painter",
        24.9120,
        67.1280,
        "Gulistan-e-Johar, Block 9",
        5,
        14,
        3,
        18,
        7,
    ),
];

async fn upsert_user(db: &PgPool, phone: &str, name: &str) -> anyhow::Result<uuid::Uuid> {
    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into users (id, phone, name) values ($1, $2, $3)
         on conflict (phone) do update set name = excluded.name
         returning id",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(phone)
    .bind(name)
    .fetch_one(db)
    .await?;
    sqlx::query("insert into customer_profiles (user_id) values ($1) on conflict do nothing")
        .bind(id)
        .execute(db)
        .await?;
    Ok(id)
}

/// Demo data (`kaarigar seed`): 12 online workers around Gulshan-e-Iqbal / Gulistan-e-Johar
/// and one customer. Idempotent: re-running refreshes them (and puts the workers back online;
/// the presence sweeper takes workers offline 10 min after `last_seen_at`).
pub async fn seed_demo(db: &PgPool) -> anyhow::Result<()> {
    ensure_trades(db).await?;
    upsert_user(db, DEMO_CUSTOMER.0, DEMO_CUSTOMER.1).await?;
    for (phone, name, trade, lat, lng, area, radius, up, down, jobs, exp) in DEMO_WORKERS {
        let id = upsert_user(db, phone, name).await?;
        sqlx::query(
            "insert into worker_profiles
               (user_id, trade_id, experience_years, bio, base_location, base_area_name,
                work_radius_km, is_online, last_location, last_seen_at, thumbs_up, thumbs_down,
                jobs_completed)
             values ($1, (select id from trades where slug = $2), $3, $4,
                     ST_SetSRID(ST_MakePoint($5, $6), 4326)::geography, $7, $8, true,
                     ST_SetSRID(ST_MakePoint($5, $6), 4326)::geography, now(), $9, $10, $11)
             on conflict (user_id) do update set
               trade_id = excluded.trade_id, experience_years = excluded.experience_years,
               bio = excluded.bio, base_location = excluded.base_location,
               base_area_name = excluded.base_area_name, work_radius_km = excluded.work_radius_km,
               is_online = true, last_location = excluded.last_location, last_seen_at = now(),
               thumbs_up = excluded.thumbs_up, thumbs_down = excluded.thumbs_down,
               jobs_completed = excluded.jobs_completed",
        )
        .bind(id)
        .bind(trade)
        .bind(exp)
        .bind(format!("{exp} years experience in {area}"))
        .bind(lng)
        .bind(lat)
        .bind(area)
        .bind(radius)
        .bind(up)
        .bind(down)
        .bind(jobs)
        .execute(db)
        .await?;
    }
    tracing::info!(
        workers = DEMO_WORKERS.len(),
        customer = DEMO_CUSTOMER.0,
        "seeded demo data (log in with code 123456 when DEV_OTP=true)"
    );
    Ok(())
}
