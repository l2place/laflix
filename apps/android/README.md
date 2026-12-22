# LAFLIX for Android TV — source scaffold

> **Status: source scaffold — NOT compiled and NOT tested.** There is no Android SDK / Gradle toolchain in the environment where this was written. Nothing here has been built, installed on a device or verified on an emulator. Do not distribute it as a working app.

The **TV frontend itself is implemented and working** in `frontend/` (10-foot layout, D-pad spatial navigation, focus handling, `?tv=1`, TV user-agent detection). This folder only contains the native Android shell that will load it and, eventually, host the Rust core.

Full design notes, the JNI contract and the security considerations live in [`docs/ANDROID_TV.md`](../../docs/ANDROID_TV.md).

## What is here

```
apps/android/
├── settings.gradle.kts          rootProject "laflix-tv", include(":app")
├── build.gradle.kts             AGP 8.7.3, Kotlin Android 2.0.21 (apply false)
├── gradle.properties            AndroidX, Kotlin style, JVM heap
└── app/
    ├── build.gradle.kts         namespace/appId app.laflix.tv, compileSdk 35, minSdk 24, targetSdk 35, version 0.1.0
    └── src/main/
        ├── AndroidManifest.xml  INTERNET, leanback (required=false), touchscreen (required=false), banner,
        │                        LAUNCHER + LEANBACK_LAUNCHER, cleartext only via network security config
        ├── assets/www/          place the built frontend here (README + .gitkeep tracked)
        ├── java/app/laflix/tv/
        │   ├── MainActivity.kt          immersive WebView + WebViewAssetLoader + D-pad/media/back keys
        │   ├── LaflixAndroidBridge.kt   window.LaflixAndroid.getBootstrap() / getLastError()
        │   ├── LaflixCoreNative.kt      JNI declaration for liblaflix_core.so (not implemented yet)
        │   └── TvKeyForwarding.kt       synthetic keydown event helpers
        └── res/
            ├── drawable/tv_banner.xml          320x180 vector banner (dark + red LAFLIX tile)
            ├── values/{colors,strings,themes}.xml
            └── xml/network_security_config.xml cleartext only for 127.0.0.1 / localhost
```

Dependencies are intentionally minimal: `androidx.core:core-ktx:1.13.1` (immersive insets) and `androidx.webkit:webkit:1.11.0` (`WebViewAssetLoader`). No Compose, no Media3, no network library.

## How it works (when it eventually builds)

1. `MainActivity` goes edge-to-edge, hides the system bars, keeps the screen on, and creates a `WebView`.
2. `WebViewAssetLoader` serves `assets/` at `https://appassets.androidplatform.net/assets/…`, so `assets/www/index.html` loads from an HTTPS origin. This is why the frontend must be built with `--base ./`.
3. The Activity loads `https://appassets.androidplatform.net/assets/www/index.html?tv=1` and attaches `LaflixAndroidBridge` as the `LaflixAndroid` JavaScript interface.
4. `MainActivity.dispatchKeyEvent` forwards Back as an `Escape` keydown (the SPA closes modals or runs `history.back()` instead of the Activity finishing) and media play/pause keys as Space / `k`. D-pad arrows and Enter pass through to the WebView, where `useSpatialNavigation()` moves DOM focus.
5. The frontend's `resolveBootstrap()` calls `window.LaflixAndroid.getBootstrap()`. The bridge tries `LaflixCoreNative.nativeStart(filesDir, 0)` and expects the JSON string `{"baseUrl":"http://127.0.0.1:<port>","token":"..."}`. Today the library is absent: `System.loadLibrary("laflix_core")` fails, `getBootstrap()` returns `null`, `getLastError()` explains why, and the UI shows that error.

## Building (requires Android SDK)

Requirements: JDK 17, Android SDK Platform 35 and Build-Tools, Gradle 8.9+ (or Android Studio Ladybug+). There is **no Gradle wrapper** in this scaffold — generate one with `gradle wrapper --gradle-version 8.9` or open `apps/android` in Android Studio.

```bash
# 1. Build the frontend with relative asset base
npm --prefix frontend run build -- --base ./

# 2. Copy it into the WebView assets (bash)
rm -rf apps/android/app/src/main/assets/www/*
cp -r frontend/dist/. apps/android/app/src/main/assets/www/
```

```powershell
# PowerShell equivalent
Get-ChildItem apps\android\app\src\main\assets\www -Exclude README.md,.gitkeep -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
Copy-Item frontend\dist\* apps\android\app\src\main\assets\www -Recurse -Force
```

```bash
# 3. Build the debug APK
cd apps/android
gradle assembleDebug
# or: ./gradlew assembleDebug
# APK: app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

No signing config is provided for release builds.

## What must exist before this is a real app

- **Native Rust core JNI library**: a `cdylib` (`liblaflix_core.so`) for Android ABIs implementing `LaflixCoreNative.nativeStart/nativeStop` (see `docs/ANDROID_TV.md`). Nothing of the sort exists yet.
- **Playback**: the backend currently spawns an external mpv process, which Android does not have. Playback needs either an embedded libmpv or a Media3/ExoPlayer path (plus a direct-stream mode in the API).
- **Real build/test pass** on Android Studio + an Android TV emulator/device, including R8/ProGuard rules for the JS bridge if minification is enabled later.

Treat everything in this folder as a starting point for that work, not as a finished feature.
