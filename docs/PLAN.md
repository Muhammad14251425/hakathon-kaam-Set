# Kaarigar MVP1 — Build plan

Source of truth: the product spec (kept outside this repo). This file records the milestone plan, the
decisions taken where the spec leaves room, and the **API contract** that both the Rust backend and
the Expo app build against. If the backend has to diverge from a shape below, update this file in
the same commit.

## Work split
- **Backend** (`backend/`, `docker-compose.yml`, `.env.example`, `docs/API.md`): built by a separate agent.
- **Mobile** (`mobile/`): built in the main session.
- Both commit to the same repo; each side stages only its own paths.

## Milestones
1. Scaffold — compose (postgis, redis, minio + bucket init, backend), `/api/v1/health`, Expo app with theme, fonts, router groups, i18n.
2. Auth — OTP (Redis rate limit, dev code 123456), JWT access 15 min / refresh 30 d hashed, role choice, worker onboarding.
3. Requests + estimate + uploads — presign, mock estimate, create + dispatch, worker feed privacy-filtered, preview-count.
4. Offers + realtime + push — offers CRUD, scoring, WS over Redis pub/sub, Expo push, background jobs.
5. Accept → job → rating — accept, start code + lockout, live location, complete, rating counters.
6. Polish — states, dark mode, a11y, seed, README, API.md, OpenAPI `/docs`, image < 50 MB.

## Risks
- Rust is installed in WSL (Ubuntu 24.04); the backend is built and tested there against the compose
  Postgres/Redis on localhost. sqlx compile-time checks use `cargo sqlx prepare`
  (`.sqlx/` committed) so Docker builds work offline (`SQLX_OFFLINE=true`).
- `react-native-maps` needs a development build (`npx expo run:android`); Expo Go works for everything else.
- `docs/prototype.html` was not supplied; screens follow the spec text.

## Decisions
- **Roles**: every verified user automatically gets a `customer_profiles` row, so `roles` is
  `["customer"]` or `["customer","worker"]`. Choose-role on first login just routes: Customer → home,
  Worker → onboarding (which creates the worker profile). "First login" = `user.name == null`.
- **API base**: everything under `/api/v1`, including `/api/v1/health` and `/api/v1/ws`. `/health` is also served at root for Coolify.
- **Pagination**: `?cursor=<opaque>&limit=<1..50, default 20>` → `{ "items": [...], "next_cursor": string|null }`.
- **Phone normalisation**: `03XXXXXXXXX` → `+923XXXXXXXXX`; anything else → 422 `INVALID_PHONE`.
- **Cancel by worker** after accept: `POST /worker/jobs/:id/cancel`; `cancelled_by` column (`customer|worker|system`) added to `job_requests`.
- **Start code lockout**: columns `start_code_attempts smallint`, `start_code_locked_until timestamptz` on `job_requests`.
- **Median AI price** for scoring = the midpoint of the `ai_intake` price tier (fixed range), else `(price_min + price_max)/2`
  of the request's `ai_estimate`, falling back to the mock estimate for the trade.
- **ETA "Tomorrow"** chip = 1440 minutes.
- **Worker dots on the finding map**: `preview-count` returns online matching workers' locations rounded to 3 decimals (~100 m) — never exact.
- **Distance** is always rounded to 0.1 km in every response.
- **Media**: responses carry presigned GET URLs (`voice_url`, `media_urls`), valid 15 min.
- **Mobile route folders**: `app/customer/…` and `app/worker/…` are plain folders, not `(customer)`/`(worker)`
  groups. Both apps have `jobs`, `account` and `job/[id]` screens, and route groups would give them the same URL,
  which expo-router rejects. Each folder still holds a `(tabs)` group plus its stack screens, as the spec lays out.
- **Styling**: NativeWind 4 (Tailwind 3.4) at the user's request. Design tokens live in `tailwind.config.js` + `global.css`
  (surface colours are CSS variables that switch with the system colour scheme); `src/theme/tokens.ts` mirrors them for
  icons and maps.
- **Mobile API URL**: `EXPO_PUBLIC_API_URL`; if unset, the app uses the Metro host's IP on port 8080, so a phone on the
  same Wi-Fi reaches the backend with no setup.
- **Push grouping**: `offer.new` pushes for the first 3 offers; later offers send one "N more offers" push at most every 60 s.

