package app.telelink

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.text.format.Formatter
import android.webkit.MimeTypeMap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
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
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.text
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import java.io.File
import kotlinx.coroutines.launch
import uniffi.telelink_core.Body
import uniffi.telelink_core.Delivery
import uniffi.telelink_core.Mark
import uniffi.telelink_core.MessageRow

private val links = Regex("""(https?://|www\.)[^\s<>"]+[^\s<>".,;:!?)\]]|t\.me/[\w/+-]+""", RegexOption.IGNORE_CASE)
private val linksAndCommands = Regex("""${links.pattern}|(?<![\w/<.:])/[a-z][a-z0-9_]{0,31}(@\w{3,32})?(?![\w/])""", RegexOption.IGNORE_CASE)

@Composable
fun RichText(text: String, ink: Color, size: Int = 16, modifier: Modifier = Modifier, laid: (androidx.compose.ui.text.TextLayoutResult) -> Unit = {}, command: ((String) -> Unit)? = null) {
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
    BasicText(shown, modifier, TextStyle(color = ink, fontSize = big.sp, lineHeight = (big * 1.32f).sp, fontFamily = type), onTextLayout = laid)
}

/** What a word like @name or #tag does is said by Telegram; web addresses it did not mark are found here. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Said(store: Store, m: MessageRow, ink: Color, lively: Color, size: Int, still: Boolean, modifier: Modifier = Modifier, laid: (androidx.compose.ui.text.TextLayoutResult) -> Unit = {}) {
    val text = m.text
    val big = size * LocalTextScale.current
    val bare = uncovered(store, m.chatId, m.id)
    val covers = remember(m.spans) { m.spans.filter { it.mark is Mark.Spoiler }.map { it.start.toInt() to it.end.toInt().coerceAtMost(text.length) } }
    val hidden = covers.isNotEmpty() && bare < 1f
    var finger by remember { mutableStateOf(Offset.Zero) }
    var layout by remember { mutableStateOf<androidx.compose.ui.text.TextLayoutResult?>(null) }
    /** Where pictures stand: from, to, the emoji or its number, and what it looks like in letters. */
    val pictures = remember(text, m.spans, store.pref("art")) {
        val own = m.spans.mapNotNull { s -> (s.mark as? Mark.Emoji)?.let { Spot(s.start.toInt(), s.end.toInt().coerceAtMost(text.length), it.id.toString()) } }
        val found = if (text.none { it.code > 0x2000 || it.code == 0xA9 || it.code == 0xAE }) emptyList() else uniffi.telelink_core.emojiIn(text).map { Spot(it.start.toInt(), it.end.toInt(), it.text) }
        (own + found.filter { f -> own.none { it.from < f.to && f.from < it.to } }).filter { it.from < it.to }.sortedBy { it.from }
    }
    val arts = pictures.map { store.art(it.key) != null || hidden && covers.any { c -> c.first < it.to && it.from < c.second } }
    val covered = hidden && bare < .5f
    val shown = remember(text, m.spans, arts, covered, hidden, store.commands, lively, still) {
        buildAnnotatedString {
            var at = 0
            pictures.forEachIndexed { i, p ->
                if (!arts[i]) return@forEachIndexed
                append(text.substring(at, p.from))
                appendInlineContent("$i", text.substring(p.from, p.to))
                at = p.to
            }
            append(text.substring(at))
            fun under(a: Int, b: Int) = hidden && covers.any { it.first < b && a < it.second }
            val taken = mutableListOf<Pair<Int, Int>>()
            fun act(a: Int, b: Int, style: SpanStyle, tag: String, tap: () -> Unit) {
                if (under(a, b)) return
                addStyle(style, a, b)
                if (still) return
                addLink(LinkAnnotation.Clickable(tag, TextLinkStyles(style)) { tap() }, a, b)
                taken += a to b
            }
            val name = SpanStyle(lively, fontWeight = FontWeight.SemiBold, background = lively.copy(alpha = .15f))
            val link = SpanStyle(lively, textDecoration = TextDecoration.Underline)
            for (s in m.spans) {
                val (a, b) = s.start.toInt() to s.end.toInt().coerceAtMost(text.length)
                if (a >= b) continue
                val said = text.substring(a, b)
                when (val k = s.mark) {
                    is Mark.Bold -> addStyle(SpanStyle(fontWeight = FontWeight.Bold), a, b)
                    is Mark.Italic -> addStyle(SpanStyle(fontStyle = androidx.compose.ui.text.font.FontStyle.Italic), a, b)
                    is Mark.Underline -> if (!under(a, b)) addStyle(SpanStyle(textDecoration = TextDecoration.Underline), a, b)
                    is Mark.Strike -> if (!under(a, b)) addStyle(SpanStyle(textDecoration = TextDecoration.LineThrough), a, b)
                    is Mark.Quote -> addStyle(SpanStyle(fontStyle = androidx.compose.ui.text.font.FontStyle.Italic, background = ink.copy(alpha = .08f)), a, b)
                    is Mark.Code, is Mark.Block -> act(a, b, SpanStyle(background = ink.copy(alpha = .12f)), "code") { store.copy(said) }
                    is Mark.Link -> act(a, b, link, "link") { store.openLink(k.url, said) }
                    is Mark.Name -> act(a, b, name, "name") { store.openName(k.name) }
                    is Mark.Person -> act(a, b, name, "person") { store.card("person/${k.userId}") }
                    is Mark.Hashtag -> act(a, b, SpanStyle(lively, fontWeight = FontWeight.Medium), "tag") { store.seeking = said }
                    is Mark.Command -> act(a, b, SpanStyle(lively, fontWeight = FontWeight.Medium), "command") { store.send(uniffi.telelink_core.Outgoing.Text(said)) }
                    is Mark.Spoiler, is Mark.Emoji -> {}
                }
            }
            for (f in (if (store.commands.isEmpty()) links else linksAndCommands).findAll(text)) {
                val (a, b) = f.range.first to f.range.last + 1
                if (taken.any { it.first < b && a < it.second }) continue
                if (f.value[0] == '/') act(a, b, link, "command") { store.send(uniffi.telelink_core.Outgoing.Text(f.value)) }
                else act(a, b, link, "link") { store.openLink(if (f.value.startsWith("http", true)) f.value else "https://${f.value}", f.value) }
            }
            if (hidden) covers.forEach { (a, b) ->
                if (a >= b) return@forEach
                addStyle(SpanStyle(ink.copy(alpha = bare), background = Color.Transparent), a, b)
                if (!still) addLink(LinkAnnotation.Clickable("bare") { store.bared[m.chatId to m.id] = finger }, a, b)
            }
        }
    }
    val room = 1.25.em
    val few = pictures.size < 13
    val inside = pictures.mapIndexedNotNull { i, p ->
        if (!arts[i]) return@mapIndexedNotNull null
        "$i" to InlineTextContent(Placeholder(room, room, PlaceholderVerticalAlign.TextCenter)) { plain ->
            if (!(covered && covers.any { it.first < p.to && p.from < it.second })) Emoji(store, p.key, plain, with(androidx.compose.ui.platform.LocalDensity.current) { (big * 1.25f).sp.toDp() }, moving = few && p.key.toLongOrNull() != null, ink = ink)
        }
    }.toMap()
    val moving = LocalMotion.current
    Beat.Use(hidden && moving)
    val dusty = if (covers.isEmpty()) Modifier else Modifier.pointerInput(Unit) {
        awaitPointerEventScope { while (true) awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial).changes.firstOrNull()?.let { if (it.pressed && !it.previousPressed) finger = it.position } }
    }.drawWithContent {
        drawContent()
        val l = layout ?: return@drawWithContent
        if (hidden) dust(covers.flatMap { (a, b) -> l.areas(a, b) }, ink, if (moving) Beat.time % 1_000_000 / 1000f else .4f, 5.5f, store.bared[m.chatId to m.id], bare)
    }
    // A screen reader must not say what the eyes don't see.
    val told = if (!covered) Modifier else Modifier.clearAndSetSemantics {
        this.text = androidx.compose.ui.text.AnnotatedString(hush(m).replace(blocks, "hidden words"))
        if (!still) onClick("Show the hidden words") { store.bared[m.chatId to m.id] = Offset.Zero; true }
    }
    BasicText(shown, modifier.then(dusty).then(told), TextStyle(color = ink, fontSize = big.sp, lineHeight = (big * 1.32f).sp, fontFamily = type), onTextLayout = { layout = it; laid(it) }, inlineContent = inside)
}

