package app.telelink

import android.os.Build
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.CornerBasedShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.kyant.backdrop.Backdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.lens
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.Colors
import uniffi.telelink_core.plainTheme
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.IntSize
import com.kyant.backdrop.backdrops.LayerBackdrop
import com.kyant.backdrop.backdrops.layerBackdrop

/** Finished colours. The core works them out, so the phone and the computer look the same. Amber means unread and nothing else. */
data class Palette(
    val dark: Boolean, val base: Color, val sea: Color, val sand: Color, val text: Color, val muted: Color,
    val accent: Color, val onAccent: Color, val card: Color, val glass: Color, val solid: Color,
    val mine: Color, val mineTo: Color, val onMine: Color, val mineMuted: Color, val read: Color, val theirs: Color, val aura: List<Color>,
    val unread: Color = Color(0xFFFFB534), val onUnread: Color = Color(0xFF2B1A00), val danger: Color,
    /** The number in a muted chat, if the theme has a colour for it. */
    val quiet: Color? = null,
)

private fun rgb(c: UInt) = Color(0xFF000000 or c.toLong())
val Colors.palette: Palette get() = rgb(solid).let { solid ->
    Palette(
        dark, rgb(base), rgb(sea), rgb(sand), rgb(text), rgb(muted), rgb(accent), rgb(onAccent), official?.let { rgb(it.card) } ?: solid, (official?.let { rgb(it.panel) } ?: solid).copy(alpha = if (official != null) .86f else .66f), solid,
        rgb(mine), rgb(mineTo), rgb(onMine), rgb(mineMuted), rgb(read), rgb(theirs), aura.map(::rgb), danger = rgb(danger),
        unread = official?.let { rgb(it.badge) } ?: Color(0xFFFFB534), onUnread = official?.let { rgb(it.onBadge) } ?: Color(0xFF2B1A00), quiet = official?.let { rgb(it.quiet) },
    )
}

val LocalTextScale = staticCompositionLocalOf { 1f }
val LocalMotion = staticCompositionLocalOf { true }
val LocalLook = staticCompositionLocalOf { plainTheme("lagoon", false).colors.palette }
val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }
val LocalClearGlass = staticCompositionLocalOf { true }
val look: Palette @Composable get() = LocalLook.current

@OptIn(androidx.compose.ui.text.ExperimentalTextApi::class)
private fun family(id: Int) = FontFamily(listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold).map {
    Font(id, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight)))
})
private val families by lazy {
    mapOf("onest" to family(R.font.onest), "inter" to family(R.font.inter), "nunito" to family(R.font.nunito), "lora" to family(R.font.lora), "atkinson" to family(R.font.atkinson))
}
/** "system" is the phone's own font. */
fun typeface(id: String): FontFamily = if (id == "system") FontFamily.Default else families[id] ?: families.getValue("onest")
val LocalFont = staticCompositionLocalOf<FontFamily> { FontFamily.Default }
val type: FontFamily @Composable get() = LocalFont.current
/** 14:30 instead of 2:30 PM. */
val LocalLongClock = staticCompositionLocalOf { false }

/** Calls and pictures are always shown in the dark. */
val DarkLook by lazy { plainTheme("lagoon", true).colors.palette }

/** Fill and a soft shadow set a box apart; lines around boxes are not used in this app. */
@Composable
fun Modifier.resting(shape: androidx.compose.ui.graphics.Shape = Card): Modifier {
    val ink = Color.Black.copy(alpha = if (look.dark) .9f else .35f)
    return shadow(2.dp, shape, ambientColor = ink, spotColor = ink).background(look.card, shape).clip(shape)
}

/** For bars and buttons that float over what scrolls. */
@Composable
fun Modifier.lifted(shape: androidx.compose.ui.graphics.Shape, by: Dp = 7.dp): Modifier {
    val ink = Color.Black.copy(alpha = if (look.dark) 1f else .5f)
    return shadow(by, shape, ambientColor = ink, spotColor = ink)
}

@Composable
fun Txt(
    text: String, modifier: Modifier = Modifier, size: Int = 15, weight: FontWeight = FontWeight.Normal,
    color: Color = look.text, lines: Int = Int.MAX_VALUE, align: TextAlign = TextAlign.Start,
) = BasicText(
    text, modifier,
    TextStyle(color = color, fontSize = (size * LocalTextScale.current).sp, lineHeight = (size * LocalTextScale.current * 1.32f).sp, fontWeight = weight, fontFamily = type, textAlign = align),
    overflow = TextOverflow.Ellipsis, maxLines = lines,
)

@Composable
fun Icon(@DrawableRes id: Int, label: String?, tint: Color = look.text, size: Dp = 24.dp, modifier: Modifier = Modifier) =
    Image(painterResource(id), label, modifier.size(size), colorFilter = ColorFilter.tint(tint))

