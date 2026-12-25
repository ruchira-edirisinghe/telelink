package app.telelink

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.text.format.Formatter
import android.webkit.MimeTypeMap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import java.io.File
import uniffi.telelink_core.Body
import uniffi.telelink_core.Delivery
import uniffi.telelink_core.MessageRow

private val links = Regex("""(https?://|www\.)[^\s<>"]+[^\s<>".,;:!?)\]]|t\.me/[\w/+-]+""", RegexOption.IGNORE_CASE)
private val linksAndCommands = Regex("""${links.pattern}|(?<![\w/<.:])/[a-z][a-z0-9_]{0,31}(@\w{3,32})?(?![\w/])""", RegexOption.IGNORE_CASE)

@Composable
fun RichText(text: String, ink: Color, size: Int = 16, modifier: Modifier = Modifier, command: ((String) -> Unit)? = null) {
    val big = size * LocalTextScale.current
    val shown = remember(text, command != null) {
        buildAnnotatedString {
            var from = 0
            for (m in (if (command == null) links else linksAndCommands).findAll(text)) {
                append(text.substring(from, m.range.first))
                from = m.range.last + 1
                if (m.value[0] == '/') {
                    withLink(LinkAnnotation.Clickable("command", TextLinkStyles(SpanStyle(fontWeight = FontWeight.SemiBold, textDecoration = TextDecoration.Underline))) { command?.invoke(m.value) }) { append(m.value) }
                    continue
                }
                val url = if (m.value.startsWith("http", true)) m.value else "https://${m.value}"
                withLink(LinkAnnotation.Url(url, TextLinkStyles(SpanStyle(textDecoration = TextDecoration.Underline)))) { append(m.value) }
            }
            append(text.substring(from))
        }
    }
    BasicText(shown, modifier, TextStyle(color = ink, fontSize = big.sp, lineHeight = (big * 1.32f).sp, fontFamily = Onest))
}

/** Hands a downloaded file to whichever app can show it. */
fun openFile(context: Context, path: String, mime: String, share: Boolean = false): Boolean = runCatching {
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", File(path))
    val type = mime.ifBlank { MimeTypeMap.getSingleton().getMimeTypeFromExtension(File(path).extension.lowercase()) ?: "*/*" }
    val intent = if (share) Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri) else Intent(Intent.ACTION_VIEW).setDataAndType(uri, type)
    context.startActivity(Intent.createChooser(intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null))
}.isSuccess

private fun view(context: Context, url: String) = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }.isSuccess

/** The only way out for a link: whatever is not a plain web or Telegram address stays in the app. */
fun openLink(context: Context, url: String) = uniffi.telelink_core.safeLink(url)?.let { view(context, it) } == true

/** A bot's button does not say where it leads, so the address is shown first. */
@Composable
fun Leaving(store: Store) {
    val context = LocalContext.current
    var last by remember { mutableStateOf("") }
    store.leaving?.let { last = it }
    val close = { store.leaving = null }
    Sheet(store.leaving != null, close) {
        SheetTitle("Open this link?")
        Txt(last, Modifier.padding(6.dp, 0.dp, 6.dp, 6.dp), weight = FontWeight.Medium)
        Txt("The button did not say where it leads. Open it only if you know the address.", Modifier.padding(6.dp, 0.dp, 6.dp, 6.dp), color = look.muted)
        SheetRow(R.drawable.ic_globe, "Open it") { close(); openLink(context, last) }
        SheetRow(R.drawable.ic_x, "Cancel") { close() }
    }
}