### Backend decisions
- **MinIO image**: MinIO no longer publishes images on Docker Hub, so compose uses `cgr.dev/chainguard/minio`
  (it also ships `mc`, used by the one-off `minio-init` bucket step). The backend also creates the bucket on start (best effort).
- **Presigned URLs** are signed for `S3_PUBLIC_ENDPOINT` (path style, `/<bucket>/<key>`), separate from the internal
  `S3_ENDPOINT`, so a phone on the LAN (or prod domain) can reach them. Upload keys are `{kind}/{user_id}/{uuid}.{ext}`
  and the API only accepts keys under the caller's own prefix. Clients must PUT with the same `Content-Type` they presigned.
- **Trades** are reference data: `ensure_trades` runs on every start (idempotent) as well as in `kaarigar seed`, so a fresh
  deploy is usable before seeding. Demo workers/customer only come from `kaarigar seed`.
- **Binary commands**: `kaarigar serve` (default; runs migrations first), `kaarigar migrate`, `kaarigar seed`.
- **Matching** uses `base_location`; **distances** shown to workers/customers use the worker's `last_location`, falling
  back to `base_location`.
- **OTP**: 6 digits, 5 min, max 5 wrong tries per code; a new request replaces the old code. With `DEV_OTP=true`
  `123456` is accepted for any number without requesting a code first.
- **OTP delivery**: `OTP_SENDER=log` (default) or `whatsapp` (Evolution API v2 `sendText`, number = E.164 digits without `+`,
  10 s timeout). On a send failure `POST /auth/otp/request` returns 502 `OTP_SEND_FAILED`, the unsent code is deleted and
  the attempt does not count against the 3-per-10-min limit. `DEV_OTP=true` still logs the code and accepts 123456.
- **Refresh token** format `"{id}.{secret}"`; SHA-256 of the secret is stored; refresh rotates (old token revoked).
- **Offers**: one row per (request, worker). Re-offering after a withdraw re-activates the same row (same id).
  A second POST while active → 409 `CONFLICT`. Only dispatched workers may offer (otherwise 404).
  Withdrawing the last offer leaves the request in `receiving_offers` (no transition back to `open`).
- **Accept** returns 409 `CONFLICT` if the chosen worker meanwhile got another accepted job.
- **Expiry**: `open`/`receiving_offers` expire after 10 min if they have no *active* offers, otherwise after 30 min;
  `cancelled_by='system'`. Notified workers get `request.status` (and `offer.closed` for their offer).
- **Cancel events**: notified workers get `request.cancelled` + `request.status`; the accepted worker gets `request.status` + push.
- **Start code**: wrong code → 422 `INVALID_START_CODE` with `error.attempts_left`; the 5th wrong try locks for 10 min
  (423 `LOCKED`, even with the right code). `start_code` is returned only while `accepted`/`in_progress`.
- **Ratings** increment `jobs_completed` (per spec), so it counts rated jobs. Monthly earnings count jobs `completed`/`rated`
  with `completed_at` in the current Asia/Karachi calendar month.
- **`GET /requests/:id/worker-location`** returns the worker's last known location (or base) while `accepted`/`in_progress`, else `null`;
  `worker.location` events are only sent while `accepted` (en route).
- **Push**: `PUSH_ENABLED=false` only logs. Pushes: `request.new`, `offer.new` (first 3, then ≤1 grouped/min), `offer.accepted`,
  `request.status` → in_progress/completed, plus worker/customer cancellation notices.
- **Background jobs** run in every instance with `RUN_JOBS=true` (default); rows are claimed with `FOR UPDATE SKIP LOCKED`.
- **OpenAPI**: generated by utoipa, served at `/api-docs/openapi.json`; `/docs` is a small HTML page loading Swagger UI
  from the unpkg CDN (embedding `utoipa-swagger-ui` pushed the image past 50 MB).
- **CORS** is permissive when `CORS_PERMISSIVE=true` (default for dev); otherwise only `CORS_ORIGINS`.

## API contract (JSON, snake_case)

