package app.telelink

import android.content.Context
import android.os.PowerManager
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.background
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.net.URL
import javax.net.ssl.HttpsURLConnection
import kotlin.math.PI
import kotlin.math.sin
import uniffi.telelink_mcp.WaitView
import uniffi.telelink_mcp.Wire
import uniffi.telelink_mcp.WireReply

/** Carries the assistant's requests with the phone's own network code. It talks to Anthropic and to the user's [own] server only. */
class Web(app: Context, private val own: () -> String?) : Wire {
    private val awake = app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "telelink:assistant")

    override fun post(url: String, headers: Map<String, String>, body: ByteArray): WireReply? {
        val to = URL(url)
        val mine = own().orEmpty()
        if (to.protocol != "https" || to.authority != "api.anthropic.com" && (mine.isEmpty() || !url.startsWith("$mine/"))) return null
        awake.acquire(6 * 60_000L)
        return try {
            val c = to.openConnection() as HttpsURLConnection
            try {
                c.requestMethod = "POST"
                c.instanceFollowRedirects = false
                c.connectTimeout = 20_000
                c.readTimeout = 5 * 60_000
                c.doOutput = true
                headers.forEach { (name, value) -> if (!name.equals("content-length", true) && !name.equals("accept-encoding", true)) c.setRequestProperty(name, value) }
                c.setFixedLengthStreamingMode(body.size)
                c.outputStream.use { it.write(body) }
                val status = c.responseCode
                val said = (if (status >= 400) c.errorStream else c.inputStream)?.use { it.readBytes() } ?: ByteArray(0)
                WireReply(status.toUShort(), c.headerFields.filterKeys { it != null }.mapValues { it.value.joinToString(", ") }, said)
            } finally {
                c.disconnect()
            }
        } catch (_: java.io.IOException) {
            null
        } finally {
            if (awake.isHeld) awake.release()
        }
    }
}

/**
 * The colours that flow around the message field while an assistant writes or is about to. It lights up with a
 * swell and then goes round, quicker while the assistant is at work.
 */
@Composable
fun Modifier.aura(on: Boolean, busy: Boolean, round: Dp = 26.dp): Modifier {
    val lit = remember { Animatable(0f) }
    LaunchedEffect(on) { if (Pace.on) lit.animateTo(if (on) 1f else 0f, tween(if (on) 700 else 260, easing = LinearEasing)) else lit.snapTo(if (on) 1f else 0f) }
    if (!on && lit.value == 0f) return this
    val moves = LocalMotion.current
    val endless = rememberInfiniteTransition()
    val turn = endless.animateFloat(0f, 1f, infiniteRepeatable(tween(if (busy) 2400 else 6000, easing = LinearEasing), RepeatMode.Restart))
    val breath = endless.animateFloat(0f, 1f, infiniteRepeatable(tween(if (busy) 1200 else 3000, easing = LinearEasing), RepeatMode.Restart))
    val colors = look.aura
    val strong = if (look.dark) .17f else .13f
    return drawBehind {
        val phase = if (moves) turn.value else 0f
        val swell = if (moves) .5f + .5f * sin(breath.value * 2 * PI.toFloat()) else .5f
        val flare = if (on) sin(lit.value * PI.toFloat()) else 0f
        fun color(x: Float): androidx.compose.ui.graphics.Color {
            val at = ((x - phase) % 1f + 1f) % 1f * colors.size
            return lerp(colors[at.toInt() % colors.size], colors[(at.toInt() + 1) % colors.size], at % 1f)
        }
        val brush = Brush.horizontalGradient(List(11) { color(it / 10f) })
        fun ring(out: Float, wide: Float, alpha: Float) = drawRoundRect(
            brush, Offset(-out, -out), Size(size.width + 2 * out, size.height + 2 * out), CornerRadius(round.toPx() + out), alpha.coerceIn(0f, 1f), Stroke(wide),
        )
        // Rings that get wider and fainter look like light.
        val far = (5 + 4 * swell + 12 * flare).dp.toPx()
        for (i in 1..6) ring(far * i / 12, far * i / 6, lit.value * strong * (1f + flare))
        ring(1.dp.toPx(), 2.5.dp.toPx(), lit.value)
    }
}

/** Says that the assistant answers in this chat by itself, with a way to end it. */
@Composable
fun HelperStrip(stop: () -> Unit) = Row(
    Modifier.fillMaxWidth().glass(RoundedCornerShape(20.dp)).padding(start = 16.dp, end = 6.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically,
) {
    Icon(R.drawable.ic_robot, null, look.aura[0], 22.dp)
    Column(Modifier.weight(1f).padding(vertical = 9.dp)) {
        Txt("Your assistant answers in this chat", size = 14, weight = FontWeight.SemiBold)
        Txt("You can still write here yourself.", size = 13, color = look.muted)
    }
    Quiet("Stop") { stop() }
}

/** Something the assistant wants to send where it may not write freely. */
@Composable
fun WaitSheet(store: Store) {
    val now = store.asked
    var last by remember { mutableStateOf<WaitView?>(null) }
    if (now != null) last = now
    Sheet(now != null, { store.putOff() }) {
        val w = last ?: return@Sheet
        SheetTitle("${w.title} to ${w.to}?")
        if (w.detail.isNotBlank()) Txt(w.detail, Modifier.padding(horizontal = 6.dp), 14, color = look.muted)
        w.before?.let { Txt("Now: $it", Modifier.padding(horizontal = 6.dp), 14, color = look.muted) }
        Txt(w.text, Modifier.padding(vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(look.muted.copy(alpha = .13f)).padding(16.dp, 12.dp))
        if (w.why.isNotBlank()) Txt(w.why, Modifier.padding(horizontal = 6.dp), 13, color = look.muted)
        SheetRow(R.drawable.ic_paper_plane_tilt, "Send it") { store.decide(w, true) }
        if (w.canAlways) SheetRow(R.drawable.ic_checks_bold, "Send it, and don't ask again for this chat") { store.decide(w, true, true) }
        SheetRow(R.drawable.ic_x, "Don't send it", true) { store.decide(w, false) }
    }
}
