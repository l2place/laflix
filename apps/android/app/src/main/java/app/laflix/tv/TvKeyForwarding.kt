package app.laflix.tv

import android.webkit.WebView
import org.json.JSONObject

/**
 * Small helpers that build and dispatch synthetic `keydown` events into the
 * WebView. The frontend's spatial navigation and player shortcuts listen on
 * `window` for keydown, so remote-control keys that do not map to DOM key
 * events (Back, media keys) are translated here.
 */
object TvKeyForwarding {
    private fun keyScript(key: String, code: String, keyCode: Int): String {
        // JSONObject.quote produces a safely escaped JS string literal.
        val keyLiteral = JSONObject.quote(key)
        val codeLiteral = JSONObject.quote(code)
        return "(function(){" +
            "var event=new KeyboardEvent('keydown',{" +
            "key:$keyLiteral,code:$codeLiteral,keyCode:$keyCode,which:$keyCode," +
            "bubbles:true,cancelable:true});" +
            "window.dispatchEvent(event);" +
            "})();"
    }

    /** Back button → Escape: closes a modal/menu or calls history.back() in the SPA. */
    fun backKeyScript(): String = keyScript("Escape", "Escape", 27)

    /** Media play/pause → Space: toggles playback on the Player page. */
    fun playPauseKeyScript(): String = keyScript(" ", "Space", 32)

    /** Media play / pause → `k`: the Player page's alternate play/pause key. */
    fun playPauseAltKeyScript(): String = keyScript("k", "KeyK", 75)

    fun dispatch(webView: WebView, script: String) {
        webView.evaluateJavascript(script, null)
    }
}