/** Goes round once in `seconds`, or stands still when animations are off. */
@Composable
fun drift(seconds: Int): Float {
    if (!LocalMotion.current) return 0f
    val t by rememberInfiniteTransition().animateFloat(0f, 1f, infiniteRepeatable(tween(seconds * 1000, easing = LinearEasing), RepeatMode.Restart))
    return t
}

/** Colours behind every screen: glass needs something to bend. `lively` makes them move, for the first screens. */
@Composable
fun Water(modifier: Modifier = Modifier, wallpaper: String = "water", lively: Boolean = false) {
    val l = look
    if (lively) {
        val turn = drift(14) * 2 * PI.toFloat()
        return Canvas(modifier.fillMaxSize()) { water(l, "water", turn) }
    }
    // Drawn once into a small picture. Large gradients on every frame cost older phones half of their time.
    val fine = wallpaper == "dots" || wallpaper == "waves"
    Box(modifier.fillMaxSize().drawWithCache {
        val by = if (fine) 1 else 8
        val picture = ImageBitmap((size.width / by).toInt().coerceAtLeast(1), (size.height / by).toInt().coerceAtLeast(1))
        CanvasDrawScope().draw(this, layoutDirection, androidx.compose.ui.graphics.Canvas(picture), Size(picture.width.toFloat(), picture.height.toFloat())) { water(l, wallpaper, null) }
        onDrawBehind { drawImage(picture, dstSize = IntSize(size.width.toInt() + 1, size.height.toInt() + 1)) }
    })
}

private fun DrawScope.water(l: Palette, wallpaper: String, turn: Float?) {
    drawRect(l.base)
    if (wallpaper == "plain") return
    val reach = size.width * .3f
    val t = turn ?: 0f
    val a = if (turn == null) Offset.Zero else Offset(reach * (1 + sin(t)), reach * (1 + cos(t)) * .8f)
    val b = if (turn == null) Offset(size.width, size.height) else Offset(size.width - reach * (1 + sin(t + 1f)), size.height - reach * (1 + cos(t * 2)) * .6f)
    val strong = if (wallpaper == "glow") 1.35f else 1f
    drawRect(Brush.radialGradient(listOf(l.sea, l.sea.copy(alpha = 0f)), a, size.height * .55f * strong))
    drawRect(Brush.radialGradient(listOf(l.sand, l.sand.copy(alpha = 0f)), b, size.height * .48f * strong))
    if (turn != null) {
        val c = Offset(size.width * (.5f + .4f * cos(t)), size.height * (.45f + .12f * sin(t * 2)))
        drawRect(Brush.radialGradient(listOf(l.accent.copy(alpha = .28f), Color.Transparent), c, size.width * .75f))
    }
    val ink = l.accent.copy(alpha = if (l.dark) .10f else .13f)
    if (wallpaper == "dots") {
        val step = 26.dp.toPx()
        var y = step / 2
        var row = 0
        while (y < size.height) {
            var x = if (row % 2 == 0) step / 2 else step
            while (x < size.width) { drawCircle(ink, 2.2.dp.toPx(), Offset(x, y)); x += step }
            y += step * .86f
            row++
        }
    }
    if (wallpaper == "waves") {
        val step = 34.dp.toPx()
        val long = 90.dp.toPx()
        var y = step / 2
        while (y < size.height + step) {
            val line = Path().apply {
                moveTo(-long, y)
                var x = -long
                while (x < size.width + long) {
                    cubicTo(x + long / 4, y - step * .4f, x + long / 4, y - step * .4f, x + long / 2, y)
                    cubicTo(x + long * .75f, y + step * .4f, x + long * .75f, y + step * .4f, x + long, y)
                    x += long
                }
            }
            drawPath(line, ink, style = androidx.compose.ui.graphics.drawscope.Stroke(1.6.dp.toPx()))
            y += step
        }
    }
}

/** What the glass shows. Phones that draw solid bars do not need the copy of the screen it is made from. */
@Composable
fun Modifier.seen(by: LayerBackdrop): Modifier = if (LocalClearGlass.current && Build.VERSION.SDK_INT >= 31) layerBackdrop(by) else this

/**
 * Glass that blurs and bends what is behind it. Blur needs Android 12 and bending Android 13; older phones,
 * and people who switch it off, get a nearly solid panel that is just as readable.
 */
@Composable
fun Modifier.glass(shape: CornerBasedShape = CircleShape, tint: Color = look.glass): Modifier {
    val behind = LocalBackdrop.current
    if (behind == null || !LocalClearGlass.current || Build.VERSION.SDK_INT < 31) {
        val solid = if (tint == look.glass) look.solid else tint
        return (if (tint.alpha == 0f) this else lifted(shape)).clip(shape).background(solid)
    }
    return lifted(shape).drawBackdrop(
        backdrop = behind,
        shape = { shape },
        // Every further effect is another program the phone has to build when the app opens.
        effects = {
            blur(6.dp.toPx())
            lens(14.dp.toPx(), 26.dp.toPx())
        },
        highlight = null,
        shadow = null,
        onDrawSurface = { drawRect(tint) },
    ).clip(shape)
}

