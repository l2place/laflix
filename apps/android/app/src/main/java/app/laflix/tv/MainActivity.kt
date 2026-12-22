package app.laflix.tv

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Color
import android.os.Bundle
import android.view.KeyEvent
import android.view.View
import android.view.WindowManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.webkit.WebViewAssetLoader

/**
 * Android TV shell: one full-screen WebView loading the built LAFLIX frontend
 * from https://appassets.androidplatform.net/assets/www/index.html?tv=1 through
 * WebViewAssetLoader, with the `LaflixAndroid` JavaScript bridge attached.
 *
 * Source scaffold only — not compiled or tested yet. See docs/ANDROID_TV.md.
 */
class MainActivity : Activity() {
    private lateinit var webView: WebView
    private lateinit var bridge: LaflixAndroidBridge

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Draw edge to edge and hide the system bars (immersive TV experience).
        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        window.statusBarColor = Color.parseColor(INK)
        window.navigationBarColor = Color.parseColor(INK)
        hideSystemBars()

        val assetLoader = WebViewAssetLoader.Builder()
            .setDomain(APP_ASSETS_DOMAIN)
            // /assets/... maps to the APK's assets/ folder, so
            // /assets/www/index.html -> assets/www/index.html
            .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(this))
            .build()

        bridge = LaflixAndroidBridge(filesDir)

        webView = WebView(this).apply {
            setBackgroundColor(Color.parseColor(INK))
            overScrollMode = View.OVER_SCROLL_NEVER
            isFocusable = true
            isFocusableInTouchMode = true

            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                mediaPlaybackRequiresUserGesture = false
                allowFileAccess = false
                allowContentAccess = false
                cacheMode = WebSettings.LOAD_DEFAULT
                builtInZoomControls = false
                displayZoomControls = false
            }

            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView,
                    request: WebResourceRequest,
                ): WebResourceResponse? {
                    return assetLoader.shouldInterceptRequest(request.url)
                }

                override fun shouldOverrideUrlLoading(
                    view: WebView,
                    request: WebResourceRequest,
                ): Boolean {
                    // Only the bundled asset origin is loaded inside this WebView.
                    return request.url.host != APP_ASSETS_DOMAIN
                }
            }

            webChromeClient = WebChromeClient()
            addJavascriptInterface(bridge, JS_BRIDGE_NAME)
            loadUrl("https://$APP_ASSETS_DOMAIN/assets/www/index.html?tv=1")
        }

        setContentView(webView)
        webView.requestFocus()
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        when (event.keyCode) {
            KeyEvent.KEYCODE_BACK -> {
                // Never let Back finish the Activity; let the SPA handle history.
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    TvKeyForwarding.dispatch(webView, TvKeyForwarding.backKeyScript())
                }
                return true
            }

            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    TvKeyForwarding.dispatch(webView, TvKeyForwarding.playPauseKeyScript())
                }
                return true
            }

            KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PAUSE -> {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) {
                    TvKeyForwarding.dispatch(webView, TvKeyForwarding.playPauseAltKeyScript())
                }
                return true
            }
        }
        // D-pad arrows, DPAD_CENTER, Enter, etc. go to the WebView and reach
        // useSpatialNavigation() as normal key events.
        return super.dispatchKeyEvent(event)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            hideSystemBars()
        }
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        if (::webView.isInitialized) {
            webView.onResume()
            webView.requestFocus()
        }
    }

    override fun onPause() {
        if (::webView.isInitialized) {
            webView.onPause()
        }
        super.onPause()
    }

    override fun onDestroy() {
        // Only tear the core down when the Activity is actually finishing, not
        // on a configuration change.
        if (isFinishing && ::bridge.isInitialized) {
            bridge.stop()
        }
        if (::webView.isInitialized) {
            webView.removeJavascriptInterface(JS_BRIDGE_NAME)
            webView.destroy()
        }
        super.onDestroy()
    }

    private fun hideSystemBars() {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
    }

    companion object {
        private const val APP_ASSETS_DOMAIN = "appassets.androidplatform.net"
        private const val JS_BRIDGE_NAME = "LaflixAndroid"
        private const val INK = "#080808"
    }
}
