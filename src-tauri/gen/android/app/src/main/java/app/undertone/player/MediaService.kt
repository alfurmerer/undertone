package app.undertone.player

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat
import app.tauri.plugin.JSObject
import java.util.concurrent.Executors

/**
 * Keeps the music playing while the app is not on screen, and shows it on the
 * lock screen and in the notifications. The sound itself comes from Rust.
 */
class MediaService : Service() {
  companion object {
    private const val TAG = "Undertone"
    private const val CHANNEL = "playing"
    private const val ID = 1
    /** A paused app gives up its place after this long, so Android may close it. */
    private const val PAUSED_MS = 10 * 60_000L

    /** Hands a command to Rust, as `media_controls.rs` expects it. */
    @Volatile var onCommand: ((Any) -> Unit)? = null
    private var latest = MediaArgs()
    @SuppressLint("StaticFieldLeak") // Cleared in onDestroy.
    private var running: MediaService? = null

    /** On the main thread, like everything here. */
    fun show(context: Context, media: MediaArgs) {
      latest = media
      val service = running
      if (service != null) return service.update()
      if (!media.active || !media.playing) return
      try {
        ContextCompat.startForegroundService(context, Intent(context, MediaService::class.java))
      } catch (e: IllegalStateException) {
        // Not allowed from the background. The next start from the app works.
        Log.w(TAG, "media service: $e")
      }
    }
  }

  private val main = Handler(Looper.getMainLooper())
  private val covers = Executors.newSingleThreadExecutor()
  private lateinit var session: MediaSession
  private lateinit var audio: AudioManager
  private lateinit var wake: PowerManager.WakeLock
  private var coverPath: String? = null
  private var cover: Bitmap? = null
  private var inFront = false
  private var focused = false
  /** Music that another app interrupted for a moment, such as a call. */
  private var resume = false