@Composable
fun Bubble(m: MessageRow, follows: Boolean, named: Boolean, store: Store, jump: (Long) -> Unit, menu: () -> Unit) {
    if (m.body == Body.NOTICE) return Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), Alignment.Center) {
        Txt(if (m.sender.isBlank()) m.text else "${m.sender}: ${m.text}", size = 13, color = look.muted)
    }
    // Only a reaction given while the message is on the screen flies.
    val given = remember { m.reactions.filter { it.mine }.map { it.emoji } }
    val haptic = LocalHapticFeedback.current
    val ink = if (m.outgoing) look.onMine else look.text
    val quiet = if (m.outgoing) look.mineMuted else look.muted
    val corner = store.pref("corners").toIntOrNull() ?: 20
    val tight = minOf(8, corner)
    // The corner beside the sender tightens when bubbles follow each other.
    val near = (if (follows) tight else corner).dp
    val shape = if (m.outgoing) RoundedCornerShape(corner.dp, near, tight.dp, corner.dp) else RoundedCornerShape(near, corner.dp, corner.dp, tight.dp)
    val bare = m.body == Body.STICKER || m.body == Body.VIDEO_NOTE
    val picture = m.body == Body.PHOTO || m.body == Body.VIDEO || m.body == Body.GIF
    val heart = store.page("stickers")?.sections?.firstOrNull()?.rows?.firstOrNull()?.kind?.let { (it as? uniffi.telelink_core.RowKind.Choice)?.selected }.orEmpty().ifEmpty { "❤" }
    Column(Modifier.fillMaxWidth().padding(top = if (follows) 3.dp else 10.dp), horizontalAlignment = if (m.outgoing) Alignment.End else Alignment.Start) {
        Column(
            Modifier.widthIn(max = 310.dp).width(IntrinsicSize.Max).clip(shape).background(if (bare) Color.Transparent else if (m.outgoing) look.mine else look.theirs)
                .combinedClickable(
                    onLongClickLabel = "Message options", onDoubleClick = { store.react(m, heart) },
                    onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); menu() },
                ) { tapped(m, store) },
        ) {
            val side = Modifier.padding(horizontal = 14.dp)
            if ((named && !m.outgoing) || m.forwarded != null || m.reply != null) Column(side.padding(top = 9.dp), Arrangement.spacedBy(5.dp)) {
                if (named && !m.outgoing) Txt(m.sender, size = 13, weight = FontWeight.SemiBold, color = look.accent)
                m.forwarded?.let { Txt("Forwarded from $it", size = 13, weight = FontWeight.Medium, color = quiet) }
                m.reply?.let { r ->
                    Column(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(quiet.copy(alpha = .18f)).clickable { jump(r.messageId) }.padding(10.dp, 6.dp),
                    ) {
                        Txt(r.sender.ifBlank { "Reply" }, size = 13, weight = FontWeight.SemiBold, color = ink, lines = 1)
                        Txt(r.text, size = 14, color = quiet, lines = 1)
                    }
                }
            }
            when (m.body) {
                Body.PHOTO, Body.VIDEO, Body.GIF -> Preview(m, store)
                Body.STICKER -> m.media?.let { s -> StickerView(s.path, s.thumb, s.mime, "${s.name} Sticker", Modifier.size(170.dp)) }
                Body.VIDEO_NOTE -> RoundVideo(m, store)
                Body.VOICE -> Voice(m, store, ink, quiet, side.padding(top = 9.dp))
                Body.AUDIO, Body.FILE -> FileRow(m, store, ink, quiet, side.padding(top = 10.dp))
                Body.LOCATION -> Place(m, ink, quiet, side.padding(top = 10.dp))
                Body.CONTACT -> Row(side.padding(top = 10.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                    val c = m.media ?: return@Row
                    Face(c.userId, c.name, null, 44.dp)
                    Column { Txt(c.name, size = 16, weight = FontWeight.SemiBold, color = ink, lines = 1); Txt(c.detail, size = 14, color = quiet, lines = 1) }
                }
                Body.POLL -> Ballot(m, store, ink, quiet, side.padding(top = 10.dp))
                Body.CALL -> Row(side.padding(top = 10.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    Icon(if (m.text.contains("video", true)) R.drawable.ic_video_camera_fill else R.drawable.ic_phone_fill, null, ink, 20.dp)
                    Txt(if (m.seconds > 0u) "${m.text}, ${length(m.seconds)}" else m.text, size = 16, color = ink)
                }
                else -> {}
            }
            if (m.text.isNotBlank() && m.body !in setOf(Body.POLL, Body.CALL)) {
                // One to three emoji stand on their own, larger.
                val big = m.body == Body.TEXT && m.text.length <= 12 && m.text.codePoints().allMatch { it > 0x2190 && !Character.isLetter(it) || it == 0x200D || it == 0xFE0F }
                RichText(m.text, ink, if (big) 40 else 16, side.padding(top = if (picture) 8.dp else 9.dp), if (store.commands.isEmpty()) null else { c -> store.send(uniffi.telelink_core.Outgoing.Text(c)) })
            }
            m.link?.let { l ->
                if (l.title.isNotBlank() || l.text.isNotBlank()) Column(
                    side.padding(top = 7.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(quiet.copy(alpha = .16f)).clickable { store.article = l.url }.padding(12.dp, 9.dp),
                    Arrangement.spacedBy(2.dp),
                ) {
                    if (l.site.isNotBlank()) Txt(l.site, size = 13, weight = FontWeight.SemiBold, color = quiet, lines = 1)
                    if (l.title.isNotBlank()) Txt(l.title, size = 15, weight = FontWeight.SemiBold, color = ink, lines = 3)
                    if (l.text.isNotBlank()) Txt(l.text, size = 14, color = ink, lines = 4)
                    if (l.article) Txt("Read here", Modifier.padding(top = 4.dp), 14, FontWeight.SemiBold, if (m.outgoing) ink else look.accent)
                }
            }
            Row(
                Modifier.align(Alignment.End).padding(start = 14.dp, end = 12.dp, top = 3.dp, bottom = 8.dp)
                    .then(if (bare) Modifier.clip(CircleShape).background(look.solid).padding(9.dp, 3.dp) else Modifier),
                Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
            ) {
                val faint = if (bare) look.muted else quiet
                if (m.edited) Txt("Edited", size = 12, color = faint)
                Txt(clock(m.time), size = 12, color = faint)
                when (m.delivery) {
                    Delivery.SENDING -> Icon(R.drawable.ic_clock_bold, "Sending", faint, 14.dp)
                    Delivery.SENT -> Icon(R.drawable.ic_check_bold, "Sent", faint, 14.dp)
                    Delivery.READ -> Icon(R.drawable.ic_checks_bold, "Read", if (bare) look.accent else Color(0xFF7FDDD1), 15.dp)
                    Delivery.FAILED -> Icon(R.drawable.ic_warning_circle_bold, "Not sent", if (bare) look.danger else look.unread, 15.dp)
                    Delivery.RECEIVED -> {}
                }
            }
        }
        m.buttons.forEach { row -> Row(Modifier.widthIn(max = 330.dp).fillMaxWidth().padding(top = 5.dp), Arrangement.spacedBy(5.dp)) {
            row.forEach { b -> Box(
                Modifier.weight(1f).clip(RoundedCornerShape(14.dp)).background(look.solid).clickable(role = Role.Button) { store.press(m, b) }.heightIn(min = 46.dp).padding(10.dp, 8.dp), Alignment.Center,
            ) { Txt(b.text, weight = FontWeight.SemiBold, color = look.accent, lines = 2, align = androidx.compose.ui.text.style.TextAlign.Center) } }
        } }
        if (m.reactions.isNotEmpty()) FlowRow(Modifier.padding(top = 4.dp), Arrangement.spacedBy(5.dp), Arrangement.spacedBy(5.dp)) {
            m.reactions.forEach { r ->
                Burst(r.emoji, r.mine, r.emoji in given)
                Row(
                    Modifier.arrivePop().bump(r.count).clip(CircleShape).background(if (r.mine) look.accent else look.solid).clickable { store.react(m, r.emoji) }.padding(10.dp, 5.dp),
                    Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
                ) {
                    Txt(r.emoji, size = 14)
                    Txt("${r.count}", size = 13, weight = FontWeight.SemiBold, color = if (r.mine) look.onAccent else look.text)
                }
            }
        }
    }
}

private fun tapped(m: MessageRow, store: Store) {
    val media = m.media ?: return
    when (m.body) {
        Body.PHOTO, Body.VIDEO, Body.GIF -> {
            if (media.path == null && !media.active) store.download(media.file)
            // Your own disappearing picture is not shown again, like in every Telegram app.
            if (!m.once || !m.outgoing) store.viewing = m
        }
        Body.CONTACT -> if (media.userId != 0L) store.openPerson(media.userId)
        else -> {}
    }
}

@Composable
private fun Preview(m: MessageRow, store: Store) {
    val media = m.media
    val ratio = if (media != null && media.width > 0u && media.height > 0u) (media.width.toFloat() / media.height.toFloat()).coerceIn(.62f, 1.9f) else 1.25f
    Box(Modifier.width(300.dp).aspectRatio(ratio).background(look.muted.copy(alpha = .22f)), Alignment.Center) {
        if (m.once) {
            Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Brush.linearGradient(listOf(look.sea, look.accent.copy(alpha = .5f), look.sand))))
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(9.dp)) {
                Box(Modifier.breathe(.05f)) { Disc(R.drawable.ic_fire_fill, "Disappears after it was opened") }
                Txt(if (m.outgoing) "Sent to be seen once" else "Tap to see it once", Modifier.clip(CircleShape).background(Color(0x99000000)).padding(12.dp, 5.dp), 13, FontWeight.Medium, Color.White)
            }
            return@Box
        }
        Picture(media?.thumb, null, Modifier.fillMaxSize(), 320)
        val path = media?.path
        when {
            m.body == Body.PHOTO -> Picture(path, m.text.ifBlank { "Photo" }, Modifier.fillMaxSize())
            m.body == Body.GIF && path != null && LocalMotion.current && store.pref("autoplay") == "1" -> Clip(path)
        }
        if (media == null || (path == null && media.file == 0L)) Icon(R.drawable.ic_image_fill, "Photo", look.muted, 40.dp)
        else if (media.active && path == null) Progress(media.moved, media.size)
        else if (m.body == Body.VIDEO) Disc(R.drawable.ic_play_fill, "Play")
        else if (path == null && m.body == Body.PHOTO) Disc(R.drawable.ic_download_simple, "Download")
        if (m.body == Body.VIDEO) Txt(
            length(m.seconds), Modifier.align(Alignment.TopStart).padding(9.dp).clip(CircleShape).background(Color(0x99000000)).padding(8.dp, 3.dp), 12, FontWeight.Medium, Color.White,
        )
    }
}

