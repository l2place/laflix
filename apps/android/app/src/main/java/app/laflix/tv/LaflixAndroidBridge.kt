package app.laflix.tv

import android.webkit.JavascriptInterface
import java.io.File

/**
 * JavaScript interface exposed to the WebView as `window.LaflixAndroid`.
 *
 * The frontend's bootstrap resolver (frontend/src/lib/api.ts) calls
 * `getBootstrap()`. It expects a JSON string `{"baseUrl","token"}` or `null`;
 * when `null` it calls `getLastError()` and shows that message.
 *
 * This class only starts/stops the native core through [LaflixCoreNative]. If
 * the native library is missing (the current state of this scaffold) it returns
 * null with a clear error instead of pretending the backend is running.
 */
class LaflixAndroidBridge(private val filesDir: File) {
    private val lock = Any()
    private var started = false
    private var cachedBootstrap: String? = null

    @Volatile
    private var lastError: String = ""

    @JavascriptInterface
    fun getBootstrap(): String? {
        synchronized(lock) {
            cachedBootstrap?.let { return it }

            if (!LaflixCoreNative.isLoaded()) {
                lastError = LaflixCoreNative.loadError()
                    ?: "The native LAFLIX core library is not available in this build."
                return null
            }

            return try {
                if (!filesDir.exists()) {
                    filesDir.mkdirs()
                }
                val bootstrap = LaflixCoreNative.nativeStart(filesDir.absolutePath, 0)
                if (bootstrap.isNullOrBlank()) {
                    lastError = "The native LAFLIX core did not return bootstrap information. " +
                        "See docs/ANDROID_TV.md for the JNI contract."
                    null
                } else {
                    started = true
                    cachedBootstrap = bootstrap
                    lastError = ""
                    bootstrap
                }
            } catch (error: Throwable) {
                started = false
                cachedBootstrap = null
                lastError = "The native LAFLIX core failed to start: " +
                    (error.message ?: error.javaClass.simpleName)
                null
            }
        }
    }

    @JavascriptInterface
    fun getLastError(): String {
        synchronized(lock) {
            return lastError
        }
    }

    /** Stops the native core if this bridge started it. Safe to call repeatedly. */
    fun stop() {
        synchronized(lock) {
            if (started && LaflixCoreNative.isLoaded()) {
                try {
                    LaflixCoreNative.nativeStop()
                } catch (_: Throwable) {
                    // Teardown is best-effort; the process is going away.
                }
            }
            started = false
            cachedBootstrap = null
        }
    }
}
