package app.telelink

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.SurfaceTexture
import android.media.MediaMetadataRetriever
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.util.LruCache
import android.view.Surface
import android.view.TextureView
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.viewinterop.AndroidView
import androidx.exifinterface.media.ExifInterface
import com.airbnb.lottie.compose.LottieAnimation
import com.airbnb.lottie.compose.LottieCompositionSpec
import com.airbnb.lottie.compose.LottieConstants
import com.airbnb.lottie.compose.rememberLottieComposition
import java.io.File
import java.util.zip.GZIPInputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.telelink_core.Outgoing

internal val pictures = object : LruCache<String, ImageBitmap>((Runtime.getRuntime().maxMemory() / 6).toInt()) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
}

internal fun decode(path: String, edge: Int): Bitmap? {
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, size)
    var step = 1
    while (maxOf(size.outWidth, size.outHeight) / (step * 2) >= edge) step *= 2
    val raw = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = step }) ?: return null
    val turn = runCatching { ExifInterface(path).rotationDegrees }.getOrDefault(0)
    if (turn == 0) return raw
    return Bitmap.createBitmap(raw, 0, 0, raw.width, raw.height, android.graphics.Matrix().apply { postRotate(turn.toFloat()) }, true)
}

/** A picture from a file, decoded away from the main thread and only as large as it is shown. */
@Composable
fun Picture(path: String?, label: String?, modifier: Modifier = Modifier, edge: Int = 900, fit: ContentScale = ContentScale.Crop) {
    val key = "$path@$edge"
    var picture by remember(key) { mutableStateOf(pictures.get(key)) }
    LaunchedEffect(key) {
        if (picture == null && path != null) {
            picture = withContext(Dispatchers.IO) { decode(path, edge)?.asImageBitmap() }?.also { pictures.put(key, it) }
        }
    }
    picture?.let { Image(it, label, modifier, contentScale = fit) }
}

/** A small file can unpack into gigabytes. Real stickers stay far below this limit. */
private fun unpack(file: File, most: Int = 8 shl 20): String = GZIPInputStream(file.inputStream()).use { from ->
    val out = java.io.ByteArrayOutputStream()
    val part = ByteArray(16 shl 10)
    while (true) {
        val n = from.read(part)
        if (n < 0) break
        out.write(part, 0, n)
        check(out.size() <= most) { "too large" }
    }
    out.toString("UTF-8")
}

/** A sticker in any of Telegram's three formats. */
@Composable
fun StickerView(path: String?, thumb: String?, format: String, label: String, modifier: Modifier = Modifier, edge: Int = 512) {
    val moving = LocalMotion.current
    when {
        path == null -> Picture(thumb, label, modifier, edge, ContentScale.Fit)
        format == "tgs" -> {
            var json by remember(path) { mutableStateOf<String?>(null) }
            LaunchedEffect(path) {
                json = withContext(Dispatchers.IO) { runCatching { unpack(File(path)) }.getOrNull() }
            }
            json?.let { text ->
                val made by rememberLottieComposition(LottieCompositionSpec.JsonString(text))
                LottieAnimation(made, modifier, isPlaying = moving, iterations = if (moving) LottieConstants.IterateForever else 1)
            }
        }
        // The phone's own player would show a black box around it.
        format == "webm" -> androidx.compose.foundation.layout.BoxWithConstraints(modifier.semantics { contentDescription = label }, androidx.compose.ui.Alignment.Center) {
            FilmView(uniffi.telelink_core.Sticker(0, path, 0, thumb, 0u, 0u, "", format, 0, false, false, 0u, 0), minOf(maxWidth, maxHeight), moving = moving) { Picture(thumb, null, Modifier.fillMaxSize(), edge, ContentScale.Fit) }
        }
        else -> Picture(path, label, modifier, edge, ContentScale.Fit)
    }
}