Errors: `{ "error": { "code": "INVALID_STATE", "message": "..." } }`. Codes used: `VALIDATION`,
`INVALID_PHONE`, `RATE_LIMITED`(429), `INVALID_OTP`, `UNAUTHORIZED`(401), `FORBIDDEN`(403),
`NOT_FOUND`(404), `INVALID_STATE`(409), `CONFLICT`(409), `LOCKED`(423, start code),
`OTP_SEND_FAILED`(502, OTP could not be delivered), `INTERNAL`(500).

### Common types
```ts
type Role = 'customer' | 'worker';
type RequestStatus = 'open'|'receiving_offers'|'accepted'|'in_progress'|'completed'|'rated'|'expired'|'cancelled';
type OfferStatus = 'active'|'withdrawn'|'accepted'|'closed';
type WhenSlot = 'now'|'this_evening'|'tomorrow';
type Page<T> = { items: T[]; next_cursor: string | null };

type User = { id: string; phone: string; name: string | null; created_at: string };
type Trade = { id: number; slug: string; name: string };

type Estimate = {
  trade_slug: string; issue: string; likely_cause: string; usual_job: string;
  price_min_pkr: number; price_max_pkr: number; duration_text: string; confidence: number; // 0..1
};

type WorkerProfile = {
  user_id: string; trade_slug: string; trade_name: string;
  cnic: string | null; experience_years: number | null; bio: string | null;
  base_lat: number; base_lng: number; base_area_name: string; work_radius_km: 1|3|5;
  is_online: boolean; thumbs_up: number; thumbs_down: number; jobs_completed: number;
  pct_positive: number | null; // null when no ratings
};

type WorkerPublic = {
  id: string; name: string | null; trade_slug: string; trade_name: string;
  thumbs_up: number; thumbs_down: number; pct_positive: number | null;
  jobs_completed: number; experience_years: number | null;
};

type Offer = {               // customer view
  id: string; request_id: string; worker: WorkerPublic;
  price_pkr: number; eta_minutes: number; voice_url: string | null; note: string | null;
  status: OfferStatus; distance_km: number; best_match_score: number; is_best_match: boolean;
  created_at: string; updated_at: string;
};

type JobRequest = {          // customer view (owner only)
  id: string; status: RequestStatus; trade_slug: string; trade_name: string;
  description: string | null; voice_url: string | null; media_urls: string[];
  lat: number; lng: number; address_text: string; area_name: string;
  search_radius_km: 1|3|5; when_slot: WhenSlot; ai_estimate: Estimate | null;
  ai_intake: AiIntake | null;      // docs/AI_INTAKE.md; null for manual requests
  offers: Offer[];                 // active+accepted offers, sorted by best_match_score desc
  accepted_offer: Offer | null;
  accepted_worker_phone: string | null;   // only once accepted
  start_code: string | null;              // only once accepted, only to the customer
  rating: { is_positive: boolean; tags: string[]; comment: string | null } | null;
  created_at: string; accepted_at: string | null; started_at: string | null; completed_at: string | null;
};

type RequestSummary = {      // GET /requests/mine
  id: string; status: RequestStatus; trade_slug: string; trade_name: string;
  area_name: string; description: string | null; offer_count: number;
  accepted_price_pkr: number | null; worker_name: string | null; created_at: string;
};

type MyOffer = { id: string; price_pkr: number; eta_minutes: number; note: string | null; voice_url: string | null; status: OfferStatus };

type FeedItem = {            // worker view BEFORE accept — never lat/lng/address_text
  id: string; status: RequestStatus; trade_slug: string; trade_name: string;
  description: string | null; voice_url: string | null; media_urls: string[];
  area_name: string; distance_km: number; when_slot: WhenSlot;
  ai_estimate: Estimate | null; ai_intake: AiIntake | null; created_at: string; my_offer: MyOffer | null;
};

type WorkerJob = {           // worker view AFTER accept (their own jobs only)
  id: string; status: RequestStatus; trade_slug: string; trade_name: string;
  description: string | null; voice_url: string | null;
  lat: number; lng: number; address_text: string; area_name: string;
  customer_first_name: string | null; customer_phone: string;
  price_pkr: number; eta_minutes: number;
  accepted_at: string | null; started_at: string | null; completed_at: string | null;
  rating: { is_positive: boolean; tags: string[] } | null;
};
```

