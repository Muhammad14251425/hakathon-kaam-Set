# Kaarigar API (MVP1)

Base URL: `http://<host>:8080/api/v1`. JSON everywhere, snake_case. Interactive docs: **`/docs`** (Swagger UI),
raw spec: `/api-docs/openapi.json`. The canonical type definitions are in [`PLAN.md`](PLAN.md#api-contract-json-snake_case);
this page explains behaviour.

## Conventions

- **Auth**: every route except `/health`, `/trades` and `/auth/*` needs `Authorization: Bearer <access_token>`.
  Access tokens live 15 min; refresh with `POST /auth/refresh` (refresh tokens live 30 days and rotate on every use).
- **Errors**: `{"error": {"code": "INVALID_STATE", "message": "..."}}`.

  | code | HTTP | when |
  |---|---|---|
  | `VALIDATION` | 422 | bad body / query / cursor |
  | `INVALID_PHONE` | 422 | not a Pakistani mobile (`03XXXXXXXXX` / `+923XXXXXXXXX`) |
  | `INVALID_START_CODE` | 422 | wrong start code; `error.attempts_left` included |
  | `RATE_LIMITED` | 429 | more than 3 OTP requests in 10 min for a phone |
  | `INVALID_OTP` | 401 | wrong / expired code, or 5 wrong tries |
  | `UNAUTHORIZED` | 401 | missing / invalid / expired token |
  | `FORBIDDEN` | 403 | worker route without a worker profile |
  | `NOT_FOUND` | 404 | missing, or not yours (owner-only resources answer 404, not 403) |
  | `INVALID_STATE` | 409 | status change not allowed (see state machine) |
  | `CONFLICT` | 409 | duplicate offer; accepted worker already busy |
  | `LOCKED` | 423 | start code locked for 10 min after 5 wrong tries |
  | `OTP_SEND_FAILED` | 502 | the OTP could not be delivered (WhatsApp); retry |
  | `INTERNAL` | 500 | bug; details only in server logs |
- **Pagination** (all lists): `?cursor=<opaque>&limit=<1..50, default 20>` → `{"items": [...], "next_cursor": "..." | null}`.
- **Media**: upload with a presigned PUT; responses only ever carry presigned GET URLs (`voice_url`, `media_urls`), valid 15 min.
- **Distances** are rounded to 0.1 km. **Money** is integer PKR.

## Auth flow

```
POST /auth/otp/request {phone}            -> {sent: true, expires_in: 300}
POST /auth/otp/verify  {phone, code}      -> {access_token, refresh_token, user, roles}
POST /auth/refresh     {refresh_token}    -> {access_token, refresh_token}
POST /auth/logout      {refresh_token}    -> 204
```
Codes are delivered by `OTP_SENDER`: `log` (server log only) or `whatsapp` (Evolution API). If delivery fails the
request returns 502 `OTP_SEND_FAILED` and does not use up the rate limit. With `DEV_OTP=true` the code is also logged and
`123456` always works. `roles` is `["customer"]` or
`["customer","worker"]` (after `POST /worker/profile`).

## Uploads

```
POST /uploads/presign {kind: "voice"|"image"|"video", content_type} -> {key, upload_url, expires_in}
PUT  <upload_url>  (body = file, header Content-Type = the same content_type)
```
Allowed types: voice `audio/m4a|x-m4a|mp4|aac|mpeg|webm|ogg|wav|3gpp`; image `image/jpeg|png|webp|heic`;
video `video/mp4|quicktime|webm|3gpp`. Pass `key` back as `voice_key` / `media_keys` (max 5). Only your own keys are accepted.

## Customer flow

1. `POST /estimates {trade_hint?, text?, voice_key?, media_keys}` → `Estimate` (mocked; default trade `ac`).
2. `GET /requests/preview-count?trade_slug=ac&lat=..&lng=..` → `{counts: {"1": n, "3": n, "5": n}, workers: [{lat, lng}]}`
   (worker positions rounded to ~100 m).
3. `POST /requests {...}` → `201 JobRequest` + `dispatched_count`. Needs at least one of voice / media / description.
4. Watch `offer.new` / `offer.updated` / `offer.withdrawn` on the WebSocket, or poll `GET /requests/:id`
   (offers sorted by `best_match_score` desc, one `is_best_match: true`).
5. `POST /requests/:id/accept {offer_id}` → `JobRequest` with `start_code` (show it large) and `accepted_worker_phone`.
6. `GET /requests/:id/worker-location` (or `worker.location` events) while the worker is on the way.
7. After `request.status` = `completed`: `POST /requests/:id/rating {is_positive, tags, comment?}`.
   Tags: up → `on_time, fair_price, clean_work, polite, fixed_first_time`; down → `late, overcharged, messy, rude, not_fixed`.

`POST /requests/:id/cancel` works while `open`, `receiving_offers` or `accepted`.

## Worker flow

1. `POST /worker/profile {trade_slug, name?, cnic?, experience_years?, bio?, base_lat, base_lng, base_area_name, work_radius_km}`.
2. `PATCH /worker/status {is_online: true, lat?, lng?}`, then `POST /worker/location {lat, lng}` every 30–60 s
   (every 15 s while a job is accepted). Workers unseen for 10 min are set offline.
3. `GET /worker/feed` / `request.new` events: **privacy-filtered** `FeedItem` (area name + distance only;
   never coordinates or address).
4. `POST /worker/requests/:id/offers {price_pkr 100..500000, eta_minutes 5..2880, voice_key?, note?}` → `201 MyOffer`;
   `PUT /worker/offers/:id` to edit, `DELETE` to withdraw (both only until accepted). `POST /worker/requests/:id/skip` hides it.
5. On `offer.accepted` (a `WorkerJob` with exact address, `lat/lng`, customer first name and phone):
   `POST /worker/jobs/:id/start {start_code}` → `in_progress`, then `POST /worker/jobs/:id/complete`.
   `POST /worker/jobs/:id/cancel` while `accepted`.
6. `GET /worker/jobs` → `Page<WorkerJob>` plus `month_earnings_pkr`, `month_jobs`, `pct_positive`.

`GET /workers/:id` → public profile (`WorkerPublic`).

## Request state machine

```
open ──first offer──▶ receiving_offers ──accept──▶ accepted ──start code──▶ in_progress ──done──▶ completed ──rate──▶ rated
 │  ▲ (no offers 2 min:                │                 │
 │  └─ radius 1→3→5)                   │                 └──customer/worker cancel──▶ cancelled
 ├──────────── customer cancel ────────┴──▶ cancelled
 └──────────── expiry (10 min w/o offers, 30 min max) ──▶ expired
```
Every other change → `409 INVALID_STATE`. Changes are made in a transaction with `SELECT … FOR UPDATE`.

**Best match**: `score = pct_positive − price / (median_ai_price / 23) − eta_minutes / 2`; unrated workers count as 80 %;
`median_ai_price` = middle of the request's AI price range.

## AI problem intake

`POST /ai/intake` (chat turn: text, photo keys, voice key → a clarifying question or a problem + price tier),
`POST /ai/price-tier {complexity_level}`, `POST /ai/confirm {problem, customer_action, edited_text, customer_note}`.
Contract and behaviour: [`AI_INTAKE.md`](AI_INTAKE.md). Send the confirmed `{problem, price_tier}` as `ai_intake` in
`POST /requests` with `trade_slug = problem.category`; it comes back on `JobRequest` and `FeedItem`.
Bad or oversized files → 400 `VALIDATION`. 60 AI calls per user per hour.

## Realtime

`GET /api/v1/ws?token=<access_token>` (WebSocket). Server → client: `{"type": "...", "data": {...}}`.

| type | to | data |
|---|---|---|
| `request.new` | worker | `FeedItem` |
| `request.cancelled` | notified workers | `{request_id}` |
| `offer.new`, `offer.updated` | customer | `Offer` |
| `offer.withdrawn` | customer | `{request_id, offer_id}` |
| `offer.accepted` | chosen worker | `WorkerJob` |
| `offer.closed` | other workers with offers | `{request_id, offer_id}` |
| `request.status` | customer + involved workers | `{request_id, status}` |
| `worker.location` | customer | `{request_id, lat, lng, updated_at}` |

Client may send `{"type":"ping"}` → `{"type":"pong"}`; the server sends a WebSocket ping every 30 s.
Events are best effort: after reconnecting, re-fetch. Fan-out uses Redis pub/sub channels `user:{id}`, so any number
of API instances can serve sockets.

Push notifications (Expo) mirror `request.new`, `offer.new` (first 3, then grouped), `offer.accepted`, and
`request.status` → `in_progress` / `completed`. Register tokens with `POST /me/push-token {role, expo_push_token}`.
