# KAAMSET Android app (APK)

**[⬇ kaamset-android-arm64.apk](https://github.com/Muhammad14251425/hakathon-kaam-Set/raw/main/apk/kaamset-android-arm64.apk)**: version 1.0.0-preview.2, 18 MB, Android 64-bit phones (arm64-v8a).

Install: download it on your Android phone, open it, and allow installs from your browser when asked
(Play Protect may warn because it isn't from the Play Store; tap "Install anyway").

- Connects to the live API at https://api.ustaag.phyntech.com
- Sign in with your mobile number; the code arrives on WhatsApp

Known limits in this build: maps show a placeholder until a Google Maps key is added, and push
notifications need Firebase setup (live updates work while the app is open).

This file is always the latest build. Every version is also on the
[Releases page](https://github.com/Muhammad14251425/hakathon-kaam-Set/releases), with release notes.
Built with EAS (`eas build -p android --profile preview` in `mobile/`).
