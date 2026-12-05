use chrono::{Duration, Utc};
use rand::Rng;
use redis::AsyncCommands;
use sha2::{Digest, Sha256};

use crate::{error::AppError, state::AppState};

pub const OTP_TTL_SECS: i64 = 300;
pub const OTP_MAX_PER_WINDOW: i64 = 3;
pub const OTP_WINDOW_SECS: i64 = 600;
pub const OTP_MAX_ATTEMPTS: i16 = 5;
pub const DEV_CODE: &str = "123456";

pub fn hash_code(secret: &str, phone: &str, code: &str) -> String {
    let mut h = Sha256::new();
    h.update(secret.as_bytes());
    h.update(b":");
    h.update(phone.as_bytes());
    h.update(b":");
    h.update(code.as_bytes());
    hex::encode(h.finalize())
}

/// Rate-limit (3 per 10 min per phone), create and "send" a 6 digit code.
pub async fn request_code(st: &AppState, phone: &str) -> Result<(), AppError> {
    let key = format!("otp:rl:{phone}");
    let mut redis = st.redis.clone();
    let count: i64 = redis.incr(&key, 1).await?;
    if count == 1 {
        let _: () = redis.expire(&key, OTP_WINDOW_SECS).await?;
    }
    if count > OTP_MAX_PER_WINDOW {
        let ttl: i64 = redis.ttl(&key).await.unwrap_or(OTP_WINDOW_SECS);
        return Err(AppError::RateLimited(format!(
            "Too many codes requested. Try again in {} min",
            (ttl.max(60) + 59) / 60
        )));
    }

    let code = format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32));
    let code_hash = hash_code(&st.cfg.jwt_secret, phone, &code);
    let expires_at = Utc::now() + Duration::seconds(OTP_TTL_SECS);

    let mut tx = st.db.begin().await?;
    sqlx::query!("delete from otp_codes where phone = $1", phone)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "insert into otp_codes (phone, code_hash, expires_at) values ($1, $2, $3)",
        phone,
        code_hash,
        expires_at
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    if st.cfg.dev_otp {
        tracing::info!(%phone, %code, "DEV OTP code (123456 also accepted)");
    }
    let message = format!(
        "Your Kaarigar code is {code}. It expires in {} minutes. Don't share it with anyone.",
        OTP_TTL_SECS / 60
    );
    if let Err(e) = st.sms.send(phone, &message).await {
        tracing::warn!(%phone, error = %e, "sending OTP failed");
        // Don't leave a code the user never received, and don't charge the rate limit for it.
        sqlx::query!("delete from otp_codes where phone = $1", phone)
            .execute(&st.db)
            .await?;
        let _: redis::RedisResult<i64> = redis.decr(&key, 1).await;
        return Err(AppError::OtpSendFailed(
            "Could not send the code. Please try again".into(),
        ));
    }
    Ok(())
}

/// Check a code. In dev mode `123456` is always accepted.
pub async fn verify_code(st: &AppState, phone: &str, code: &str) -> Result<(), AppError> {
    if st.cfg.dev_otp && code == DEV_CODE {
        sqlx::query!("delete from otp_codes where phone = $1", phone)
            .execute(&st.db)
            .await?;
        return Ok(());
    }
    let wrong = || AppError::InvalidOtp("Wrong or expired code".into());

    let mut tx = st.db.begin().await?;
    let row = sqlx::query!(
        "select code_hash, attempts from otp_codes
         where phone = $1 and expires_at > now()
         order by expires_at desc limit 1
         for update",
        phone
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(wrong());
    };
    if row.attempts >= OTP_MAX_ATTEMPTS {
        return Err(AppError::InvalidOtp(
            "Too many wrong tries. Request a new code".into(),
        ));
    }
    if row.code_hash != hash_code(&st.cfg.jwt_secret, phone, code) {
        sqlx::query!(
            "update otp_codes set attempts = attempts + 1 where phone = $1",
            phone
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Err(wrong());
    }
    sqlx::query!("delete from otp_codes where phone = $1", phone)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
