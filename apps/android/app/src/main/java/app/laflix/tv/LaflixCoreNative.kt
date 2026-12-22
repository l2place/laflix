package app.laflix.tv

/**
 * JNI bridge to the (future) native Rust core library `liblaflix_core.so`.
 *
 * NOT IMPLEMENTED YET: the Rust side of this contract does not exist, and the
 * `.so` is not packaged in this scaffold. Loading fails cleanly and
 * [loadError] explains why; [LaflixAndroidBridge] surfaces that message to the
 * frontend through `window.LaflixAndroid.getBootstrap()` / `getLastError()`.
 *
 * Contract for the native side (see docs/ANDROID_TV.md):
 *   nativeStart(dataDir, port) -> JSON string
 *       {"baseUrl":"http://127.0.0.1:<port>","token":"<64 hex chars>"}
 *     `port` 0 lets the core pick an ephemeral loopback port. Expected to be
 *     idempotent while the core is running. Throws / returns null on failure.
 *   nativeStop() -> stops the player and torrents, drops the Tokio runtime.
 */
object LaflixCoreNative {
    private const val LIBRARY_NAME = "laflix_core"

    @Volatile
    private var loaded = false

    @Volatile
    private var loadError: String? = null

    init {
        try {
            System.loadLibrary(LIBRARY_NAME)
            loaded = true
        } catch (error: UnsatisfiedLinkError) {
            loaded = false
            loadError = "lib$LIBRARY_NAME.so is not packaged in this build. The native Rust " +
                "core has not been built for Android yet; see docs/ANDROID_TV.md. " +
                "(${error.message ?: "UnsatisfiedLinkError"})"
        } catch (error: Throwable) {
            loaded = false
            loadError = "Could not load lib$LIBRARY_NAME.so: " +
                (error.message ?: error.javaClass.simpleName)
        }
    }

    fun isLoaded(): Boolean = loaded

    fun loadError(): String? = loadError

    @JvmStatic
    external fun nativeStart(dataDir: String, port: Int): String?

    @JvmStatic
    external fun nativeStop()
}
