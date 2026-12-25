package app.telelink

import android.graphics.BitmapFactory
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
import androidx.compose.runtime.remember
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.lerp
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
import com.kyant.backdrop.effects.vibrancy
import uniffi.telelink_core.ChatKind

/** The Lagoon theme: sea green and sand over Monsoon's rain grey. Amber means unread and nothing else. */
data class Palette(
    val dark: Boolean, val base: Color, val sea: Color, val sand: Color, val text: Color, val muted: Color,
    val accent: Color, val onAccent: Color, val card: Color, val glass: Color, val solid: Color,
    val mine: Color, val onMine: Color, val mineMuted: Color, val theirs: Color,
    val unread: Color = Color(0xFFFFB534), val onUnread: Color = Color(0xFF2B1A00), val danger: Color,
)

val LightLook = Palette(
    dark = false, base = Color(0xFFDDE4E5), sea = Color(0xFF8FD3CB), sand = Color(0xFFEFD9B2),
    text = Color(0xFF0E2725), muted = Color(0xFF4A605F), accent = Color(0xFF00685F), onAccent = Color.White,
    card = Color(0xB8FFFFFF), glass = Color(0x8CFFFFFF), solid = Color(0xFFF4F7F7),
    mine = Color(0xFF14534F), onMine = Color.White, mineMuted = Color(0xFFB9DDD8), theirs = Color.White,
    danger = Color(0xFFBC2F20),
)
val DarkLook = Palette(
    dark = true, base = Color(0xFF11191B), sea = Color(0xFF14524E), sand = Color(0xFF453723),
    text = Color(0xFFECF4F3), muted = Color(0xFFA3B8B7), accent = Color(0xFF7FDDD1), onAccent = Color(0xFF05302C),
    card = Color(0xA62A3A3D), glass = Color(0x8C34474A), solid = Color(0xFF253335),
    mine = Color(0xFF1B6660), onMine = Color.White, mineMuted = Color(0xFFBCE5E0), theirs = Color(0xFF263538),
    danger = Color(0xFFFF9385),
)

private class Seed(
    val accent: Long, val mine: Long, val base: Long, val a: Long, val b: Long,
    val darkAccent: Long, val darkMine: Long, val darkBase: Long, val darkA: Long, val darkB: Long,
)

private val seeds = mapOf(
    "neon" to Seed(0xFF0B5FD0, 0xFF123A8C, 0xFFDDE5F2, 0xFF8FC4FF, 0xFFD3B8FF, 0xFF5CC8FF, 0xFF1B4FA8, 0xFF0A1226, 0xFF123C7A, 0xFF4A2470),
    "classic" to Seed(0xFF1D6FB8, 0xFF1F5F99, 0xFFE1E9EF, 0xFFA9D2F5, 0xFFDCEBF7, 0xFF7CC0F5, 0xFF2B6AA3, 0xFF121A22, 0xFF1E4568, 0xFF243444),
    "orchid" to Seed(0xFF7A3EB1, 0xFF5B2E8C, 0xFFE9E2EE, 0xFFD9B8F5, 0xFFF7C6DF, 0xFFD2A8FF, 0xFF6B3EA3, 0xFF17111D, 0xFF44256B, 0xFF5A2345),
    "sunset" to Seed(0xFFB0401F, 0xFF8A3219, 0xFFF1E6DF, 0xFFFFC9A3, 0xFFF6B3C0, 0xFFFFAB8A, 0xFFA04A2C, 0xFF1C1310, 0xFF6B3018, 0xFF5A2040),
    "forest" to Seed(0xFF2C6B35, 0xFF22542A, 0xFFE1E9DE, 0xFFB5DDA8, 0xFFE4DFA6, 0xFF9AD99B, 0xFF2F6B3A, 0xFF111811, 0xFF24502B, 0xFF454420),
    "rose" to Seed(0xFFB02A5C, 0xFF8A2148, 0xFFF3E4E9, 0xFFFFC2D4, 0xFFFFDDC2, 0xFFFFA6C4, 0xFFA53A62, 0xFF1D1116, 0xFF6A2140, 0xFF5A3526),
    "graphite" to Seed(0xFF3B4350, 0xFF343B47, 0xFFE4E6E9, 0xFFC6CCD6, 0xFFDAD7D2, 0xFFC6CEDA, 0xFF4A5362, 0xFF131416, 0xFF343B46, 0xFF3A3633),
)

/** Lagoon is drawn by hand; the others keep its contrast and take their colours from a few seeds. */
fun palette(theme: String, dark: Boolean): Palette {
    val from = if (dark) DarkLook else LightLook
    val s = seeds[theme] ?: return from
    val accent = Color(if (dark) s.darkAccent else s.accent)
    val base = Color(if (dark) s.darkBase else s.base)
    return from.copy(
        base = base, sea = Color(if (dark) s.darkA else s.a), sand = Color(if (dark) s.darkB else s.b), accent = accent,
        onAccent = if (dark) lerp(accent, Color.Black, .82f) else Color.White,
        text = if (dark) lerp(Color.White, accent, .06f) else lerp(Color.Black, accent, .18f),
        muted = if (dark) lerp(Color(0xFFB4B8BC), accent, .15f) else lerp(Color(0xFF53585E), accent, .15f),
        card = if (dark) lerp(base, Color.White, .13f).copy(alpha = .65f) else from.card,
        glass = if (dark) lerp(base, Color.White, .2f).copy(alpha = .55f) else from.glass,
        solid = if (dark) lerp(base, Color.White, .11f) else lerp(Color.White, base, .3f),
        mine = Color(if (dark) s.darkMine else s.mine), mineMuted = lerp(Color.White, Color(s.darkAccent), .35f),
        theirs = if (dark) lerp(base, Color.White, .12f) else Color.White,
    )
}