/** A silent looping clip, for GIFs and round video messages. */
@Composable
fun Clip(path: String, modifier: Modifier = Modifier, sound: Boolean = false, done: () -> Unit = {}) {
    val player = remember(path) { MediaPlayer() }
    DisposableEffect(path) { onDispose { player.release() } }
    // It has a clock of its own and would go on in the background.
    var ready by remember(path) { mutableStateOf(false) }
    androidx.lifecycle.compose.LifecycleResumeEffect(path) {
        if (ready) runCatching { player.start() }
        onPauseOrDispose { if (ready) runCatching { player.pause() } }
    }
    AndroidView({ context ->
        TextureView(context).apply {
            surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                override fun onSurfaceTextureAvailable(s: SurfaceTexture, w: Int, h: Int) {
                    runCatching {
                        player.setSurface(Surface(s))
                        player.setDataSource(path)
                        player.isLooping = !sound
                        if (!sound) player.setVolume(0f, 0f)
                        player.setOnPreparedListener { ready = true; it.start() }
                        player.setOnCompletionListener { done() }
                        player.prepareAsync()
                    }
                }
                override fun onSurfaceTextureSizeChanged(s: SurfaceTexture, w: Int, h: Int) {}
                override fun onSurfaceTextureDestroyed(s: SurfaceTexture) = true
                override fun onSurfaceTextureUpdated(s: SurfaceTexture) {}
            }
        }
    }, modifier.fillMaxSize())
}

/** Plays one voice message or song at a time. */
object Player {
    private var player: MediaPlayer? = null
    private val main = Handler(Looper.getMainLooper())
    var path by mutableStateOf<String?>(null); private set
    var playing by mutableStateOf(false); private set
    /** 0 to 1. */
    var place by mutableFloatStateOf(0f); private set
    var speed by mutableFloatStateOf(1f); private set

    private val follow = object : Runnable {
        override fun run() {
            val p = player ?: return
            if (p.duration > 0) place = p.currentPosition.toFloat() / p.duration
            if (playing) main.postDelayed(this, 60)
        }
    }

    fun toggle(file: String) {
        val p = player
        if (file == path && p != null) {
            // The speed may have changed while it was paused.
            if (playing) p.pause() else { p.playbackParams = p.playbackParams.setSpeed(speed); p.start() }
            playing = !playing
            main.post(follow)
            return
        }
        stop()
        path = file
        player = runCatching {
            MediaPlayer().apply {
                setDataSource(file)
                setOnCompletionListener { stop() }
                prepare()
                playbackParams = playbackParams.setSpeed(speed)
                start()
            }
        }.getOrNull()
        playing = player != null
        if (playing) main.post(follow) else path = null
    }

    fun seek(to: Float) { player?.let { it.seekTo((it.duration * to).toInt()); place = to } }

    fun pace(to: Float) { speed = to.coerceIn(1f, 2f) }
    fun faster() {
        speed = when (speed) { 1f -> 1.5f; 1.5f -> 2f; else -> 1f }
        if (playing) player?.let { it.playbackParams = it.playbackParams.setSpeed(speed) }
    }

    fun stop() {
        player?.release()
        player = null
        path = null
        playing = false
        place = 0f
    }
}

/** Records a voice message in the format Telegram uses. */
class Recorder(private val context: Context) {
    private var recorder: MediaRecorder? = null
    private var file: File? = null
    private var since = 0L
    val bars = mutableStateListOf<Int>()
    var seconds by mutableIntStateOf(0); private set

    @Suppress("DEPRECATION")
    fun start(): Boolean {
        Player.stop()
        bars.clear()
        seconds = 0
        // Opus arrived in Android 10; before that Telegram also accepts AAC.
        val opus = Build.VERSION.SDK_INT >= 29
        val to = outbox(context).resolve("voice-${System.currentTimeMillis()}.${if (opus) "ogg" else "m4a"}")
        val r = if (Build.VERSION.SDK_INT >= 31) MediaRecorder(context) else MediaRecorder()
        return runCatching {
            r.setAudioSource(MediaRecorder.AudioSource.MIC)
            r.setOutputFormat(if (opus) MediaRecorder.OutputFormat.OGG else MediaRecorder.OutputFormat.MPEG_4)
            r.setAudioEncoder(if (opus) MediaRecorder.AudioEncoder.OPUS else MediaRecorder.AudioEncoder.AAC)
            r.setAudioSamplingRate(48000)
            r.setAudioEncodingBitRate(32000)
            r.setOutputFile(to.path)
            r.prepare()
            r.start()
            recorder = r
            file = to
            since = System.currentTimeMillis()
        }.onFailure { r.release(); to.delete() }.isSuccess
    }