@Composable
fun Round(
    @DrawableRes icon: Int, label: String, modifier: Modifier = Modifier, size: Dp = 48.dp, tint: Color = look.text,
    fill: Color = look.glass, onClick: () -> Unit,
) = Box(
    modifier.size(size).glass(CircleShape, fill).clickable(role = Role.Button, onClick = onClick)
        .semantics { contentDescription = label },
    Alignment.Center,
) { Icon(icon, null, tint, size * .46f) }

@Composable
fun Pill(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) = Box(
    modifier.clip(CircleShape).background(look.accent).clickable(role = Role.Button, onClick = onClick)
        .padding(horizontal = 20.dp, vertical = 11.dp),
    Alignment.Center,
) { Txt(text, weight = FontWeight.SemiBold, color = look.onAccent) }

/** Picture colours are dark enough for a white letter in both looks. */
private val faces = listOf(0xFFB04E3B, 0xFF27707E, 0xFF6A5799, 0xFF37714C, 0xFF8E5B1F, 0xFF3A5B9C).map(::Color)
fun faceColor(id: Long) = faces[Math.floorMod(id, faces.size.toLong()).toInt()]

@Composable
fun Face(id: Long, name: String, path: String?, size: Dp = 52.dp, online: Boolean = false, modifier: Modifier = Modifier, saved: Boolean = false) {
    // The chat with oneself has a bookmark, as everywhere on Telegram.
    if (saved) return Box(modifier.size(size).clip(CircleShape).background(Color(0xFF2F7DE1)), Alignment.Center) { Icon(R.drawable.ic_bookmark_simple_fill, "Saved messages", Color.White, size * .48f) }
    Box(modifier.size(size)) {
        Box(Modifier.fillMaxSize().clip(CircleShape).background(faceColor(id)), Alignment.Center) {
            // The letter stays until the picture is read from the disk.
            if (path == null || !seenBefore(path, size)) {
                // A bare phone number has no letter to show.
                if (name.trim().firstOrNull() == '+') Icon(R.drawable.ic_user, null, Color.White, size * .46f)
                else Txt(name.initial(), size = (size.value * .38f).toInt(), weight = FontWeight.SemiBold, color = Color.White)
            }
            if (path != null) Picture(path, null, Modifier.fillMaxSize(), faceEdge(size))
        }
        if (online) OnlineDot(size)
    }
}

private fun faceEdge(size: Dp) = if (size > 80.dp) 640 else 160
private fun seenBefore(path: String, size: Dp) = pictures.get("$path@${faceEdge(size)}") != null

/** Green, like everywhere: here now. */
@Composable
private fun BoxScope.OnlineDot(face: Dp) = (face * .29f).coerceIn(12.dp, 24.dp).let { dot ->
    Box(Modifier.align(Alignment.BottomEnd).size(dot).clip(CircleShape).background(look.solid).padding(dot * .15f).clip(CircleShape).background(Color(0xFF31B057)).semantics { contentDescription = "Online" })
}

fun String.initial(): String = trim().takeIf { it.isNotEmpty() }?.let { it.substring(0, it.offsetByCodePoints(0, 1)) }?.uppercase() ?: "?"

val ChatKind.label: String?
    get() = when (this) {
        ChatKind.GROUP -> "Group"
        ChatKind.CHANNEL -> "Channel"
        ChatKind.BOT -> "Bot"
        else -> null
    }

val Card = RoundedCornerShape(24.dp)

/** Rows melt away under the floating bars, so text never shows between them. */
fun Modifier.fadeEnd(height: Dp) = if (Build.VERSION.SDK_INT < 31) this else graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    val h = height.toPx()
    drawRect(
        Brush.verticalGradient(0f to Color.Black, .3f to Color.Black.copy(alpha = .2f), 1f to Color.Transparent, startY = size.height - h, endY = size.height),
        Offset(0f, size.height - h), blendMode = BlendMode.DstIn,
    )
}

/** The same under a floating header. */
fun Modifier.fadeStart(height: Dp) = if (Build.VERSION.SDK_INT < 31) this else graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    val h = height.toPx()
    drawRect(
        Brush.verticalGradient(0f to Color.Transparent, .6f to Color.Black.copy(alpha = .2f), 1f to Color.Black, endY = h),
        size = Size(size.width, h), blendMode = BlendMode.DstIn,
    )
}

/** Lets a scrolling row run to the screen edges although its list has side padding. */
fun Modifier.bleed(side: Dp) = layout { item, limits ->
    val extra = side.roundToPx() * 2
    val placed = item.measure(limits.copy(minWidth = limits.maxWidth + extra, maxWidth = limits.maxWidth + extra))
    layout(limits.maxWidth, placed.height) { placed.place(-extra / 2, 0) }
}
