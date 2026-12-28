package app.telelink

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.telelink_core.Act
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Delivery
import uniffi.telelink_core.Doer
import kotlin.math.PI
import kotlin.math.sin

/** What somebody does, as a small picture that moves. Only the picture is drawn again and again, nothing around it. */
@Composable
fun Acting(act: Act, ink: Color, size: Dp = 5.dp) {
    val wide = when (act) { Act.TYPE -> 4.4f; Act.SPEAK -> 3.2f; Act.FILM -> 2f; Act.SEND -> 4f; Act.STICKER -> 4.4f; Act.PLAY -> 4.6f }
    if (!Pace.on || !LocalMotion.current) return Canvas(Modifier.size(size * wide, size * 2.4f)) { moving(act, .12f, ink, size.toPx()) }
    val t = rememberInfiniteTransition().animateFloat(0f, 1f, infiniteRepeatable(tween(1250, easing = LinearEasing), RepeatMode.Restart))
    Canvas(Modifier.size(size * wide, size * 2.4f)) { moving(act, t.value, ink, size.toPx()) }
}

/** Three dots that take turns, for everything that takes a moment. */
@Composable
fun Dots(ink: Color, size: Dp = 5.dp) = Acting(Act.TYPE, ink, size)

/** `t` runs from 0 to 1 again and again, `u` is as wide as one dot. */
private fun DrawScope.moving(act: Act, t: Float, ink: Color, u: Float) {
    val mid = size.height / 2
    fun wave(late: Float) = sin((t - late) * 2 * PI.toFloat())
    fun bar(x: Float, w: Float, h: Float, c: Color = ink) = drawRoundRect(c, Offset(x, mid - h / 2), Size(w, h), CornerRadius(minOf(w, h) / 2))
    when (act) {
        Act.TYPE -> repeat(3) { i ->
            val up = maxOf(0f, wave(i * .14f))
            drawCircle(ink, u / 2, Offset(u / 2 + i * u * 1.65f, mid + u * .3f - up * u * .7f), .45f + .55f * up)
        }
        Act.SPEAK -> listOf(0f, .3f, .6f, .15f).forEachIndexed { i, late -> bar(i * u * .85f, u * .45f, u * (1.45f + .85f * wave(late))) }
        Act.FILM -> drawCircle(ink, u, Offset(u, mid), .65f + .35f * wave(0f))
        Act.SEND -> {
            bar(0f, size.width, u * .75f, ink.copy(alpha = .28f))
            clipRect { bar(size.width * (1.5f * t - .5f), size.width / 2, u * .75f) }
        }
        // Two eyes that look along the stickers and back.
        Act.STICKER -> repeat(2) { i ->
            val x = u * (1f + i * 2.3f)
            if (t > .94f) bar(x - u * .9f, u * 1.8f, u * .4f)
            else {
                drawOval(ink, Offset(x - u * .9f, mid - u), Size(u * 1.8f, u * 2f), style = Stroke(u * .28f))
                drawCircle(ink, u * .36f, Offset(x + u * .42f * (wave(0f) * 1.6f).coerceIn(-1f, 1f), mid))
            }
        }
        Act.PLAY -> {
            val bite = 70 * (.5f + .5f * wave(0f))
            drawArc(ink, bite / 2, 360 - bite, true, Offset(0f, mid - u), Size(u * 2, u * 2))
            repeat(2) { i -> drawCircle(ink, u * .3f, Offset(u * (2.9f + i * 1.4f) - u * 1.4f * t, mid), if (i == 0) 1 - t else 1f) }
        }
    }
}

/** "Asha is typing" with the picture for it, in the list and at the top of a chat. */
@Composable
fun Activity(c: ChatRow, size: Int) = Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
    Acting(c.act ?: Act.TYPE, look.accent, 4.5.dp)
    Txt(c.activity.orEmpty(), size = size, color = look.accent, lines = 1)
}

private fun first(d: Doer) = d.name.substringBefore(' ')

/** A single person who types needs no words: everybody knows the dots. */
private fun words(chat: ChatRow, all: List<Doer>): String? {
    if (chat.kind == ChatKind.PERSON) return all.last().takeIf { it.act != Act.TYPE }?.words
    val typing = all.filter { it.act == Act.TYPE }
    return when (typing.size) {
        0 -> "${first(all.last())} is ${all.last().words}"
        1 -> "${first(typing[0])} is typing"
        2 -> "${first(typing[0])} and ${first(typing[1])} are typing"
        else -> "${first(typing[0])}, ${first(typing[1])} and ${typing.size - 2} more are typing"
    }
}

/** Whoever does something in the open chat, right over the field for the answer. */
@Composable
fun BusyRow(store: Store, chat: ChatRow) {
    val now = remember(chat) { store.busy(chat.id) }
    var last by remember(chat.id) { mutableStateOf(now) }
    if (now.isNotEmpty()) last = now
    AnimatedVisibility(now.isNotEmpty(), enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
        if (last.isEmpty()) return@AnimatedVisibility
        Row(Modifier.fillMaxWidth().padding(bottom = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            if (chat.kind != ChatKind.PERSON) Faces(last, 28.dp)
            Row(
                Modifier.weight(1f, false).clip(RoundedCornerShape(18.dp, 18.dp, 18.dp, 5.dp)).background(look.solid).padding(horizontal = 14.dp, vertical = 9.dp),
                Arrangement.spacedBy(9.dp), Alignment.CenterVertically,
            ) {
                Acting((last.find { it.act == Act.TYPE } ?: last.last()).act, look.accent, 6.dp)
                words(chat, last)?.let { Txt(it, size = 14, color = look.muted, lines = 1) }
            }
        }
    }
}

/** Up to three faces that cover each other a little. */
@Composable
fun Faces(all: List<Doer>, size: Dp) = Row(horizontalArrangement = Arrangement.spacedBy(-size * .34f)) {
    all.take(3).forEach { Box(Modifier.clip(CircleShape).background(look.solid).padding(1.5.dp)) { Face(it.id, it.name, it.avatar, size) } }
}

/** The ticks of the last message in the list of chats. */
@Composable
fun SentMark(sent: Delivery?) {
    val (icon, what, ink) = when (sent) {
        Delivery.SENDING -> Triple(R.drawable.ic_clock_bold, "Sending", look.muted)
        Delivery.SENT -> Triple(R.drawable.ic_check_bold, "Sent", look.accent)
        Delivery.READ -> Triple(R.drawable.ic_checks_bold, "Read", look.accent)
        Delivery.FAILED -> Triple(R.drawable.ic_warning_circle_bold, "Not sent", look.danger)
        else -> return
    }
    Icon(icon, what, ink, 16.dp)
}

/** "15 Seen" with some of the faces. Nothing if Telegram does not say who has read it. */
@Composable
fun SeenRow(store: Store, m: uniffi.telelink_core.MessageRow, tap: () -> Unit) {
    val seen = store.seen(m)
    val said = when {
        seen == null -> if (store.asksSeen) "Seen\u2026" else return
        seen.at > 0 -> "Seen " + shortTime(seen.at)
        seen.people.isEmpty() -> "Not seen yet"
        else -> "${seen.people.size} Seen"
    }
    SheetRow(R.drawable.ic_checks_bold, said, end = { seen?.people?.takeIf { it.isNotEmpty() }?.let { Faces(it, 25.dp) } }, tap = tap)
}