    suspend fun listen() {
        while (recorder != null) {
            val loud = runCatching { recorder?.maxAmplitude ?: 0 }.getOrDefault(0)
            bars += (kotlin.math.sqrt(loud / 32767f) * 31).toInt().coerceIn(1, 31)
            seconds = ((System.currentTimeMillis() - since) / 1000).toInt()
            delay(80)
        }
    }

    /** Ends the recording. Null when it was thrown away or too short to be meant. */
    fun stop(keep: Boolean): Outgoing? {
        val r = recorder ?: return null
        recorder = null
        val long = System.currentTimeMillis() - since
        val good = runCatching { r.stop() }.isSuccess
        r.release()
        val f = file ?: return null
        if (!keep || !good || long < 700) { f.delete(); return null }
        // Telegram keeps about a hundred bars, however long the message is.
        val wave = ByteArray(100) { i -> (bars.getOrNull(i * bars.size / 100) ?: 1).toByte() }
        return Outgoing.Voice(f.path, ((long + 500) / 1000).toUInt(), wave)
    }
}

fun outbox(context: Context) = File(context.cacheDir, "outbox").apply { mkdirs() }

/** What was sent long ago does not have to lie around. A week is enough for anything still on its way. */
fun sweepOutbox(context: Context) {
    val old = System.currentTimeMillis() - 7 * 86_400_000L
    outbox(context).listFiles()?.filter { it.lastModified() < old }?.forEach { it.deleteRecursively() }
}

/** TDLib sends files, not shared links, so what was picked is copied into the app first. */
fun fetch(context: Context, uri: Uri): File? = runCatching {
    var name = "file"
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0)?.let { n -> name = n } }
    // Its own folder keeps the original name. The name itself is not trusted to be a plain one.
    val folder = File(outbox(context), System.nanoTime().toString()).apply { mkdirs() }
    val to = File(folder, name.replace(Regex("[/\\\\:]"), "_").trimStart('.').ifBlank { "file" })
    context.contentResolver.openInputStream(uri)!!.use { from -> to.outputStream().use { from.copyTo(it) } }
    to
}.getOrNull()

/** Turns a picked file into the right kind of message. */
fun outgoing(context: Context, file: File, mime: String, caption: String, asFile: Boolean = false): Outgoing {
    if (!asFile) runCatching {
        when {
            mime.startsWith("image/") && !mime.endsWith("gif") -> {
                val sent = shrink(context, file)
                val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(sent.path, size)
                if (size.outWidth > 0) return Outgoing.Photo(sent.path, caption, size.outWidth.toUInt(), size.outHeight.toUInt())
            }
            mime.startsWith("video/") -> MediaMetadataRetriever().let { m ->
                m.setDataSource(file.path)
                fun n(key: Int) = m.extractMetadata(key)?.toIntOrNull() ?: 0
                val side = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION) % 180 != 0
                val w = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)
                val h = n(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)
                val s = n(MediaMetadataRetriever.METADATA_KEY_DURATION) / 1000
                m.release()
                return Outgoing.Video(file.path, caption, s.toUInt(), (if (side) h else w).toUInt(), (if (side) w else h).toUInt())
            }
            mime.startsWith("audio/") -> MediaMetadataRetriever().let { m ->
                m.setDataSource(file.path)
                val title = m.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE) ?: file.nameWithoutExtension
                val artist = m.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST).orEmpty()
                val s = (m.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toIntOrNull() ?: 0) / 1000
                m.release()
                return Outgoing.Audio(file.path, caption, title, artist, s.toUInt())
            }
        }
    }
    return Outgoing.File(file.path, caption)
}

/** Photos are sent upright, as JPEG and at most 2560 pixels wide, as every Telegram app does. Location data goes with the re-encoding. */
private fun shrink(context: Context, file: File): File {
    val limit = 2560
    val raw = if (Build.VERSION.SDK_INT >= 28) {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { d, info, _ ->
            val most = maxOf(info.size.width, info.size.height)
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            if (most > limit) d.setTargetSize(info.size.width * limit / most, info.size.height * limit / most)
        }
    } else decode(file.path, limit) ?: return file
    val to = File(outbox(context), "photo-${System.nanoTime()}.jpg")
    to.outputStream().use { raw.compress(Bitmap.CompressFormat.JPEG, 88, it) }
    return to
}