private val blocks = Regex("▒+")

/** The text with its hidden words covered. */
fun hush(m: MessageRow): String = uniffi.telelink_core.veiled(m.text, m.spans)

private data class Spot(val from: Int, val to: Int, val key: String)

/** 1,250 as "1.2K". */
fun many(n: UInt): String = when { n < 1000u -> "$n"; n < 1_000_000u -> "${n / 100u / 10u}.${n / 100u % 10u}K".replace(".0K", "K"); else -> "${n / 100_000u / 10u}.${n / 100_000u % 10u}M".replace(".0M", "M") }

/** The colour of a name. People have one of Telegram's seven. */
@Composable
fun nameInk(id: Long, accent: Int): Color = tagInk(intArrayOf(5, 6, 3, 2, 4, 0, 1)[Math.floorMod(if (id > 0) accent.toLong() else id, 7L).toInt()])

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

/** Whether two messages belong together: same person, same day, nothing in between. */
fun joined(older: MessageRow?, m: MessageRow?): Boolean =
    older != null && m != null && older.outgoing == m.outgoing && older.senderId == m.senderId && older.sender == m.sender &&
        older.body != Body.NOTICE && m.body != Body.NOTICE && day(older.time) == day(m.time)

private val TAIL = 7.dp

/**
 * The bubble itself: round corners, tighter ones where bubbles of one person meet, and a tail under the last of them.
 * Drawn as one shape instead of cut out, which old phones do much faster.
 */