@Composable
private fun Disc(icon: Int, label: String) = Box(Modifier.size(56.dp).clip(CircleShape).background(Color(0x99000000)), Alignment.Center) { Icon(icon, label, Color.White, 26.dp) }

@Composable
fun Progress(moved: Long, size: Long, ink: Color = Color.White, back: Color = Color(0x99000000)) {
    val part = if (size > 0) (moved.toFloat() / size).coerceIn(.04f, 1f) else .1f
    Canvas(Modifier.size(50.dp).clip(CircleShape).background(back).semantics { contentDescription = "${(part * 100).toInt()} percent" }) {
        val w = 3.dp.toPx()
        drawArc(ink, -90f, 360 * part, false, Offset(w * 2.5f, w * 2.5f), Size(inner(this.size.width, w), inner(this.size.height, w)), style = androidx.compose.ui.graphics.drawscope.Stroke(w, cap = androidx.compose.ui.graphics.StrokeCap.Round))
    }
}

private fun inner(full: Float, w: Float) = full - w * 5

@Composable
private fun RoundVideo(m: MessageRow, store: Store) {
    val media = m.media ?: return
    var sound by remember { mutableStateOf(false) }
    Box(Modifier.size(220.dp).clip(CircleShape).background(look.muted.copy(alpha = .3f)).clickable { if (media.path == null) store.download(media.file) else { sound = !sound; if (sound) store.opened(m) } }, Alignment.Center) {
        Picture(media.thumb, "Video message", Modifier.fillMaxSize(), 320)
        val path = media.path
        if (path != null) androidx.compose.runtime.key(sound) { Clip(path, sound = sound) { sound = false } }
        else if (media.active) Progress(media.moved, media.size) else Disc(R.drawable.ic_play_fill, "Play")
    }
}

