package app.undertone.player

import android.graphics.Color
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebViewFeature

class MainActivity : TauriActivity() {
  private var web: WebView? = null
  @Volatile private var insets = "0,0"

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)

    // Older web views do not tell the page how much room the bars and the
    // notch take, so the page asks here.
    ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { view, all ->
      val bars = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = all.getInsets(WindowInsetsCompat.Type.ime())
      val density = resources.displayMetrics.density
      insets = "${bars.top / density},${maxOf(bars.bottom, keyboard.bottom) / density}"
      web?.evaluateJavascript("window.dispatchEvent(new Event('insets'))", null)
      ViewCompat.onApplyWindowInsets(view, all)
    }

    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val page = web ?: return leave()
        page.evaluateJavascript("window.undertoneBack ? window.undertoneBack() : false") { closed ->
          if (closed != "true") leave()
        }
      }
    })
  }

  /** Steps aside like the home button does, so the music goes on. */
  private fun leave() {
    moveTaskToBack(true)
  }

  override fun onWebViewCreate(webView: WebView) {
    web = webView
    // The colour behind the page while it loads.
    webView.setBackgroundColor(Color.rgb(11, 16, 19))
    webView.addJavascriptInterface(Host(), "UndertonePhone")
  }

  /** The only things the page may ask of the app directly. */
  inner class Host {
    @JavascriptInterface fun insets(): String = insets

    /**
     * Whether messages to the app say which frame sent them. Web views from
     * before 2020 take a frame of another website for the app's own page.
     */
    @JavascriptInterface fun tellsFramesApart(): Boolean =
      WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)
  }
}