private fun Modifier.bubble(fill: Brush, right: Boolean, corner: Dp, follows: Boolean, tail: Boolean) = drawWithCache {
    val (w, h) = size.width to size.height
    val c = corner.toPx().coerceAtMost(minOf(w, h) / 2)
    val tight = minOf(6.dp.toPx(), c)
    val near = if (follows) tight else c
    val t = TAIL.toPx()
    val shape = Path().apply {
        moveTo(c, 0f)
        lineTo(w - near, 0f)
        quadraticTo(w, 0f, w, near)
        if (tail) {
            lineTo(w, h - minOf(16.dp.toPx(), h / 2))
            cubicTo(w, h - 6.dp.toPx(), w + t * .35f, h - 2.dp.toPx(), w + t, h - .5.dp.toPx())
            cubicTo(w + t * .2f, h + .5.dp.toPx(), w - t * .7f, h - .5.dp.toPx(), w - t * 1.3f, h - 2.5.dp.toPx())
            quadraticTo(w - t * 2, h, w - t * 3, h)
        } else {
            lineTo(w, h - tight)
            quadraticTo(w, h, w - tight, h)
        }
        lineTo(c, h)
        quadraticTo(0f, h, 0f, h - c)
        lineTo(0f, c)
        quadraticTo(0f, 0f, c, 0f)
        close()
    }
    onDrawBehind {
        scale(if (right) 1f else -1f, 1f) {
            translate(top = 1.dp.toPx()) { drawPath(shape, Color.Black.copy(alpha = .13f)) }
            drawPath(shape, fill)
        }
    }
}

/** Puts the time behind the last word if there is room, and under the text if not. */
@Composable
private fun WithTime(modifier: Modifier, text: @Composable ((androidx.compose.ui.text.TextLayoutResult) -> Unit) -> Unit, time: @Composable () -> Unit) {
    val laid = remember { arrayOfNulls<androidx.compose.ui.text.TextLayoutResult>(1) }
    androidx.compose.ui.layout.Layout({ text { laid[0] = it }; time() }, modifier) { (words, stamp), limits ->
        val free = limits.copy(minWidth = 0, minHeight = 0)
        val s = stamp.measure(free)
        val w = words.measure(free)
        val end = laid[0]?.let { kotlin.math.ceil(it.getLineRight(it.lineCount - 1)).toInt().coerceAtMost(w.width) } ?: w.width
        val beside = end + 9.dp.roundToPx() + s.width
        val fits = beside <= limits.maxWidth
        val wide = (if (fits) maxOf(w.width, beside) else limits.maxWidth).coerceAtLeast(limits.minWidth)
        val tall = if (fits) maxOf(w.height, s.height) + 1.dp.roundToPx() else w.height + s.height
        layout(wide, tall) { w.place(0, 0); s.place(wide - s.width, tall - s.height) }
    }
}

