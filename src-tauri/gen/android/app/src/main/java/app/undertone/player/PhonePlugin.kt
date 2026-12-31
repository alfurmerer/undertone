package app.undertone.player

import android.Manifest
import android.app.Activity
import android.os.Build
import androidx.core.view.WindowCompat
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ListenArgs {
  lateinit var channel: Channel
}

@InvokeArg
class ThemeArgs {
  var light: Boolean = false
}

@InvokeArg
class MediaArgs {
  var active: Boolean = false
  var playing: Boolean = false
  var title: String? = null
  var artist: String? = null
  var album: String? = null
  var cover: String? = null
  var durationMs: Long = 0
  var positionMs: Long = 0
}

/** The Android half of `src/system/phone.rs` and `media_controls.rs`. */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.READ_MEDIA_AUDIO], alias = "audio"),
    Permission(strings = [Manifest.permission.READ_EXTERNAL_STORAGE], alias = "storage"),
    Permission(
      strings = [Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE],
      alias = "oldStorage",
    ),
  ],
)
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  private val music = when {
    Build.VERSION.SDK_INT >= 33 -> "audio"
    Build.VERSION.SDK_INT >= 30 -> "storage"
    else -> "oldStorage"
  }

  private fun answer(invoke: Invoke) {
    invoke.resolve(JSObject().apply { put("granted", getPermissionState(music) == PermissionState.GRANTED) })
  }

  /** Asks for the music on the phone, unless that was allowed before. */
  @Command
  fun music(invoke: Invoke) {
    if (getPermissionState(music) == PermissionState.GRANTED) return answer(invoke)
    requestPermissionForAlias(music, invoke, "musicAnswered")
  }

  @PermissionCallback
  private fun musicAnswered(invoke: Invoke) = answer(invoke)

  /** Dark icons in the status bar for a light page, and the other way round. */
  @Command
  fun theme(invoke: Invoke) {
    val light = invoke.parseArgs(ThemeArgs::class.java).light
    activity.runOnUiThread {
      val bars = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
      bars.isAppearanceLightStatusBars = light
      bars.isAppearanceLightNavigationBars = light
    }
    invoke.resolve()
  }

  /** Where the lock screen and the notification send their buttons. */
  @Command
  fun listen(invoke: Invoke) {
    val channel = invoke.parseArgs(ListenArgs::class.java).channel
    MediaService.onCommand = { command -> channel.send(JSObject().apply { put("command", command) }) }
    invoke.resolve()
  }

  @Command
  fun media(invoke: Invoke) {
    val media = invoke.parseArgs(MediaArgs::class.java)
    activity.runOnUiThread { MediaService.show(activity.applicationContext, media) }
    invoke.resolve()
  }
}
