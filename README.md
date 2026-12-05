# KAAMSET

A marketplace for home and vehicle repair work in Karachi. A customer describes the problem by voice, photo or text
(with an AI assistant that asks follow-up questions and estimates a price level), nearby workers send offers, and the
customer picks one. Rust backend (`backend/`) + Expo React Native app (`mobile/`).

## Download the Android app

**[⬇ Download the latest APK](https://github.com/Muhammad14251425/hakathon-kaam-Set/releases/latest/download/kaamset-1.0.0-preview-arm64.apk)**
(18 MB, Android 64-bit phones) · also in the [`apk/`](apk/) folder · [all releases](https://github.com/Muhammad14251425/hakathon-kaam-Set/releases)

Open the file on your phone and allow installs from your browser when asked. Sign in with your mobile number;
the code arrives on WhatsApp.

## Live

- API: https://api.ustaag.phyntech.com (Swagger UI at [`/docs`](https://api.ustaag.phyntech.com/docs))
- Deployment: [`deploy/README.md`](deploy/README.md)

## Docs

- Plan, decisions and the API contract: [`docs/PLAN.md`](docs/PLAN.md)
- AI problem intake: [`docs/AI_INTAKE.md`](docs/AI_INTAKE.md)
- API guide: [`docs/API.md`](docs/API.md); local OpenAPI/Swagger at `http://localhost:8080/docs`
- Mobile app: see [`mobile/`](mobile/) (its own README)

> The project's code name is `kaarigar`: you'll see it in the Rust crate, binary, database and bucket names below.

## Backend quick start

Needs Docker.

```bash
cp .env.example .env          # optional; compose has dev defaults
docker compose up -d --build  # postgres+postgis, redis, minio (+ bucket), backend on :8080
curl http://localhost:8080/health
docker compose exec backend kaarigar seed   # 12 demo workers + demo customer
```

Log in from the app with any Pakistani mobile number and code **123456** (`DEV_OTP=true`).
Demo customer: `03000000000`; demo workers: `03000000001` … `03000000012` (see `backend/src/db/seed.rs`).
Demo workers are put online by the seed; the presence sweeper sets them offline after 10 min without a heartbeat,
so re-run the seed before a demo.

### Using a phone on the same Wi-Fi

The API binds `0.0.0.0:8080`. Presigned upload/download URLs point at `S3_PUBLIC_ENDPOINT`, which must be
reachable from the phone. Set it to your computer's LAN IP in `.env`, then restart:

```bash
S3_PUBLIC_ENDPOINT=http://192.168.1.20:9000
docker compose up -d backend
```

### Services and ports

| service | port | notes |
|---|---|---|
| backend | 8080 | `/health`, `/api/v1/*`, `/docs` |
| postgres (PostGIS 16) | 5432 | `kaarigar` / `kaarigar` |
| redis 7 | 6379 | OTP rate limits, pub/sub for WebSockets |
| minio | 9000 (S3), 9001 (console) | `kaarigar` / `kaarigar-secret`, bucket `kaarigar-media` |

MinIO no longer publishes Docker Hub images; compose uses `cgr.dev/chainguard/minio`.

### Configuration

All settings come from environment variables; see [`.env.example`](.env.example) for the full list with comments.
For production set at least `JWT_SECRET`, `DEV_OTP=false`, `CORS_PERMISSIVE=false` + `CORS_ORIGINS`,
`S3_*`, and `PUSH_ENABLED=true`.

OTP codes go out over WhatsApp with `OTP_SENDER=whatsapp` plus `EVOLUTION_URL`, `EVOLUTION_API_KEY` and
`EVOLUTION_INSTANCE` (an Evolution API v2 instance); the default `OTP_SENDER=log` only logs them.

The AI problem intake uses `AI_PROVIDER=mock` by default (offline, deterministic). For real analysis set
`AI_PROVIDER=openai` and `OPENAI_API_KEY` (models: `OPENAI_MODEL=gpt-6.2-sol`, `OPENAI_TRANSCRIBE_MODEL=gpt-transcribe`).
Categories and price tiers are JSON in `backend/config/` (see `docs/AI_INTAKE.md`).

### Binary commands

`kaarigar serve` (default; applies migrations, then serves), `kaarigar migrate`, `kaarigar seed`.

## Backend development

Rust stable (edition 2021). Start the infrastructure, then run against it:

```bash
docker compose up -d postgres redis minio minio-init
cd backend
export DATABASE_URL=postgres://kaarigar:kaarigar@localhost:5432/kaarigar
export JWT_SECRET=dev-only-jwt-secret-change-me DEV_OTP=true LOG_FORMAT=pretty
cargo run                       # serve on 0.0.0.0:8080
cargo run -- seed
```

Quality gates (all must pass before a commit):

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                      # unit + integration tests; needs the compose Postgres and Redis
```

Integration tests use `#[sqlx::test]`, which creates a throwaway database per test on the server in
`DATABASE_URL` (so the user needs `CREATEDB`; the compose user is a superuser) and runs the migrations.
They also need Redis at `REDIS_URL` (default `redis://localhost:6379`).

Queries are compile-time checked by sqlx. After changing SQL, refresh the offline cache, which is committed so
Docker builds don't need a database:

```bash
cargo install sqlx-cli --no-default-features --features postgres,rustls   # once
cargo sqlx prepare -- --all-targets
```

Migrations live in `backend/migrations/` and are embedded in the binary.

### Layout

```
backend/src/
  main.rs        serve | migrate | seed
  config.rs      env config          error.rs   AppError -> {error:{code,message}}
  auth/          otp, jwt, refresh tokens, phone normalisation, extractors, SmsSender
  routes/        one module per resource (+ ws.rs)
  domain/        request state machine, scoring, radius rules (unit tested)
  services/      storage (S3/MinIO), push (Expo), estimate (mock AI), realtime (Redis pub/sub), events
  jobs/          radius_expander, expirer, presence_sweeper (FOR UPDATE SKIP LOCKED)
  db/            queries / view builders, cursor pagination, seed
backend/tests/   integration tests against the real Postgres + Redis
```

### Docker image

`backend/Dockerfile` is a multi-stage build (Rust on Alpine → static musl binary on `alpine:3.20`), about 36 MB.
It builds with `SQLX_OFFLINE=true` from the committed `.sqlx/`. The image's healthcheck calls `/health`.