  private val focusRequest by lazy {
    AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
      .setAudioAttributes(
        AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_MEDIA)
          .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
          .build(),
      )
      .setOnAudioFocusChangeListener(::focusChanged, main)
      .build()
  }

  /** Headphones were pulled out: nobody wants the speaker to go on. */
  private val unplugged = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY && latest.playing) send("pause")
    }
  }

  private val restWhilePaused = Runnable {
    if (!latest.playing) stopSelf()
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    running = this
    audio = getSystemService(AudioManager::class.java)
    wake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "undertone:playing")
    wake.setReferenceCounted(false)
    getSystemService(NotificationManager::class.java).createNotificationChannel(
      NotificationChannel(CHANNEL, getString(R.string.channel_playing), NotificationManager.IMPORTANCE_LOW).apply {
        setShowBadge(false)
      },
    )
    session = MediaSession(this, TAG).apply {
      setSessionActivity(openApp())
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = send("play")
        override fun onPause() = send("pause")
        override fun onSkipToNext() = send("next")
        override fun onSkipToPrevious() = send("previous")
        override fun onStop() = send("pause")
        override fun onSeekTo(pos: Long) = send(JSObject().apply { put("seekTo", pos / 1000.0) })
      })
      isActive = true
    }
    ContextCompat.registerReceiver(
      this, unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY), ContextCompat.RECEIVER_NOT_EXPORTED,
    )
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      "play", "pause", "next", "previous" -> send(intent.action!!)
    }
    update()
    // Android expects this after every start, even if the music ended meanwhile.
    if (!inFront) {
      toFront()
      if (!latest.active) stopSelf()
    }
    return START_NOT_STICKY
  }

  private fun send(command: Any) {
    resume = false
    onCommand?.invoke(command)
  }

  private fun focusChanged(change: Int) {
    when (change) {
      AudioManager.AUDIOFOCUS_GAIN -> if (resume) send("play")
      AudioManager.AUDIOFOCUS_LOSS -> {
        focused = false
        if (latest.playing) send("pause")
      }
      AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (latest.playing) {
        send("pause")
        resume = true
      }
      // Android lowers the volume by itself for short sounds.
    }
  }

  private fun update() {
    val media = latest
    if (!media.active) return stopSelf()
    if (media.cover != coverPath) loadCover(media.cover)

    session.setMetadata(
      MediaMetadata.Builder()
        .putString(MediaMetadata.METADATA_KEY_TITLE, media.title)
        .putString(MediaMetadata.METADATA_KEY_ARTIST, media.artist)
        .putString(MediaMetadata.METADATA_KEY_ALBUM, media.album)
        .putLong(MediaMetadata.METADATA_KEY_DURATION, if (media.durationMs > 0) media.durationMs else -1)
        .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
        .build(),
    )
    val seekable = if (media.durationMs > 0) PlaybackState.ACTION_SEEK_TO else 0L
    session.setPlaybackState(
      PlaybackState.Builder()
        .setActions(
          PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_STOP or seekable,
        )
        .setState(
          if (media.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
          media.positionMs,
          if (media.playing) 1f else 0f,
        )
        .build(),
    )

    main.removeCallbacks(restWhilePaused)
    if (media.playing) {
      if (!focused) focused = audio.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
      // Renewed with every change; the limit only guards against a lost one.
      wake.acquire(3 * 60 * 60_000L)
    } else {
      if (wake.isHeld) wake.release()
      main.postDelayed(restWhilePaused, PAUSED_MS)
    }
    toFront()
  }

  private fun toFront() {
    val notification = notification(latest)
    if (inFront) {
      getSystemService(NotificationManager::class.java).notify(ID, notification)
      return
    }
    try {
      if (Build.VERSION.SDK_INT >= 29) {
        startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
      } else {
        startForeground(ID, notification)
      }
      inFront = true
    } catch (e: IllegalStateException) {
      Log.w(TAG, "media service: $e")
    }
  }

  private fun loadCover(path: String?) {
    coverPath = path
    cover = null
    if (path == null) return
    covers.execute {
      val picture = try {
        BitmapFactory.decodeFile(path)
      } catch (e: OutOfMemoryError) {
        null
      }
      main.post {
        if (coverPath == path && picture != null && running === this) {
          cover = picture
          update()
        }
      }
    }
  }

  private fun openApp(): PendingIntent {
    val intent = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
    return PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
  }

  private fun button(action: String, icon: Int, label: Int): Notification.Action {
    val intent = Intent(this, MediaService::class.java).setAction(action)
    val pending = PendingIntent.getService(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    return Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), getString(label), pending).build()
  }

  private fun notification(media: MediaArgs): Notification =
    Notification.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_note)
      .setContentTitle(media.title ?: getString(R.string.app_name))
      .setContentText(media.artist)
      .setLargeIcon(cover)
      .setContentIntent(openApp())
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setOngoing(media.playing)
      .setShowWhen(false)
      .addAction(button("previous", R.drawable.ic_previous, R.string.previous))
      .addAction(
        if (media.playing) button("pause", R.drawable.ic_pause, R.string.pause) else button("play", R.drawable.ic_play, R.string.play),
      )
      .addAction(button("next", R.drawable.ic_next, R.string.next))
      .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2))
      .build()

  /** The app was swiped away, which means: stop. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    send("pause")
    // Long enough to fade out and to remember the place in the song.
    main.postDelayed({
      stopSelf()
      main.post { android.os.Process.killProcess(android.os.Process.myPid()) }
    }, 400)
  }

  override fun onDestroy() {
    running = null
    main.removeCallbacksAndMessages(null)
    unregisterReceiver(unplugged)
    audio.abandonAudioFocusRequest(focusRequest)
    if (wake.isHeld) wake.release()
    session.release()
    covers.shutdown()
    stopForeground(STOP_FOREGROUND_REMOVE)
    super.onDestroy()
  }
}
