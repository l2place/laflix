# Android WebView assets

The built LAFLIX frontend is copied into this folder (`assets/www/`) at build time. Only this README and `.gitkeep` are tracked; the copied build output is not.

The Activity loads:

```
https://appassets.androidplatform.net/assets/www/index.html?tv=1
```

via `WebViewAssetLoader` (`AssetsPathHandler("/assets/")`), so `assets/www/index.html` is served with an `https` origin and the page runs in TV mode (`?tv=1`).

## Build and copy

```bash
# from the repository root
npm --prefix frontend run build -- --base ./
```

`--base ./` is required: the Vite build must emit relative asset URLs (`./assets/...`) because the page is hosted under `/assets/www/`, not at the origin root.

Copy the output here:

```bash
# bash
rm -rf apps/android/app/src/main/assets/www/*
cp -r frontend/dist/. apps/android/app/src/main/assets/www/
```

```powershell
# PowerShell
Get-ChildItem apps\android\app\src\main\assets\www -Exclude README.md,.gitkeep | Remove-Item -Recurse -Force
Copy-Item frontend\dist\* apps\android\app\src\main\assets\www -Recurse -Force
```

`.gitignore` ignores build output in the Android tree but not `dist/` copied here; avoid committing the copied bundle unless you intend to. The Gradle build does not copy the frontend automatically (no custom Gradle task is wired in the scaffold).

## Bootstrap

At runtime the frontend calls `window.LaflixAndroid.getBootstrap()` (implemented by `LaflixAndroidBridge.kt`). That calls `LaflixCoreNative.nativeStart(filesDir, 0)` through JNI, which does not exist yet — the bridge returns `null` and `getLastError()` explains that `liblaflix_core.so` is not packaged. The UI shows that error honestly. See `docs/ANDROID_TV.md`.