/** The round button in front of a file: download, progress, play or open. */
@Composable
private fun Handle(m: MessageRow, icon: Int, label: String, ink: Color, tap: () -> Unit) {
    val back = if (m.outgoing) ink.copy(alpha = .2f) else look.accent.copy(alpha = .16f)
    val tone = if (m.outgoing) ink else look.accent
    val media = m.media
    if (media != null && media.active) Progress(media.moved, media.size, tone, back)
    else Box(Modifier.size(50.dp).clip(CircleShape).background(back).clickable(role = Role.Button, onClickLabel = label, onClick = tap), Alignment.Center) { Icon(icon, label, tone, 23.dp) }
}

@Composable
fun Voice(m: MessageRow, store: Store, ink: Color, quiet: Color, modifier: Modifier) {
    val path = m.media?.path
    val mine = path != null && Player.path == path
    val bars = m.media?.waveform ?: ByteArray(0)
    Row(modifier, Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
        Handle(m, if (mine && Player.playing) R.drawable.ic_pause_fill else R.drawable.ic_play_fill, if (mine && Player.playing) "Pause" else "Play voice message", ink) {
            if (path != null) { if (!mine) store.opened(m); Player.toggle(path) } else if ((m.media?.file ?: 0L) != 0L) store.download(m.media!!.file)
        }
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Canvas(Modifier.size(160.dp, 28.dp).pointerInput(path) { detectTapGestures { if (mine) Player.seek(it.x / size.width) } }) {
                val step = 5.dp.toPx()
                val n = (size.width / step).toInt()
                val most = (bars.maxOrNull() ?: 1).toInt().coerceAtLeast(1)
                repeat(n) { i ->
                    val v = if (bars.isEmpty()) .2f else bars[i * bars.size / n].toFloat() / most
                    val h = size.height * (.12f + .88f * v)
                    val on = mine && i.toFloat() / n <= Player.place
                    drawRoundRect(if (on) ink else quiet.copy(alpha = .75f), Offset(i * step, (size.height - h) / 2), Size(3.dp.toPx(), h), CornerRadius(2.dp.toPx()))
                }
            }
            Txt(length(if (mine) (m.seconds.toFloat() * Player.place).toUInt() else m.seconds), size = 13, color = quiet)
        }
        if (mine) Box(Modifier.clip(CircleShape).background(quiet.copy(alpha = .25f)).clickable { Player.faster() }.padding(10.dp, 6.dp)) {
            Txt("${if (Player.speed == 1.5f) "1.5" else Player.speed.toInt()}x", size = 13, weight = FontWeight.SemiBold, color = ink)
        }
    }
}

