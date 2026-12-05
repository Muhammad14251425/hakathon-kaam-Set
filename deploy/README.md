# Production deploy

Live at **https://api.ustaag.phyntech.com** (host: SSH alias `cloud-contabo`, Ubuntu 24.04, shared with other apps).

```bash
deploy/deploy.sh            # from the repo root, in Git Bash
```

- Builds `kaarigar-backend:<git sha>` locally from the **committed HEAD** (uncommitted work is never shipped), for linux/amd64,
  and streams it to the host with `docker save | ssh docker load`. The host has no BuildKit, so it doesn't build there.
- Stack lives in `/opt/kaarigar` (`docker-compose.yml` = `deploy/docker-compose.prod.yml`). Postgres, Redis and MinIO publish no
  ports; the API is on `127.0.0.1:8280` and MinIO S3 on `127.0.0.1:9280`, both only reachable through Caddy.
- Secrets are in `/opt/kaarigar/.env`, generated with `openssl rand` on first deploy. It is never committed and is kept on later deploys.
- TLS and routing: the host's Caddy (`/etc/caddy/Caddyfile`, block from `deploy/Caddyfile.kaarigar`). `/kaarigar-media/*` goes to
  MinIO, so presigned upload/download URLs work on the public domain; everything else goes to the API (including the WebSocket).
- Migrations run automatically when the backend starts.

Useful on the host:
```bash
cd /opt/kaarigar
docker compose ps
docker compose logs -f backend
docker compose run --rm backend seed     # load demo trades/workers/customer
```

**Warning:** `DEV_OTP=true` (no SMS provider in MVP1), so the code `123456` logs anyone in as any number.
Set `DEV_OTP=false` in `/opt/kaarigar/.env` once a real `SmsSender` exists, then `docker compose up -d`.
