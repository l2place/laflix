# Android TV

## Status (honest)

| Piece | Status |
| --- | --- |
| TV frontend in `frontend/` (10-foot layout, D-pad spatial navigation, focus handling, `?tv=1`, TV user-agent detection, TV appearance setting) | **Implemented** and exercised in the desktop/browser UI. |
| Android TV wrapper under `apps/android/` (Gradle project, manifest, Kotlin `MainActivity`, `WebViewAssetLoader`, `LaflixAndroid` bridge) | **Source scaffold only.** Written to be plausible and careful, but **not compiled and not tested** — this environment has no Android SDK, no Gradle plugin cache and no emulator/device. |
| Native Rust core embedding via JNI (`liblaflix_core.so`) | **Not implemented.** The Kotlin side declares the JNI contract (`LaflixCoreNative`), but there is no JNI crate, no cross-compiled cdylib and no shared Rust API entry point for Android yet. |
| Playback on Android | **Not implemented.** The desktop player drives an external mpv binary, which does not exist on Android TV. A future Android build needs either an embedded libmpv or a Media3/ExoPlayer surface; the WebView overlay approach and the backend's mpv controller are desktop-only today. |

The frontend already knows how to talk to an Android bridge (see `frontend/src/lib/api.ts`): if `window.LaflixAndroid.getBootstrap()` returns a JSON string `{"baseUrl": "...", "token": "..."}` it uses it; if it returns `null` it throws an API error with `getLastError()` and code `android_core_unavailable` (HTTP 503). Until the JNI library exists, that is the expected result on a real device.

## How TV mode works in the frontend

Source: `frontend/src/stores/uiStore.ts`, `frontend/src/hooks/useSpatialNavigation.ts`, `frontend/src/components/layout/AppShell.tsx`.

- **Resolution** (`resolveTvMode` / `detectTvEnvironment`):
  1. Query parameter `?tv=1` forces TV mode on; `?tv=0` forces it off.
  2. Otherwise `appearance.tvMode` setting: `on`, `off` or `auto` (default).
  3. `auto` checks the user agent for `Android TV`, `GoogleTV`, `Google TV`, `BRAVIA`, `AFT…` (Fire TV), `SmartTV`, `Smart-TV`, `HbbTV`, `NetCast`, `Tizen`, `webOS`.
- **Spatial navigation** when TV mode is active:
  - `ArrowUp/Down/Left/Right` move focus geometrically to the best visible focusable (`a[href]`, enabled `button`, enabled `input`, `select`, `textarea`, `[tabindex]:not([tabindex="-1"])`, `[data-focusable="true"]`) using the scoring in `pickNext`.
  - `Enter` / `Space` activate the focused control natively.
  - `Escape` / `GoBack` / `BrowserBack`: if a modal is open the modal handles it; inside a text field focus is blurred; otherwise `window.history.back()`.
  - Focus is trapped inside an open modal (`data-modal-open="true"`) and never jumps into a modal from outside.
  - The focused element gets `data-focus-active="true"`; horizontal rows center the focused card, vertical navigation scrolls the page when the target is near the edges.
- **Player page** (`/player`) is full-screen and outside `AppShell` (it installs its own key listener): Space or `k` toggles play/pause, Left/Right seek by 10 s (Shift+Arrow = 30 s), Up/Down volume ±5, `m` mute, `f` fullscreen, `s` toggles the stats overlay, `Escape` closes an open menu or leaves the player. The Android shell forwards hardware media keys as Space/`k` and Back as Escape.

The Android Activity loads the app with `?tv=1` so TV mode is always on for the native wrapper.

## The `apps/android/` scaffold

```
apps/android/
├── README.md
├── settings.gradle.kts          rootProject "laflix-tv", include(":app")
├── build.gradle.kts             AGP 8.7.3 + Kotlin Android 2.0.21 (apply false)
├── gradle.properties            AndroidX, Kotlin code style, JVM args
└── app/
    ├── build.gradle.kts         namespace/appId app.laflix.tv, compileSdk 35, minSdk 24, targetSdk 35
    └── src/main/
        ├── AndroidManifest.xml  TV launcher + leanback, INTERNET, banner, cleartext config
        ├── assets/www/          built frontend goes here (README + .gitkeep tracked)
        ├── java/app/laflix/tv/
        │   ├── MainActivity.kt
        │   ├── LaflixAndroidBridge.kt
        │   ├── LaflixCoreNative.kt
        │   └── TvKeyForwarding.kt
        └── res/
            ├── drawable/tv_banner.xml
            ├── values/strings.xml
            ├── values/themes.xml
            └── xml/network_security_config.xml
```

### Dependencies

Only two AndroidX libraries are declared:

- `androidx.core:core-ktx:1.13.1` — `WindowCompat` / `WindowInsetsControllerCompat` for immersive full-screen.
- `androidx.webkit:webkit:1.11.0` — `WebViewAssetLoader` so the built frontend is served from a real HTTPS origin.

No Media3/ExoPlayer, no Compose, no Kotlin coroutines dependency, no network library.

### Manifest highlights

- `INTERNET` permission (loopback API + remote add-ons).
- `android.software.leanback` (`required="false"`) and `android.hardware.touchscreen` (`required="false"`), so the app installs on TVs and phones/tablets.
- `android:banner="@drawable/tv_banner"` (a simple 320×180 vector: dark background, red LAFLIX tile, no text).
- `android:usesCleartextTraffic="true"` plus `android:networkSecurityConfig="@xml/network_security_config"`, which permits cleartext **only** for `127.0.0.1` and `localhost` (other hosts are HTTPS-only). Needed because the embedded Rust API speaks `http://127.0.0.1:<port>`.
- `MainActivity`: `LAUNCHER` and `LEANBACK_LAUNCHER` categories, `hardwareAccelerated="true"`, `resizeableActivity="true"`, `allowBackup="false"`, config-change handling so the WebView is not recreated on rotation.
- Theme: `android:Theme.Material.NoActionBar` with `#080808` window background, fullscreen, dark system bars.

### MainActivity