@Composable
fun FileRow(m: MessageRow, store: Store, ink: Color, quiet: Color, modifier: Modifier) {
    val context = LocalContext.current
    val media = m.media ?: return
    val path = media.path
    val song = m.body == Body.AUDIO
    val playing = song && path != null && Player.path == path && Player.playing
    Row(modifier, Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
        val icon = when {
            playing -> R.drawable.ic_pause_fill
            song -> R.drawable.ic_play_fill
            path == null -> R.drawable.ic_download_simple
            else -> R.drawable.ic_file_fill
        }
        Handle(m, icon, if (song) "Play" else if (path == null) "Download" else "Open", ink) {
            when {
                path == null -> if (media.file != 0L) store.download(media.file)
                song -> Player.toggle(path)
                !openFile(context, path, media.mime) -> store.problem = "No app on this phone can open that file."
            }
        }
        Column(Modifier.widthIn(max = 200.dp)) {
            Txt(media.name.ifBlank { "File" }, size = 16, weight = FontWeight.SemiBold, color = ink, lines = 2)
            val size = if (media.size > 0) Formatter.formatShortFileSize(context, media.size) else null
            Txt(listOfNotNull(media.detail.ifBlank { null }, if (song) length(m.seconds) else null, size).joinToString(", "), size = 13, color = quiet, lines = 1)
        }
    }
}