val LocalTextScale = staticCompositionLocalOf { 1f }
val LocalMotion = staticCompositionLocalOf { true }
val LocalLook = staticCompositionLocalOf { LightLook }
val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }
val LocalClearGlass = staticCompositionLocalOf { true }
val look: Palette @Composable get() = LocalLook.current

@OptIn(androidx.compose.ui.text.ExperimentalTextApi::class)
private fun onest(w: FontWeight) = Font(R.font.onest, w, variationSettings = FontVariation.Settings(FontVariation.weight(w.weight)))
val Onest = FontFamily(listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold).map(::onest))

@Composable
fun Txt(
    text: String, modifier: Modifier = Modifier, size: Int = 15, weight: FontWeight = FontWeight.Normal,
    color: Color = look.text, lines: Int = Int.MAX_VALUE, align: TextAlign = TextAlign.Start,
) = BasicText(
    text, modifier,
    TextStyle(color = color, fontSize = (size * LocalTextScale.current).sp, lineHeight = (size * LocalTextScale.current * 1.32f).sp, fontWeight = weight, fontFamily = Onest, textAlign = align),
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
    val turn = if (lively) drift(14) * 2 * PI.toFloat() else 0f
    Canvas(modifier.fillMaxSize()) {
        drawRect(l.base)
        if (wallpaper == "plain") return@Canvas
        val reach = size.width * .3f
        val a = Offset(if (lively) reach * (1 + sin(turn)) else 0f, if (lively) reach * (1 + cos(turn)) * .8f else 0f)
        val b = Offset(size.width - if (lively) reach * (1 + sin(turn + 1f)) else 0f, size.height - if (lively) reach * (1 + cos(turn * 2)) * .6f else 0f)
        val strong = if (wallpaper == "glow") 1.35f else 1f
        drawRect(Brush.radialGradient(listOf(l.sea, Color.Transparent), a, size.height * .55f * strong))
        drawRect(Brush.radialGradient(listOf(l.sand, Color.Transparent), b, size.height * .48f * strong))
        if (lively) {
            val c = Offset(size.width * (.5f + .4f * cos(turn)), size.height * (.45f + .12f * sin(turn * 2)))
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
}

/**
 * Glass that blurs and bends what is behind it. Blur needs Android 12 and bending Android 13; older phones,
 * and people who switch it off, get a nearly solid panel that is just as readable.
 */
@Composable
fun Modifier.glass(shape: CornerBasedShape = CircleShape, tint: Color = look.glass): Modifier {
    val behind = LocalBackdrop.current
    if (behind == null || !LocalClearGlass.current || Build.VERSION.SDK_INT < 31) {
        val solid = if (tint == look.glass) look.solid else tint
        return this.clip(shape).background(solid)
    }
    return drawBackdrop(
        backdrop = behind,
        shape = { shape },
        effects = {
            vibrancy()
            blur(6.dp.toPx())
            lens(14.dp.toPx(), 26.dp.toPx())
        },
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
fun Face(id: Long, name: String, path: String?, size: Dp = 52.dp, online: Boolean = false, modifier: Modifier = Modifier) {
    val picture = remember(path) { path?.let { BitmapFactory.decodeFile(it)?.asImageBitmap() } }
    Box(modifier.size(size)) {
        if (picture != null) {
            Image(picture, null, Modifier.fillMaxSize().clip(CircleShape), contentScale = ContentScale.Crop)
        } else {
            Box(Modifier.fillMaxSize().clip(CircleShape).background(faceColor(id)), Alignment.Center) {
                // A bare phone number has no letter to show.
                if (name.trim().firstOrNull() == '+') Icon(R.drawable.ic_user, null, Color.White, size * .46f)
                else Txt(name.initial(), size = (size.value * .38f).toInt(), weight = FontWeight.SemiBold, color = Color.White)
            }
        }
        if (online) OnlineDot()
    }
}

@Composable
private fun BoxScope.OnlineDot() = Box(
    Modifier.align(Alignment.BottomEnd).size(14.dp).clip(CircleShape).background(look.solid), Alignment.Center,
) { Box(Modifier.size(9.dp).clip(CircleShape).background(if (look.dark) Color(0xFF62D6A0) else Color(0xFF158A57))) }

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
fun Modifier.fadeEnd(height: Dp) = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    val h = height.toPx()
    drawRect(
        Brush.verticalGradient(0f to Color.Black, .3f to Color.Black.copy(alpha = .2f), 1f to Color.Transparent, startY = size.height - h, endY = size.height),
        Offset(0f, size.height - h), blendMode = BlendMode.DstIn,
    )
}

/** The same under a floating header. */
fun Modifier.fadeStart(height: Dp) = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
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
