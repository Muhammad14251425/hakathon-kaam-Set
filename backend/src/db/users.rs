use sqlx::PgExecutor;
use uuid::Uuid;

use crate::{
    domain::scoring::pct_positive,
    models::{Role, User, WorkerProfile, WorkerPublic},
};

/// Find or create the user for a phone number, and make sure they have a customer profile.
pub async fn upsert_by_phone(db: &sqlx::PgPool, phone: &str) -> sqlx::Result<User> {
    let mut tx = db.begin().await?;
    let user = sqlx::query_as!(
        User,
        "insert into users (id, phone) values ($1, $2)
         on conflict (phone) do update set phone = excluded.phone
         returning id, phone, name, created_at",
        Uuid::now_v7(),
        phone
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "insert into customer_profiles (user_id) values ($1) on conflict do nothing",
        user.id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(user)
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<User>> {
    sqlx::query_as!(
        User,
        "select id, phone, name, created_at from users where id = $1",
        id
    )
    .fetch_optional(db)
    .await
}

pub async fn set_name(db: impl PgExecutor<'_>, id: Uuid, name: &str) -> sqlx::Result<User> {
    sqlx::query_as!(
        User,
        "update users set name = $2 where id = $1 returning id, phone, name, created_at",
        id,
        name
    )
    .fetch_one(db)
    .await
}

pub async fn roles(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Vec<Role>> {
    let is_worker = sqlx::query_scalar!(
        r#"select exists(select 1 from worker_profiles where user_id = $1) as "e!""#,
        id
    )
    .fetch_one(db)
    .await?;
    Ok(if is_worker {
        vec![Role::Customer, Role::Worker]
    } else {
        vec![Role::Customer]
    })
}

pub async fn worker_profile(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Option<WorkerProfile>> {
    let row = sqlx::query!(
        r#"select wp.user_id, t.slug as trade_slug, t.name as trade_name, wp.cnic,
                  wp.experience_years, wp.bio,
                  ST_Y(wp.base_location::geometry) as "base_lat!",
                  ST_X(wp.base_location::geometry) as "base_lng!",
                  wp.base_area_name, wp.work_radius_km, wp.is_online,
                  wp.thumbs_up, wp.thumbs_down, wp.jobs_completed
           from worker_profiles wp join trades t on t.id = wp.trade_id
           where wp.user_id = $1"#,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| WorkerProfile {
        user_id: r.user_id,
        trade_slug: r.trade_slug,
        trade_name: r.trade_name,
        cnic: r.cnic,
        experience_years: r.experience_years,
        bio: r.bio,
        base_lat: r.base_lat,
        base_lng: r.base_lng,
        base_area_name: r.base_area_name,
        work_radius_km: r.work_radius_km,
        is_online: r.is_online,
        thumbs_up: r.thumbs_up,
        thumbs_down: r.thumbs_down,
        jobs_completed: r.jobs_completed,
        pct_positive: pct_positive(r.thumbs_up, r.thumbs_down),
    }))
}

pub async fn worker_public(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Option<WorkerPublic>> {
    let row = sqlx::query!(
        r#"select u.id, u.name, t.slug as trade_slug, t.name as trade_name,
                  wp.thumbs_up, wp.thumbs_down, wp.jobs_completed, wp.experience_years
           from worker_profiles wp
           join users u on u.id = wp.user_id
           join trades t on t.id = wp.trade_id
           where wp.user_id = $1"#,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| WorkerPublic {
        id: r.id,
        name: r.name,
        trade_slug: r.trade_slug,
        trade_name: r.trade_name,
        thumbs_up: r.thumbs_up,
        thumbs_down: r.thumbs_down,
        pct_positive: pct_positive(r.thumbs_up, r.thumbs_down),
        jobs_completed: r.jobs_completed,
        experience_years: r.experience_years,
    }))
}
