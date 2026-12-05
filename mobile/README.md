# Kaarigar mobile app

Expo SDK 58 · expo-router · NativeWind 4 (Tailwind 3.4) · TanStack Query · zustand · i18next.

## Run it

1. Start the backend from the repo root (`docker compose up`; see the root README). The API must be on port 8080.
2. Install and build:
   ```bash
   cd mobile
   npm install
   npx expo run:android      # development build; needed because of react-native-maps
   ```
   After the first build, `npx expo start` is enough for JS changes.
3. Sign in with any Pakistani mobile number (`03XXXXXXXXX`). In dev (`DEV_OTP=true`) the code `123456` always works.

### Reaching the API from a phone
With no configuration, the app calls `http://<the PC running Metro>:8080/api/v1`, so a phone on the same Wi-Fi
works. To point it somewhere else, copy `.env.example` to `.env` and set `EXPO_PUBLIC_API_URL`.
Uploads go straight to MinIO with presigned URLs, so the backend's `S3_PUBLIC_ENDPOINT` must also be reachable from the phone.

### Two-device test (customer + worker)
Use two phones or an emulator + a phone, signed in with different numbers. On the worker, finish onboarding inside
the customer's radius and switch **Online**. Send a request from the customer: it appears live on the worker, and offers
appear live on the customer.

### Maps on Android
Google Maps needs an API key in a real build: add `android.config.googleMaps.apiKey` to `app.json`.

## Checks
```bash
npm run typecheck   # tsc --noEmit
npm run lint        # expo lint (ESLint)
npm run format      # prettier
npx expo-doctor
```

## Layout
```
app/                    routes (expo-router)
  (auth)/               phone → otp → choose-role
  customer/(tabs)/      home, jobs, account
  customer/             new-request, finding, job/[id], rate/[id]
  worker/(tabs)/        requests, jobs, account
  worker/               onboarding, job/[id]
src/
  api/                  types.ts (matches docs/PLAN.md), client.ts (fetch + token refresh), hooks.ts, upload.ts
  components/           UI kit (ui.tsx), voice recorder/player, map, cards, offer sheet, states
  realtime/             WebSocket client with backoff + query-cache bridge
  store/                auth session (zustand + expo-secure-store)
  lib/                  formatting, location, push, presence heartbeat, network
  locales/              en.json + i18n setup (add ur.json for Urdu, with RTL)
  theme/                colour tokens for places that can't use classNames
```
`customer/` and `worker/` are plain folders, not route groups, because both apps have `jobs`, `account` and
`job/[id]` screens and would otherwise share the same URLs.