@Composable
private fun Stamp(m: MessageRow, faint: Color, read: Color, failed: Color, modifier: Modifier = Modifier) = Row(modifier, Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
    if (m.effect != 0L) Icon(R.drawable.ic_sparkle, "Sent with an effect", faint, 14.dp)
    if (m.pinned) Icon(R.drawable.ic_push_pin_fill, "Pinned", faint, 12.dp)
    if (m.views > 0u) { Icon(R.drawable.ic_eye, "Seen by", faint, 14.dp); Txt(many(m.views), size = 12, color = faint) }
    if (m.signature.isNotBlank()) Txt(m.signature, Modifier.widthIn(max = 110.dp), size = 12, color = faint, lines = 1)
    if (m.edited) Txt("edited", size = 12, color = faint)
    Txt(clock(m.time), size = 12, color = faint)
    when (m.delivery) {
        Delivery.SENDING -> Icon(R.drawable.ic_clock_bold, "Sending", faint, 14.dp)
        Delivery.SENT -> Icon(R.drawable.ic_check_bold, "Sent", faint, 14.dp)
        Delivery.READ -> Icon(R.drawable.ic_checks_bold, "Read", read, 15.dp)
        Delivery.FAILED -> Icon(R.drawable.ic_warning_circle_bold, "Not sent", failed, 15.dp)
        Delivery.RECEIVED -> {}
    }
}

/**
 * One message. `follows` says the one above is by the same person, `ends` that the one below is not. In a group the last
 * one carries the picture of who wrote it. `still` is for looking only.
 */