@Composable
private fun Place(m: MessageRow, ink: Color, quiet: Color, modifier: Modifier) {
    val context = LocalContext.current
    val p = m.media ?: return
    val at = "${p.latitude},${p.longitude}"
    Row(
        modifier.clickable(role = Role.Button) { if (!view(context, "geo:$at?q=$at(${Uri.encode(p.name.ifBlank { "Location" })})")) openLink(context, "https://www.openstreetmap.org/?mlat=${p.latitude}&mlon=${p.longitude}#map=16/${p.latitude}/${p.longitude}") },
        Arrangement.spacedBy(11.dp), Alignment.CenterVertically,
    ) {
        Box(Modifier.size(50.dp).clip(CircleShape).background(if (m.outgoing) ink.copy(alpha = .2f) else look.accent.copy(alpha = .16f)), Alignment.Center) {
            Icon(R.drawable.ic_map_pin_fill, null, if (m.outgoing) ink else look.accent, 24.dp)
        }
        Column {
            Txt(p.name.ifBlank { "Location" }, size = 16, weight = FontWeight.SemiBold, color = ink, lines = 1)
            Txt(p.detail.ifBlank { "Open in maps" }, size = 13, color = quiet, lines = 1)
        }
    }
}

@Composable
private fun Ballot(m: MessageRow, store: Store, ink: Color, quiet: Color, modifier: Modifier) {
    val poll = m.poll ?: return
    val voted = poll.options.any { it.chosen }
    val picks = remember(m.id) { mutableStateListOf<Int>() }
    Column(modifier.widthIn(min = 230.dp), Arrangement.spacedBy(8.dp)) {
        Txt(poll.question, size = 16, weight = FontWeight.SemiBold, color = ink)
        poll.options.forEachIndexed { i, o ->
            val on = o.chosen || i in picks
            Box(
                Modifier.fillMaxWidth().height(IntrinsicSize.Min).clip(RoundedCornerShape(13.dp)).background(quiet.copy(alpha = .16f))
                    .clickable(!poll.closed && !voted, role = if (poll.multiple) Role.Checkbox else Role.RadioButton) {
                        if (!poll.multiple) store.vote(m, listOf(i)) else if (!picks.remove(i)) picks += i
                    },
            ) {
                if (voted || poll.closed) Box(Modifier.fillMaxHeight().fillMaxWidth(o.percent.toFloat() / 100f).background(quiet.copy(alpha = .3f)))
                Row(Modifier.padding(12.dp, 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    if (on) Icon(R.drawable.ic_check_bold, "Chosen", ink, 15.dp)
                    Txt(o.text, Modifier.weight(1f), 15, color = ink)
                    if (voted || poll.closed) Txt("${o.percent}%", size = 14, weight = FontWeight.SemiBold, color = ink)
                }
            }
        }
        val count = if (poll.voters == 1u) "1 vote" else "${poll.voters} votes"
        if (poll.multiple && picks.isNotEmpty() && !voted) Txt("Vote", Modifier.clip(CircleShape).clickable { store.vote(m, picks.toList()); picks.clear() }.padding(8.dp), 15, FontWeight.SemiBold, ink)
        else if (voted && !poll.closed) Txt("$count. Take back my vote", Modifier.clickable { store.vote(m, emptyList()) }, 13, color = quiet)
        else Txt(if (poll.closed) "$count, closed" else count, size = 13, color = quiet)
    }
}