### Endpoints (all under `/api/v1`)
| method & path | body / query | response |
|---|---|---|
| GET `/health` | | `{status:"ok"}` |
| GET `/trades` | | `Trade[]` |
| POST `/auth/otp/request` | `{phone}` | `{sent:true, expires_in:300}` |
| POST `/auth/otp/verify` | `{phone, code}` | `{access_token, refresh_token, user: User, roles: Role[]}` |
| POST `/auth/refresh` | `{refresh_token}` | `{access_token, refresh_token}` (rotates) |
| POST `/auth/logout` | `{refresh_token}` | `204` |
| GET `/me` | | `{user: User, roles: Role[], worker_profile: WorkerProfile \| null}` |
| PATCH `/me` | `{name}` | `User` |
| POST `/me/push-token` | `{role, expo_push_token}` | `204` |
| POST `/worker/profile` | `{trade_slug, name?, cnic?, experience_years?, bio?, base_lat, base_lng, base_area_name, work_radius_km}` | `WorkerProfile` (also sets `users.name` if `name` given) |
| PATCH `/worker/status` | `{is_online, lat?, lng?}` | `WorkerProfile` |
| POST `/worker/location` | `{lat, lng}` | `204` |
| POST `/uploads/presign` | `{kind:'voice'\|'image'\|'video', content_type}` | `{key, upload_url, expires_in}` |
| POST `/estimates` | `{trade_hint?, text?, voice_key?, media_keys:[]}` | `Estimate` |
| GET `/requests/preview-count` | `?trade_slug&lat&lng` | `{counts:{"1":n,"3":n,"5":n}, workers:[{lat,lng}]}` |
| POST `/requests` | `{trade_slug, description?, voice_key?, media_keys:[], lat, lng, address_text, area_name, search_radius_km, when_slot, ai_estimate?, ai_intake?}` | `JobRequest` (201) + `dispatched_count` field |
| GET `/requests/mine` | `?cursor&limit` | `Page<RequestSummary>` |
| GET `/requests/:id` | | `JobRequest` |
| POST `/requests/:id/cancel` | | `JobRequest` |
| POST `/requests/:id/accept` | `{offer_id}` | `JobRequest` |
| GET `/requests/:id/worker-location` | | `{lat, lng, updated_at} \| null` |
| POST `/requests/:id/rating` | `{is_positive, tags:[], comment?}` | `JobRequest` |
| GET `/worker/feed` | `?cursor&limit` | `Page<FeedItem>` |
| POST `/worker/requests/:id/skip` | | `204` |
| POST `/worker/requests/:id/offers` | `{price_pkr, eta_minutes, voice_key?, note?}` | `MyOffer` (201) |
| PUT `/worker/offers/:id` | same body | `MyOffer` |
| DELETE `/worker/offers/:id` | | `204` |
| GET `/worker/jobs` | `?cursor&limit` | `Page<WorkerJob> & {month_earnings_pkr, month_jobs, pct_positive}` |
| GET `/worker/jobs/:id` | | `WorkerJob` |
| POST `/worker/jobs/:id/start` | `{start_code}` | `WorkerJob` (wrong code → 422 `INVALID_START_CODE` with `attempts_left`; locked → 423 `LOCKED`) |
| POST `/worker/jobs/:id/complete` | | `WorkerJob` |
| POST `/worker/jobs/:id/cancel` | | `WorkerJob` |
| GET `/workers/:id` | | `WorkerPublic` |
| POST `/ai/intake`, `/ai/price-tier`, `/ai/confirm` | see `docs/AI_INTAKE.md` | see `docs/AI_INTAKE.md` |
| GET `/docs` | | Swagger UI (OpenAPI JSON at `/api-docs/openapi.json`, root, not under `/api/v1`) |
| WS `/ws?token=<access>` | | events below |

### WebSocket events `{type, data}`
| type | data |
|---|---|
| `request.new` | `FeedItem` |
| `request.cancelled` | `{request_id}` |
| `offer.new` / `offer.updated` | `Offer` |
| `offer.withdrawn` | `{request_id, offer_id}` |
| `offer.accepted` | `WorkerJob` |
| `offer.closed` | `{request_id, offer_id}` |
| `request.status` | `{request_id, status}` |
| `worker.location` | `{request_id, lat, lng, updated_at}` |

Client may send `{"type":"ping"}`; server replies `{"type":"pong"}`. Server pings every 30 s.