@Composable
fun Bubble(
    m: MessageRow, follows: Boolean, ends: Boolean, group: Boolean, store: Store, still: Boolean = false, album: List<MessageRow> = emptyList(),
    jump: (Long) -> Unit = {}, reply: (MessageRow) -> Unit = {}, share: (MessageRow) -> Unit = {}, menu: (MessageRow) -> Unit = {},
) {
    if (m.body == Body.NOTICE) return Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), Alignment.Center) {
        Txt(if (m.sender.isBlank()) m.text else "${m.sender}: ${m.text}", Modifier.clip(CircleShape).background(look.solid.copy(alpha = .8f)).padding(12.dp, 5.dp), size = 13, color = look.muted, align = androidx.compose.ui.text.style.TextAlign.Center)
    }
    val plain = store.pref("bubbles") == "0"
    val haptic = LocalHapticFeedback.current
    // Set right away while the finger moves. Steps that wait for their turn could come after it has left, and stop the way back.
    var pull by remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    var back by remember { mutableStateOf<kotlinx.coroutines.Job?>(null) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val most = with(androidx.compose.ui.platform.LocalDensity.current) { 72.dp.toPx() }
    val swipe = if (still) Modifier else Modifier.draggable(
        androidx.compose.foundation.gestures.rememberDraggableState { d ->
            val was = pull
            // It gets heavier the further it goes.
            val now = (was + d * (1f - (-was / most) * .6f)).coerceIn(-most, 0f)
            if (was > -most * .7f && now <= -most * .7f) haptic.performHapticFeedback(HapticFeedbackType.ContextClick)
            pull = now
        },
        Orientation.Horizontal,
        onDragStarted = { back?.cancel() },
        onDragStopped = {
            if (pull <= -most * .7f) reply(m)
            back = scope.launch { androidx.compose.animation.core.animate(pull, 0f, animationSpec = androidx.compose.animation.core.spring(.7f, 500f)) { now, _ -> pull = now } }
        },
    )
    Box(Modifier.fillMaxWidth().then(swipe)) {
        if (pull < 0f) Box(
            Modifier.align(Alignment.CenterEnd).graphicsLayer { val s = (-pull / (most * .7f)).coerceIn(0f, 1f); scaleX = s; scaleY = s; alpha = s }
                .size(34.dp).clip(CircleShape).background(look.solid), Alignment.Center,
        ) { Icon(R.drawable.ic_arrow_bend_up_left, null, look.accent, 18.dp) }
        Row(
            Modifier.fillMaxWidth().graphicsLayer { translationX = pull }.padding(top = if (follows) 3.dp else 9.dp)
                // Without bubbles every message still lies on a card of its own, or light looks would run together.
                .then(if (plain) Modifier.resting(RoundedCornerShape(18.dp)).then(if (m.outgoing) Modifier.background(look.accent.copy(alpha = if (look.dark) .2f else .13f)) else Modifier).padding(10.dp, 7.dp) else Modifier),
            verticalAlignment = if (plain) Alignment.Top else Alignment.Bottom,
        ) {
            if (plain) Box(Modifier.width(48.dp)) {
                if (!follows) Box(Modifier.clip(CircleShape).clickable(!still && !m.outgoing && m.senderId > 0, "About ${m.sender}") { store.card("person/${m.senderId}") }) { if (m.outgoing) Face(store.myId(), store.myName().ifBlank { "You" }, store.myPhoto(), 38.dp) else Face(m.senderId, m.sender.ifBlank { store.open?.title.orEmpty() }, m.face ?: store.open?.avatar.takeIf { !group }, 38.dp) }
            } else if (group && !m.outgoing) Box(Modifier.width(38.dp)) {
                if (ends) Box(Modifier.clip(CircleShape).clickable(!still && m.senderId > 0, "About ${m.sender}") { store.card("person/${m.senderId}") }) { Face(m.senderId, m.sender, m.face, 34.dp) }
            }
            Message(m, follows, ends, group, plain, store, still, album, Modifier.weight(1f), jump, menu)
            if (!still && !plain && !m.outgoing && store.open?.kind == uniffi.telelink_core.ChatKind.CHANNEL && store.open?.protected != true && store.pref("share") == "1")
                Round(R.drawable.ic_arrow_bend_up_right, "Forward this post", Modifier.padding(start = 4.dp, bottom = 26.dp), 38.dp, fill = look.solid) { share(m) }
        }
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun Message(
    m: MessageRow, follows: Boolean, ends: Boolean, group: Boolean, plain: Boolean, store: Store, still: Boolean, album: List<MessageRow>, modifier: Modifier, jump: (Long) -> Unit, menu: (MessageRow) -> Unit,
) {
    // Only a reaction given while the message is on the screen flies.
    val given = remember { m.reactions.filter { it.mine }.map { it.key } }
    val haptic = LocalHapticFeedback.current
    val own = m.outgoing && !plain
    val ink = if (own) look.onMine else look.text
    val quiet = if (own) look.mineMuted else look.muted
    val corner = store.pref("corners").toIntOrNull() ?: 20
    // One emoji by itself is large and moves.
    val lone = m.body == Body.EMOJI && store.pref("big-emoji") == "1"
    val bare = lone || m.body == Body.STICKER || m.body == Body.VIDEO_NOTE
    val picture = m.body == Body.PHOTO || m.body == Body.VIDEO || m.body == Body.GIF
    val heart = store.pref("heart").ifEmpty { "❤" }
    // One to three emoji stand on their own, larger.
    val big = store.pref("big-emoji") == "1" && m.body == Body.TEXT && m.text.isNotEmpty() && m.text.length <= 12 && m.text.codePoints().allMatch { it > 0x2190 && !Character.isLetter(it) || it == 0x200D || it == 0xFE0F }
    val shown = if (plain && m.outgoing) m.copy(outgoing = false) else m
    val read = if (own) look.read else look.accent
    val failed = look.danger.takeIf { !own } ?: look.unread
    Column(modifier, horizontalAlignment = if (own) Alignment.End else Alignment.Start) {
        if (plain && !follows) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
            Txt(if (m.outgoing) "You" else m.sender.ifBlank { store.open?.title.orEmpty() }, Modifier.weight(1f, false), 15, FontWeight.SemiBold, if (m.outgoing) look.accent else nameInk(m.senderId, m.accent), 1)
            Badges(store, m.verified, m.premium, m.status)
            Post(m.role)
        }
        val fill = if (bare || plain) null else if (own) Brush.verticalGradient(listOf(look.mine, look.mineTo)) else SolidColor(look.theirs)
        Column(
            // The tail hangs outside; the space for it is there under every bubble, so their edges line up.
            Modifier.then(if (plain) Modifier else Modifier.padding(start = if (own) 40.dp else TAIL, end = if (own) TAIL else 0.dp))
                .widthIn(max = 320.dp).width(IntrinsicSize.Max)
                .then(if (fill == null) Modifier else Modifier.bubble(fill, own, corner.dp, follows, ends))
                .then(
                    if (still) Modifier else Modifier.combinedClickable(
                        remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null,
                        onLongClickLabel = "Message options", onDoubleClick = { store.react(m, heart) },
                        onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); menu(m) },
                    ) { tapped(m, store) },
                ),
        ) {
            val side = if (plain) Modifier else Modifier.padding(horizontal = 12.dp)
            val named = group && !m.outgoing && !follows && !plain
            if (named || m.forwarded != null || m.reply != null) Column(side.padding(top = 7.dp), Arrangement.spacedBy(4.dp)) {
                if (named) Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
                    Txt(m.sender, Modifier.weight(1f, false), 14, FontWeight.SemiBold, nameInk(m.senderId, m.accent), 1)
                    Badges(store, m.verified, m.premium, m.status, 14.dp)
                    Post(m.role)
                }
                m.forwarded?.let { Txt("Forwarded from $it", Modifier.clip(RoundedCornerShape(6.dp)).clickable(!still && m.origin != 0L) {
                    if (m.origin > 0) store.card("person/${m.origin}") else store.follow(if (m.originMessage != 0L) "at:${m.origin}/${m.originMessage}" else "chat:${m.origin}")
                }, size = 13, weight = FontWeight.Medium, color = quiet) }
                m.reply?.let { r ->
                    Column(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(quiet.copy(alpha = .18f)).clickable(!still) { jump(r.messageId) }.padding(10.dp, 6.dp),
                    ) {
                        Txt(r.sender.ifBlank { "Reply" }, size = 13, weight = FontWeight.SemiBold, color = ink, lines = 1)
                        Hushed(r.text.replace('\n', ' '), size = 14, color = quiet)
                    }
                }
            }
            val worded = m.text.isNotBlank() && !lone && m.body !in setOf(Body.POLL, Body.CALL)
            val above = picture && m.above && worded
            val alone = picture && (!worded || above)
            val lively = if (own) look.onMine else look.accent
            val say: @Composable (Modifier, (androidx.compose.ui.text.TextLayoutResult) -> Unit) -> Unit = { mod, laid -> Said(store, m, ink, lively, if (big) 40 else 16, still, mod, laid) }
            if (above) say(side.padding(top = 6.dp, bottom = 3.dp)) {}
            when (m.body) {
                Body.PHOTO, Body.VIDEO, Body.GIF -> Box(Modifier.padding(if (plain) 0.dp else 3.dp, 3.dp).clip(RoundedCornerShape(maxOf(corner - 3, 4).dp))) {
                    if (album.size > 1) Column(Modifier.width(300.dp), Arrangement.spacedBy(3.dp)) {
                        // Two in a row; an odd one takes a row of its own.
                        val odd = album.size % 2
                        (album.take(odd).map(::listOf) + album.drop(odd).chunked(2)).forEach { row -> Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                            row.forEach { o -> Box(Modifier.weight(1f).combinedClickable(enabled = !still, onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); menu(o) }) { tapped(o, store) }) {
                                Preview(o, store, still, if (row.size == 1) 1.6f else 1f)
                            } }
                        } }
                    } else Preview(m, store, still)
                    if (alone) Box(Modifier.align(Alignment.BottomEnd).padding(7.dp).clip(CircleShape).background(Color(0x99000000)).padding(8.dp, 3.dp)) { Stamp(m, Color.White, Color.White, look.unread) }
                }
                Body.STICKER -> m.media?.let { s ->
                    Box {
                        if (s.plain || s.tone > 0u) s.drawn()?.let { FilmView(it, 170.dp) } else StickerView(s.path, s.thumb, s.mime, "${s.name} Sticker", Modifier.size(170.dp))
                        AtMessage(store, m, 170.dp)
                    }
                }
                Body.EMOJI -> if (lone) Lone(m, store)
                Body.VIDEO_NOTE -> RoundVideo(m, store)
                Body.VOICE -> Voice(shown, store, ink, quiet, side.padding(top = 8.dp))
                Body.AUDIO, Body.FILE -> FileRow(shown, store, ink, quiet, side.padding(top = 9.dp))
                Body.LOCATION -> Place(shown, ink, quiet, side.padding(top = 9.dp))
                Body.CONTACT -> Row(side.padding(top = 9.dp), Arrangement.spacedBy(11.dp), Alignment.CenterVertically) {
                    val c = m.media ?: return@Row
                    Face(c.userId, c.name, null, 44.dp)
                    Column { Txt(c.name, size = 16, weight = FontWeight.SemiBold, color = ink, lines = 1); Txt(c.detail, size = 14, color = quiet, lines = 1) }
                }
                Body.POLL -> Ballot(m, store, ink, quiet, side.padding(top = 9.dp))
                Body.CALL -> Row(side.padding(top = 9.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    Icon(if (m.text.contains("video", true)) R.drawable.ic_video_camera_fill else R.drawable.ic_phone_fill, null, ink, 20.dp)
                    Txt(if (m.seconds > 0u) "${m.text}, ${length(m.seconds)}" else m.text, size = 16, color = ink)
                }
                else -> {}
            }
            val link = m.link?.takeIf { it.title.isNotBlank() || it.text.isNotBlank() }
            val words = worded && !above
            if (words && link == null) WithTime(side.padding(top = if (picture) 4.dp else 6.dp, bottom = 6.dp), { laid -> say(Modifier, laid) }) { Stamp(m, quiet, read, failed) }
            else if (words) say(side.padding(top = if (picture) 4.dp else 6.dp)) {}
            link?.let { l ->
                Column(
                    side.padding(top = 7.dp).fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(quiet.copy(alpha = .16f)).clickable(!still) { if (l.article) store.article = l.url else store.openLink(l.url, "") }.padding(12.dp, 9.dp),
                    Arrangement.spacedBy(2.dp),
                ) {
                    if (l.site.isNotBlank()) Txt(l.site, size = 13, weight = FontWeight.SemiBold, color = quiet, lines = 1)
                    if (l.title.isNotBlank()) Txt(l.title, size = 15, weight = FontWeight.SemiBold, color = ink, lines = 3)
                    if (l.text.isNotBlank()) Txt(l.text, size = 14, color = ink, lines = 4)
                    if (l.article) Txt("Read here", Modifier.padding(top = 4.dp), 14, FontWeight.SemiBold, if (own) ink else look.accent)
                }
            }
            if ((!words || link != null) && !alone) Box(Modifier.align(Alignment.End).padding(start = 12.dp, end = 11.dp, top = 3.dp, bottom = 6.dp)) {
                if (bare) Stamp(m, look.muted, look.accent, look.danger, Modifier.clip(CircleShape).background(look.solid).padding(9.dp, 3.dp)) else Stamp(m, quiet, read, failed)
            }
            if (m.thread) Row(
                Modifier.padding(start = 6.dp, end = 6.dp, bottom = 6.dp).fillMaxWidth().clip(RoundedCornerShape(13.dp)).background(lively.copy(alpha = .12f)).clickable(!still, role = Role.Button) { store.comments(m) }.padding(11.dp, 9.dp),
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
            ) {
                Icon(R.drawable.ic_chat_circle, null, lively, 18.dp)
                Txt(when (m.answers) { 0u -> "Leave a comment"; 1u -> "1 comment"; else -> "${many(m.answers)} comments" }, Modifier.weight(1f), 14, FontWeight.SemiBold, lively, 1)
                Icon(R.drawable.ic_caret_right, null, lively, 13.dp)
            }
        }
        val beside = if (plain) Modifier else Modifier.padding(start = if (own) 0.dp else TAIL, end = if (own) TAIL else 0.dp)
        m.buttons.forEach { row -> Row(beside.widthIn(max = 330.dp).fillMaxWidth().padding(top = 5.dp), Arrangement.spacedBy(5.dp)) {
            row.forEach { b -> Box(
                Modifier.weight(1f).clip(RoundedCornerShape(14.dp)).background(look.solid).clickable(!still, role = Role.Button) { store.press(m, b) }.heightIn(min = 46.dp).padding(10.dp, 8.dp), Alignment.Center,
            ) { Txt(b.text, weight = FontWeight.SemiBold, color = look.accent, lines = 2, align = androidx.compose.ui.text.style.TextAlign.Center) } }
        } }
        if (m.reactions.isNotEmpty()) FlowRow(beside.padding(top = 4.dp), Arrangement.spacedBy(5.dp), Arrangement.spacedBy(5.dp)) {
            m.reactions.forEach { r ->
                val tone = if (r.mine) look.onAccent else look.text
                Row(
                    // Paid ones cost Stars, and nothing is bought here.
                    Modifier.arrivePop().bump(r.count).lifted(CircleShape, 1.dp).clip(CircleShape).background(if (r.mine) look.accent else look.solid).combinedClickable(
                        enabled = !still && !r.paid, role = Role.Button, onLongClickLabel = "React over the whole screen",
                        onLongClick = { haptic.performHapticFeedback(HapticFeedbackType.LongPress); store.react(m, r.key, true) },
                    ) { store.react(m, r.key) }.padding(start = 8.dp, end = 10.dp, top = 4.dp, bottom = 4.dp),
                    Arrangement.spacedBy(5.dp), Alignment.CenterVertically,
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        if (r.paid) Icon(R.drawable.ic_star_fill, "Star", if (r.mine) look.onAccent else look.accent, 18.dp) else Emoji(store, r.key, r.emoji, 21.dp, moving = r.key != r.emoji, ink = tone)
                        // Telegram's own effect takes the place of the small one made here.
                        if (store.shows.none { it.message == m.id && it.key == r.key }) Burst(r.emoji, r.mine, r.key in given)
                    }
                    Txt("${r.count}", size = 13, weight = FontWeight.SemiBold, color = tone)
                }
                AtReaction(store, m.id, r.key)
            }
        }
    }
}

