//! S3 / MinIO storage. The app uploads directly with presigned PUT URLs; responses carry
//! short-lived presigned GET URLs, never raw keys.
//!
//! Two clients: `internal` talks to `S3_ENDPOINT` (e.g. `http://minio:9000` inside compose),
//! `public` is only used to sign URLs for `S3_PUBLIC_ENDPOINT` (an address the phone can reach).
//! Presigning is a local computation, so the public endpoint never has to be reachable from here.

use std::time::Duration;

use aws_sdk_s3::{
    config::{BehaviorVersion, Credentials, Region},
    presigning::PresigningConfig,
    Client,
};
use uuid::Uuid;

use crate::{config::Config, error::AppError};

#[derive(Clone)]
pub struct Storage {
    internal: Client,
    public: Client,
    bucket: String,
    ttl: Duration,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize, utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum UploadKind {
    Voice,
    Image,
    Video,
}

impl UploadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            UploadKind::Voice => "voice",
            UploadKind::Image => "image",
            UploadKind::Video => "video",
        }
    }

    /// File extension for an allowed content type, or `None` if the type is not allowed.
    pub fn extension(self, content_type: &str) -> Option<&'static str> {
        let ct = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match (self, ct.as_str()) {
            (UploadKind::Voice, "audio/m4a" | "audio/x-m4a" | "audio/mp4" | "audio/aac") => {
                Some("m4a")
            }
            (UploadKind::Voice, "audio/mpeg" | "audio/mp3") => Some("mp3"),
            (UploadKind::Voice, "audio/webm") => Some("webm"),
            (UploadKind::Voice, "audio/ogg") => Some("ogg"),
            (UploadKind::Voice, "audio/wav" | "audio/x-wav") => Some("wav"),
            (UploadKind::Voice, "audio/3gpp") => Some("3gp"),
            (UploadKind::Image, "image/jpeg" | "image/jpg") => Some("jpg"),
            (UploadKind::Image, "image/png") => Some("png"),
            (UploadKind::Image, "image/webp") => Some("webp"),
            (UploadKind::Image, "image/heic") => Some("heic"),
            (UploadKind::Video, "video/mp4") => Some("mp4"),
            (UploadKind::Video, "video/quicktime") => Some("mov"),
            (UploadKind::Video, "video/webm") => Some("webm"),
            (UploadKind::Video, "video/3gpp") => Some("3gp"),
            _ => None,
        }
    }
}

/// Object key for a new upload: `{kind}/{user_id}/{uuid}.{ext}`.
pub fn new_key(kind: UploadKind, user_id: Uuid, ext: &str) -> String {
    format!("{}/{}/{}.{}", kind.as_str(), user_id, Uuid::now_v7(), ext)
}

/// True when `key` was issued to `user_id` for one of `kinds`.
pub fn key_belongs_to(key: &str, user_id: Uuid, kinds: &[UploadKind]) -> bool {
    let valid_chars = key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '.' | '_'));
    valid_chars
        && !key.contains("..")
        && kinds
            .iter()
            .any(|k| key.starts_with(&format!("{}/{}/", k.as_str(), user_id)))
}

fn client(cfg: &Config, endpoint: &str) -> Client {
    let creds = Credentials::new(
        cfg.s3_access_key.clone(),
        cfg.s3_secret_key.clone(),
        None,
        None,
        "env",
    );
    let conf = aws_sdk_s3::config::Builder::new()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(cfg.s3_region.clone()))
        .endpoint_url(endpoint)
        .credentials_provider(creds)
        .force_path_style(true)
        .build();
    Client::from_conf(conf)
}

impl Storage {
    pub fn new(cfg: &Config) -> Self {
        Self {
            internal: client(cfg, &cfg.s3_endpoint),
            public: client(cfg, &cfg.s3_public_endpoint),
            bucket: cfg.s3_bucket.clone(),
            ttl: Duration::from_secs(cfg.presign_ttl_secs),
        }
    }

    pub fn ttl_secs(&self) -> u64 {
        self.ttl.as_secs()
    }

    fn presign_cfg(&self) -> Result<PresigningConfig, AppError> {
        PresigningConfig::expires_in(self.ttl).map_err(|e| AppError::Internal(e.into()))
    }

