package app.telelink

import android.app.Application
import android.graphics.Bitmap
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.ToneGenerator
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.pytgcalls.ConnectionState
import io.github.pytgcalls.NTgCalls
import io.github.pytgcalls.VideoRotation
import io.github.pytgcalls.media.AudioDescription
import io.github.pytgcalls.media.MediaDescription
import io.github.pytgcalls.media.MediaSource
import io.github.pytgcalls.media.StreamDevice
import io.github.pytgcalls.media.StreamMode
import io.github.pytgcalls.media.StreamStatus
import io.github.pytgcalls.media.VideoDescription
import io.github.pytgcalls.models.Frame
import io.github.pytgcalls.models.FrameData
import io.github.pytgcalls.p2p.RTCServer
import java.util.concurrent.Executors
import uniffi.telelink_core.CallProtocol
import uniffi.telelink_core.CallStage
import uniffi.telelink_core.LiveCall

/** One-to-one calls. TDLib rings the other side and agrees on the keys; NTgCalls carries sound and picture. */
class CallEngine(private val app: Application, private val store: Store) {
    private val main = Handler(Looper.getMainLooper())
    private val work = Executors.newSingleThreadExecutor()
    private val audio = app.getSystemService(AudioManager::class.java)
    private var native: NTgCalls? = null
    private var id = 0
    private var early = ArrayList<ByteArray>()
    private var linked = false
    private var tone: ToneGenerator? = null
    private var focus: AudioFocusRequest? = null
    private val tick = object : Runnable {
        override fun run() { seconds++; main.postDelayed(this, 1000) }
    }

    /** When the other side was first heard, or 0. */
    var since = 0L; private set
    var active by mutableStateOf(false); private set
    var status by mutableStateOf(""); private set
    var seconds by mutableIntStateOf(0); private set
    var connected by mutableStateOf(false); private set
    var muted by mutableStateOf(false); private set
    var speaker by mutableStateOf(false); private set
    var camera by mutableStateOf(false); private set
    /** The other side's picture, or null while their camera is off. */
    var remote by mutableStateOf<Bitmap?>(null); private set

    private fun protocol(): CallProtocol {
        val p = NTgCalls.getProtocol()
        return CallProtocol(p.min_layer, p.max_layer, p.udp_p2p, p.udp_reflector, p.library_versions)
    }

    fun start(user: Long, video: Boolean) = work.execute {
        runCatching { protocol() }.onSuccess { p -> main.post { camera = video; store.startCall(user, video, p) } }
            .onFailure { fail("Calls do not work on this phone", it) }
    }

    fun accept() {
        val call = store.live ?: return
        (app as TeleLinkApp).alerts.stopRinging()
        camera = call.video
        work.execute {
            runCatching { protocol() }.onSuccess { p -> main.post { store.acceptCall(call.id, p) } }
                .onFailure { fail("The call could not be answered", it) }
        }
    }

    fun end(lost: Boolean = false) {
        store.live?.let { store.endCall(it.id, seconds, lost) }
    }

    fun changed(call: LiveCall?) {
        val alerts = (app as TeleLinkApp).alerts
        call ?: return
        id = call.id
        when (val stage = call.stage) {
            is CallStage.Incoming -> {
                status = if (call.video) "Video call" else "Voice call"
                alerts.incoming(call)
            }
            is CallStage.Waiting -> {
                status = if (stage.ringing) "Ringing" else "Calling"
                begin()
                if (stage.ringing && tone == null) {
                    tone = runCatching { ToneGenerator(AudioManager.STREAM_VOICE_CALL, 60) }.getOrNull()?.also { it.startTone(ToneGenerator.TONE_SUP_RINGTONE) }
                }
            }
            is CallStage.Securing -> {
                alerts.stopRinging()
                quietTone()
                begin()
                status = "Securing the call"
            }
            is CallStage.Ready -> {
                alerts.stopRinging()
                quietTone()
                begin()
                status = "Connecting"
                work.execute { runCatching { connect(call, stage) }.onFailure { fail("The call could not connect", it); main.post { end(true) } } }
            }
            is CallStage.Ended -> {
                alerts.stopRinging()
                quietTone()
                status = stage.reason
                finish()
                main.postDelayed({ store.forgetCall() }, 1400)
            }
        }
    }