/** "admin", "owner" or the title a group gave somebody. */
@Composable
private fun Post(role: String) {
    val green = if (look.dark) Color(0xFF6CC25F) else Color(0xFF2A6E22)
    if (role.isNotBlank()) Txt(role, Modifier.clip(CircleShape).background(green.copy(alpha = .15f)).padding(7.dp, 1.dp), 11, FontWeight.SemiBold, green, 1)
}

private fun tapped(m: MessageRow, store: Store) {
    if (m.body == Body.EMOJI || m.body == Body.STICKER || m.effect != 0L) store.tapped(m)
    val media = m.media ?: return
    when (m.body) {
        Body.PHOTO, Body.VIDEO, Body.GIF -> {
            if (m.spoiler && (m.chatId to m.id) !in store.bared) { store.bared[m.chatId to m.id] = store.finger; return }
            if (media.path == null && !media.active) store.download(media.file)
            // Your own disappearing picture is not shown again, like in every Telegram app.
            if (!m.once || !m.outgoing) store.viewing = m
        }
        Body.CONTACT -> if (media.userId != 0L) store.openPerson(media.userId)
        else -> {}
    }
}

/** One emoji by itself. A tap plays it for everybody in the chat, as far as Telegram does. */
@Composable
private fun Lone(m: MessageRow, store: Store) {
    val rolls = m.seconds > 0u
    val wide = 118.dp
    // A custom one has its picture even if the others come from this phone.
    val art = (if (store.pref("art") == "1" || m.spans.isNotEmpty()) m.media?.drawn() else null) ?: store.art(m.text)
    val own: @Composable () -> Unit = { Txt(if (rolls && !LocalMotion.current) "${m.text} ${m.seconds}" else m.text, size = (76 / LocalTextScale.current).toInt(), lines = 1) }
    Box(Modifier.padding(6.dp).size(wide + 12.dp), Alignment.Center) {
        // A die rolls once. In older messages it is over.
        if (art == null || rolls && !LocalMotion.current) own() else androidx.compose.runtime.key(store.moved[m.id]) {
            FilmView(art, wide, moving = rolls || store.pref("autoplay") == "1", ink = look.text, once = true, past = m.id in store.rolled || rolls && System.currentTimeMillis() / 1000 - m.time > 60, over = { store.rolled += m.id }, before = own)
        }
        AtMessage(store, m, wide)
    }
}