- Immersive full-screen using `WindowInsetsControllerCompat`: `hide(WindowInsetsCompat.Type.systemBars())` with `BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`; keeps the screen on.
- `WebView` setup: JavaScript on, DOM storage on, `mediaPlaybackRequiresUserGesture = false`, dark `#080808` background, file/content access off, no zoom controls.
- `WebViewAssetLoader` with an `AssetsPathHandler` for `/assets/`, intercepted in `WebViewClient.shouldInterceptRequest`, so `https://appassets.androidplatform.net/assets/www/index.html` maps to `assets/www/index.html`.
- Injects the JS interface: `addJavascriptInterface(LaflixAndroidBridge(filesDir), "LaflixAndroid")`.
- Loads `https://appassets.androidplatform.net/assets/www/index.html?tv=1`.
- Key handling in `dispatchKeyEvent`:
  - `KEYCODE_BACK` → evaluates `TvKeyForwarding.backKeyScript()` (dispatches an `Escape` `keydown` so the SPA's spatial navigation runs `history.back()` or closes a modal). The activity consumes the key; it does not finish the activity on Back unless the WebView is gone.
  - `KEYCODE_MEDIA_PLAY_PAUSE` → dispatches Space (`' '`), which toggles play/pause on the Player page.
  - `KEYCODE_MEDIA_PLAY` / `KEYCODE_MEDIA_PAUSE` → dispatches `k`, the other play/pause key the Player page handles.
  - All other keys (D-pad arrows, Enter, DPAD_CENTER…) fall through to the WebView's normal focus/key handling so DOM focus and `useSpatialNavigation` receive them.
- Lifecycle: `onPause`/`onResume` pause/resume the WebView; `onDestroy` destroys the WebView and calls `bridge.stop()` only when `isFinishing` (so a configuration change does not kill a running core).

### `LaflixAndroidBridge` and `LaflixCoreNative`

`LaflixCoreNative` (Kotlin `object`) loads `liblaflix_core.so` in its initializer:

```kotlin
@JvmStatic external fun nativeStart(dataDir: String, port: Int): String?
@JvmStatic external fun nativeStop()
```

Loading is wrapped in `try/catch (UnsatisfiedLinkError)`; on failure it records a clear message (e.g. *"liblaflix_core.so is not packaged in this build — the native Rust core has not been built for Android yet"*) and `isLoaded()` returns `false`.

`LaflixAndroidBridge` (annotated methods exposed to JavaScript as `window.LaflixAndroid`):

| JS method | Behaviour |
| --- | --- |
| `getBootstrap(): string \| null` | Synchronised. If the native library is missing, records `lastError` and returns `null`. Otherwise calls `LaflixCoreNative.nativeStart(filesDir.absolutePath, 0)` (port `0` = let the core choose an ephemeral loopback port) and returns the JSON string `{"baseUrl":"http://127.0.0.1:<port>","token":"<64 hex>"}`. Any exception is caught, stored in `lastError` and `null` is returned. |
| `getLastError(): string` | Returns the most recent error message (empty when the last call succeeded). |

`stop()` calls `nativeStop()` if the core was started by this bridge and is idempotent.

### JNI contract (what the Rust side must eventually provide)

A future `laflix-core-android` (or `laflix-jni`) crate, compiled as a `cdylib` for `aarch64-linux-android` / `armv7-linux-androideabi` / `x86_64-linux-android` and packaged as `liblaflix_core.so` in `jniLibs`:

- `Java_app_laflix_tv_LaflixCoreNative_nativeStart(JNIEnv, JClass, jstring dataDir, jint port) -> jstring`
  - Resolve `AppPaths` rooted at `dataDir` (data + cache under the app's private `filesDir`), generate a token, build the same `laflix_api::AppState` used by `laflix-server` / Tauri, bind `127.0.0.1:port` (0 = ephemeral), start the Axum server on a dedicated Tokio runtime thread, and return `{"baseUrl":"http://127.0.0.1:<port>","token":"..."}` or throw a Java exception / return null with an error retrievable by `getLastError`.
- `Java_app_laflix_tv_LaflixCoreNative_nativeStop(JNIEnv, JClass)` — graceful shutdown: stop player, stop torrents, drop the Tokio runtime, release threads.
- Problems still to solve before this is real:
  - `laflix-player` shells out to an `mpv` executable and `laflix-torrent` spawns sockets; Android has no `/usr/bin/mpv`. Playback needs either a bundled libmpv + a new embedded player path in the Rust core, or a JS/Media3 player driven by streams from the API instead of `PlayerController`.
  - `laflix-api` was written against desktop paths and `mpv`; a mobile profile needs explicit engine capabilities (`mpv_available: false`, torrents maybe disabled or allowed) and a `play` path that returns the resolved URL to the client instead of spawning a process.
  - Android process lifecycle (Doze, background kills), storage permissions for Local Library folders (SAF), and network cleartext policy for user LAN providers.
  - Bundling TLS roots/cross-compilation (`rustls` + `ring`, SQLite bundled) for Android ABIs.

## Building (when you have an Android SDK)

Requirements: JDK 17, Android SDK Platform 35 + Build-Tools, Gradle 8.9+ (or Android Studio Ladybug+ which bundles a compatible Gradle), and the Android SDK command-line tools with `ANDROID_HOME` set. The repo does **not** include a Gradle wrapper (`gradlew`); generate one with `gradle wrapper --gradle-version 8.9` inside `apps/android` or open the folder in Android Studio.

```bash
# 1. Build the frontend with relative asset base (required for asset-loader hosting)
npm --prefix frontend run build -- --base ./

# 2. Copy the built frontend into the Android assets
#    (bash)
rm -rf apps/android/app/src/main/assets/www/*
cp -r frontend/dist/. apps/android/app/src/main/assets/www/
#    (PowerShell)
# Remove-Item apps\android\app\src\main\assets\www\* -Recurse -Force -Exclude README.md,.gitkeep
# Copy-Item frontend\dist\* apps\android\app\src\main\assets\www -Recurse -Force

# 3. Build the debug APK (from apps/android)
gradle assembleDebug
# or: ./gradlew assembleDebug   (if a wrapper exists)
# APK: app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

For release builds you will need a signing config; none is configured. The `--base ./` step is required because `index.html` is loaded from `https://appassets.androidplatform.net/assets/www/index.html` and built asset URLs must be relative (`./assets/...`). Without it the page loads a blank screen (absolute `/assets/...` paths resolve to the asset-loader origin root and miss).

**Expected current behaviour on a device:** the WebView loads the UI in TV mode (`?tv=1`), `resolveBootstrap()` calls `LaflixAndroid.getBootstrap()`, the bridge tries `System.loadLibrary("laflix_core")`, fails (library not packaged), returns `null`, and the UI shows the bootstrap error with the bridge's `getLastError()` text (`native_core` unavailable → `ApiError` code `android_core_unavailable`, 503). That is the honest state of the scaffold; nothing pretends the backend is running.

## Security notes for the scaffold

- `network_security_config.xml` restricts cleartext HTTP to loopback only.
- The WebView loads only local assets from `appassets.androidplatform.net` (no remote origin is loaded into the WebView). External links, if added later, should go through an `Intent` rather than loading in this WebView.
- `LaflixAndroid` exposes only `getBootstrap()` and `getLastError()`; no file or shell bridge methods. The token lives in the WebView's JS memory and the native core's memory, never in a file.
- `allowBackup="false"` prevents Android backup from copying the app's local database/state.
- The token is delivered to any script running in the WebView origin; keep the asset origin free of untrusted remote content (the build copies only the local Vite output).

## What is still required for a real Android TV release

1. Rust core JNI wrapper and Android cross-compilation targets; package `liblaflix_core.so` for each ABI.
2. An Android playback strategy (embedded libmpv or Media3/ExoPlayer with a `direct` mode in the API).
3. TV-specific UX polish beyond the existing spatial navigation (focus restoration on modal close, long-press menu, overscan-safe margins) verified on a real device/emulator.
4. Release signing, ProGuard/R8 rules for the WebView bridge, and a Gradle wrapper.
5. Testing on Android TV 11+ (minSdk 24 / Android 7.0 is the floor for WebViewAssetLoader and modern WebView features).