    private fun begin() {
        if (active) return
        active = true
        since = 0
        seconds = 0
        connected = false
        muted = false
        early = ArrayList()
        linked = false
        audio.mode = AudioManager.MODE_IN_COMMUNICATION
        val f = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION).build()).build()
        focus = f
        audio.requestAudioFocus(f)
        speaker(camera)
        Stay.update(app, store)
    }

    private fun connect(call: LiveCall, ready: CallStage.Ready) {
        val chat = call.id.toLong()
        val n = NTgCalls()
        native = n
        n.onSignalingData { _, data -> store.signalCall(call.id, data) }
        n.onConnectionChange { _, info -> main.post { state(info.state) } }
        n.onRemoteSourceChange { _, source ->
            if (source.device == StreamDevice.CAMERA && source.state != StreamStatus.ACTIVE) main.post { remote = null }
        }
        n.onFrames { _, mode, device, frames ->
            if (mode == StreamMode.PLAYBACK && device == StreamDevice.CAMERA) frames.lastOrNull()?.let(::show)
        }
        n.createP2pCall(chat)
        sources(n, chat)
        val devices = NTgCalls.getMediaDevices()
        val out = devices.speaker.firstOrNull() ?: error("no speaker")
        // What the other side says arrives as their microphone and is played on our speaker.
        n.setStreamSources(
            chat, StreamMode.PLAYBACK,
            MediaDescription(
                AudioDescription(MediaSource.DEVICE, 48000, 2, out.metadata, false), null,
                VideoDescription(MediaSource.EXTERNAL, 1280, 720, 30, "", false), null,
            ),
        )
        n.skipExchange(chat, ready.key, call.outgoing)
        val servers = ready.servers.map { s ->
            RTCServer(s.id, s.ipv4, s.ipv6, s.port, s.username, s.password, s.turn, s.stun, s.tcp, s.peerTag)
        }
        n.connectP2p(chat, servers, ready.versions, ready.p2p, ready.parameters)
        linked = true
        early.forEach { n.sendSignalingData(chat, it) }
        early.clear()
    }

    private fun sources(n: NTgCalls, chat: Long) {
        val mic = NTgCalls.getMediaDevices().microphone.firstOrNull() ?: error("no microphone")
        val picture = if (camera) VideoDescription(MediaSource.EXTERNAL, WIDTH, HEIGHT, 30, "", false) else null
        n.setStreamSources(chat, StreamMode.CAPTURE, MediaDescription(AudioDescription(MediaSource.DEVICE, 48000, 2, mic.metadata, false), null, picture, null))
    }

    fun signal(call: Int, data: ByteArray) = work.execute {
        if (call != id) return@execute
        // The other side may already be talking while this phone is still setting up.
        if (linked) runCatching { native?.sendSignalingData(call.toLong(), data) }.onFailure { Log.w("TeleLink", "signal", it) } else early.add(data)
    }

    private fun state(s: ConnectionState) {
        when (s) {
            ConnectionState.CONNECTED -> {
                status = ""
                if (!connected) { connected = true; since = System.currentTimeMillis(); Stay.update(app, store); main.postDelayed(tick, 1000) }
            }
            ConnectionState.CONNECTING -> status = if (connected) "Reconnecting" else "Connecting"
            ConnectionState.FAILED, ConnectionState.TIMEOUT -> end(true)
            ConnectionState.CLOSED -> {}
        }
    }

    private fun finish() {
        main.removeCallbacks(tick)
        val n = native
        val chat = id.toLong()
        native = null
        work.execute { linked = false; early.clear(); runCatching { n?.stop(chat) } }
        remote = null
        camera = false
        if (!active) return
        active = false
        focus?.let(audio::abandonAudioFocusRequest)
        if (Build.VERSION.SDK_INT >= 31) audio.clearCommunicationDevice()
        audio.mode = AudioManager.MODE_NORMAL
        Stay.update(app, store)
    }

    private fun quietTone() {
        tone?.release()
        tone = null
    }

    private fun fail(what: String, e: Throwable) {
        Log.w("TeleLink", what, e)
        main.post { store.problem = "$what: ${e.message}" }
    }

    fun mute(on: Boolean) {
        muted = on
        work.execute { runCatching { native?.let { if (on) it.mute(id.toLong()) else it.unmute(id.toLong()) } } }
    }

    fun speaker(on: Boolean) {
        speaker = on
        if (Build.VERSION.SDK_INT >= 31) {
            val want = if (on) AudioDeviceInfo.TYPE_BUILTIN_SPEAKER else AudioDeviceInfo.TYPE_BUILTIN_EARPIECE
            val all = audio.availableCommunicationDevices
            // Headphones stay in use unless the loudspeaker was asked for.
            val worn = all.firstOrNull { it.type != AudioDeviceInfo.TYPE_BUILTIN_SPEAKER && it.type != AudioDeviceInfo.TYPE_BUILTIN_EARPIECE }
            (if (on) all.firstOrNull { it.type == want } else worn ?: all.firstOrNull { it.type == want })?.let(audio::setCommunicationDevice)
        } else {
            @Suppress("DEPRECATION")
            audio.isSpeakerphoneOn = on
        }
    }

    fun camera(on: Boolean) {
        camera = on
        work.execute { native?.let { n -> runCatching { sources(n, id.toLong()) }.onFailure { fail("The camera could not be shared", it) } } }
    }

    /** A picture from this phone's camera: planes Y, U and V one after the other. */
    fun send(i420: ByteArray, width: Int, height: Int, degrees: Int) {
        val n = native ?: return
        if (!camera || !linked) return
        val turn = when (degrees) {
            90 -> VideoRotation.VIDEO_ROTATION_90
            180 -> VideoRotation.VIDEO_ROTATION_180
            270 -> VideoRotation.VIDEO_ROTATION_270
            else -> VideoRotation.VIDEO_ROTATION_0
        }
        runCatching { n.sendExternalFrame(id.toLong(), StreamDevice.CAMERA, i420, FrameData(System.currentTimeMillis(), turn, width, height, null, false)) }
    }

    /** A picture is on its way to the screen. Those that come meanwhile are dropped, so a slow phone never falls behind. */
    private val showing = java.util.concurrent.atomic.AtomicBoolean()

    private fun show(f: Frame) {
        val w = f.frame_data.width
        val h = f.frame_data.height
        if (w <= 0 || h <= 0 || f.data.size < w * h + 2 * ((w + 1) / 2) * ((h + 1) / 2) || !showing.compareAndSet(false, true)) return
        val picture = Bitmap.createBitmap(rgb(f.data, w, h), w, h, Bitmap.Config.ARGB_8888)
        val degrees = f.frame_data.rotation.ordinal * 90f
        val upright = if (degrees == 0f) picture else Bitmap.createBitmap(picture, 0, 0, w, h, android.graphics.Matrix().apply { postRotate(degrees) }, false)
        main.post { showing.set(false); if (active) remote = upright }
    }

    companion object {
        const val WIDTH = 1280
        const val HEIGHT = 720

        /** I420 to packed colours, with the usual video-range constants in 1/1024 steps. */
        fun rgb(d: ByteArray, w: Int, h: Int): IntArray {
            val out = IntArray(w * h)
            val half = (w + 1) / 2
            val u0 = w * h
            val v0 = u0 + half * ((h + 1) / 2)
            for (y in 0 until h) {
                val row = y * w
                val c = (y / 2) * half
                for (x in 0 until w) {
                    val l = 1192 * ((d[row + x].toInt() and 255) - 16).coerceAtLeast(0)
                    val u = (d[u0 + c + x / 2].toInt() and 255) - 128
                    val v = (d[v0 + c + x / 2].toInt() and 255) - 128
                    val r = ((l + 1634 * v) shr 10).coerceIn(0, 255)
                    val g = ((l - 833 * v - 400 * u) shr 10).coerceIn(0, 255)
                    val b = ((l + 2066 * u) shr 10).coerceIn(0, 255)
                    out[row + x] = (255 shl 24) or (r shl 16) or (g shl 8) or b
                }
            }
            return out
        }
    }
}