    /// Presigned PUT. The client must send the same `Content-Type` header.
    pub async fn presign_put(&self, key: &str, content_type: &str) -> Result<String, AppError> {
        let req = self
            .public
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .presigned(self.presign_cfg()?)
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
        Ok(req.uri().to_string())
    }

    /// Presigned GET for a stored key.
    pub async fn presign_get(&self, key: &str) -> Result<String, AppError> {
        let req = self
            .public
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .presigned(self.presign_cfg()?)
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
        Ok(req.uri().to_string())
    }

    pub async fn presign_get_opt(&self, key: Option<&str>) -> Result<Option<String>, AppError> {
        match key {
            Some(k) => Ok(Some(self.presign_get(k).await?)),
            None => Ok(None),
        }
    }

    pub async fn presign_get_all(&self, keys: &[String]) -> Result<Vec<String>, AppError> {
        let mut out = Vec::with_capacity(keys.len());
        for k in keys {
            out.push(self.presign_get(k).await?);
        }
        Ok(out)
    }

    /// Read an uploaded object (internal endpoint), refusing anything over `max_bytes`.
    pub async fn get_bytes(&self, key: &str, max_bytes: u64) -> Result<Vec<u8>, AppError> {
        let too_big = || {
            AppError::BadRequest(format!(
                "file is larger than {} MB",
                max_bytes / (1024 * 1024)
            ))
        };
        let head = self
            .internal
            .head_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| {
                let se = e.into_service_error();
                if se.is_not_found() {
                    AppError::BadRequest("upload not found; upload the file first".into())
                } else {
                    AppError::Internal(se.into())
                }
            })?;
        if u64::try_from(head.content_length().unwrap_or(0)).unwrap_or(0) > max_bytes {
            return Err(too_big());
        }
        let obj = self
            .internal
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| AppError::Internal(e.into_service_error().into()))?;
        let data = obj
            .body
            .collect()
            .await
            .map_err(|e| AppError::Internal(e.into()))?
            .into_bytes()
            .to_vec();
        if data.len() as u64 > max_bytes {
            return Err(too_big());
        }
        Ok(data)
    }

    /// Create the bucket if it is missing (best effort; compose also creates it).
    pub async fn ensure_bucket(&self) {
        if self
            .internal
            .head_bucket()
            .bucket(&self.bucket)
            .send()
            .await
            .is_ok()
        {
            return;
        }
        match self
            .internal
            .create_bucket()
            .bucket(&self.bucket)
            .send()
            .await
        {
            Ok(_) => tracing::info!(bucket = %self.bucket, "created bucket"),
            Err(e) => tracing::warn!(error = %e, bucket = %self.bucket, "could not create bucket"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        assert_eq!(UploadKind::Voice.extension("audio/m4a"), Some("m4a"));
        assert_eq!(UploadKind::Image.extension("image/jpeg"), Some("jpg"));
        assert_eq!(
            UploadKind::Video.extension("video/mp4; codecs=avc1"),
            Some("mp4")
        );
        assert_eq!(UploadKind::Voice.extension("image/png"), None);
        assert_eq!(UploadKind::Image.extension("application/pdf"), None);
    }

    #[test]
    fn key_ownership() {
        let u = Uuid::now_v7();
        let other = Uuid::now_v7();
        let k = new_key(UploadKind::Voice, u, "m4a");
        assert!(key_belongs_to(&k, u, &[UploadKind::Voice]));
        assert!(!key_belongs_to(&k, u, &[UploadKind::Image]));
        assert!(!key_belongs_to(&k, other, &[UploadKind::Voice]));
        assert!(!key_belongs_to(
            &format!("voice/{u}/../x.m4a"),
            u,
            &[UploadKind::Voice]
        ));
    }

    #[tokio::test]
    async fn presigned_urls_use_public_endpoint() {
        let mut cfg = Config::for_tests("postgres://x".into());
        cfg.s3_endpoint = "http://minio:9000".into();
        cfg.s3_public_endpoint = "http://192.168.1.20:9000".into();
        let s = Storage::new(&cfg);
        let url = s
            .presign_put("voice/x/y.m4a", "audio/m4a")
            .await
            .expect("presign");
        assert!(
            url.starts_with("http://192.168.1.20:9000/kaarigar-media/voice/x/y.m4a?"),
            "{url}"
        );
        assert!(url.contains("X-Amz-Signature"));
    }
}