@Composable
private fun Preview(m: MessageRow, store: Store, still: Boolean, shape: Float? = null) {
    val hidden = m.spoiler && !still
    val bare = if (hidden) uncovered(store, m.chatId, m.id) else 1f
    var finger by remember { mutableStateOf(Offset.Zero) }
    Box(if (!hidden) Modifier else Modifier.pointerInput(Unit) {
        awaitPointerEventScope { while (true) awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial).changes.firstOrNull()?.let { if (it.pressed && !it.previousPressed) { finger = it.position; store.finger = finger } } }
    }) {
        Shot(m, store, shape)
        if (m.spoiler && bare < 1f || m.spoiler && still) {
            Veil(m.media?.thumb ?: m.media?.path.takeIf { m.body == Body.PHOTO }, if (still) 0f else bare, store.bared[m.chatId to m.id], Modifier.matchParentSize())
            if (bare == 0f && !still) Txt("Spoiler", Modifier.align(Alignment.Center).clip(CircleShape).background(Color(0x99000000)).padding(12.dp, 5.dp), 13, FontWeight.Medium, Color.White)
        }
    }
}

@Composable
private fun Shot(m: MessageRow, store: Store, shape: Float?) {
    val media = m.media
    val ratio = if (media != null && media.width > 0u && media.height > 0u) (media.width.toFloat() / media.height.toFloat()).coerceIn(.62f, 1.9f) else 1.25f
    Box((if (shape == null) Modifier.width(300.dp).aspectRatio(ratio) else Modifier.fillMaxWidth().aspectRatio(shape)).background(look.muted.copy(alpha = .22f)), Alignment.Center) {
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
        if (mine) Box(Modifier.clip(CircleShape).background(quiet.copy(alpha = .25f)).clickable { Player.faster(); store.setPref("speed", if (Player.speed == 1.5f) "1.5" else "${Player.speed.toInt()}") }.padding(10.dp, 6.dp)) {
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
