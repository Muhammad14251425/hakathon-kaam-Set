# KAAMSET Android app (APK)

**[kaamset-1.0.0-preview-arm64.apk](kaamset-1.0.0-preview-arm64.apk)**: 18 MB, Android 64-bit phones (arm64-v8a).

Install: download it on your Android phone, open it, and allow installs from your browser when asked
(Play Protect may warn because it isn't from the Play Store; tap "Install anyway").

- Connects to the live API at https://api.ustaag.phyntech.com
- Sign in with your mobile number; the code arrives on WhatsApp

Known limits in this build: maps show a placeholder until a Google Maps key is added, and push
notifications need Firebase setup (live updates work while the app is open).

Built with EAS (`eas build -p android --profile preview` in `mobile/`). Also attached to the
[GitHub release](https://github.com/Muhammad14251425/hakathon-kaam-Set/releases/latest).
