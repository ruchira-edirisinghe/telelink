package app.telelink

import android.content.Context
import android.os.SystemClock
import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** How fast every animation runs. Zero, from the app's own switch or the phone's, makes all of them jump to their end. */
object Pace : MotionDurationScale {
    private var phone by mutableFloatStateOf(1f)
    private var wanted by mutableStateOf(true)
    override val scaleFactor get() = if (wanted) phone else 0f
    val on get() = scaleFactor > 0f

    fun read(context: Context) { phone = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) }
    fun want(on: Boolean) { wanted = on }
}

/** What is pressed gives way a little and springs back. */
object Springy : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = SpringyNode(interactionSource)
    override fun hashCode() = 7
    override fun equals(other: Any?) = other === this
}

private class SpringyNode(private val source: InteractionSource) : Modifier.Node(), DrawModifierNode {
    private val press = Animatable(0f)

    override fun onAttach() {
        coroutineScope.launch {
            source.interactions.collect {
                when (it) {
                    is PressInteraction.Press -> launch { press.animateTo(1f, tween(90)) }
                    is PressInteraction.Release, is PressInteraction.Cancel -> launch {
                        // A quick tap still shows the whole movement.
                        if (press.value < .7f) press.animateTo(1f, tween(60))
                        press.animateTo(0f, spring(.42f, Spring.StiffnessMediumLow))
                    }
                }
            }
        }
        coroutineScope.launch { androidx.compose.runtime.snapshotFlow { press.value }.collect { invalidateDraw() } }
    }

    override fun ContentDrawScope.draw() {
        val p = press.value
        if (p == 0f) return drawContent()
        // Small buttons shrink by a tenth and wide rows by the same few pixels.
        val by = minOf(.13f, 9.dp.toPx() / size.maxDimension)
        scale(1f - by * p) { this@draw.drawContent() }
        if (p > 0f) drawRect(Color.Gray.copy(alpha = .16f * p.coerceAtMost(1f)))
    }
}

/** Counts what appears together on one screen, so it comes in one after the other. */
class Cascade { private val since = SystemClock.uptimeMillis(); private var n = 0
    /** Milliseconds to wait, or nothing when it turned up later, by scrolling. */
    fun next(): Int? = if (SystemClock.uptimeMillis() - since > 450) null else minOf(n++, 12) * 32
}

val LocalCascade = compositionLocalOf<Cascade?> { null }

@Composable
fun Together(key: Any? = Unit, content: @Composable () -> Unit) = CompositionLocalProvider(LocalCascade provides remember(key) { Cascade() }, content = content)

/** Rises into place when its screen opens. */
@Composable
fun Modifier.arrive(from: Dp = 26.dp, small: Float = .96f): Modifier {
    val cascade = LocalCascade.current
    val wait = remember { if (Pace.on) cascade?.next() else null } ?: return this
    val t = remember { Animatable(0f) }
    LaunchedEffect(Unit) { t.animateTo(1f, tween(380, wait, FastOutSlowInEasing)) }
    return graphicsLayer {
        alpha = t.value
        translationY = (1f - t.value) * from.toPx()
        scaleX = small + (1f - small) * t.value
        scaleY = scaleX
    }
}

/** Jumps for a moment whenever `key` changes, but not the first time. */
@Composable
fun Modifier.bump(key: Any?, by: Float = 1.35f): Modifier {
    val s = remember { Animatable(1f) }
    var last by remember { mutableStateOf(key) }
    LaunchedEffect(key) {
        if (last == key) return@LaunchedEffect
        last = key
        if (!Pace.on) return@LaunchedEffect
        s.snapTo(by)
        s.animateTo(1f, spring(.38f, Spring.StiffnessMedium))
    }
    return graphicsLayer { scaleX = s.value; scaleY = s.value }
}

/** Grows out of a corner, like a new message from its sender's side. */
@Composable
fun Modifier.grow(on: Boolean, right: Boolean): Modifier {
    val fresh = remember { on && Pace.on }
    if (!fresh) return this
    val t = remember { Animatable(0f) }
    LaunchedEffect(Unit) { t.animateTo(1f, spring(.68f, Spring.StiffnessMediumLow)) }
    return graphicsLayer {
        transformOrigin = TransformOrigin(if (right) 1f else 0f, 1f)
        alpha = (t.value * 1.6f).coerceIn(0f, 1f)
        scaleX = .55f + .45f * t.value
        scaleY = scaleX
    }
}

/** Three dots that take turns, while someone is typing. */
@Composable
fun Dots(ink: Color, size: Dp = 5.dp) {
    val t = drift(1)
    Row(horizontalArrangement = Arrangement.spacedBy(size * .6f), verticalAlignment = Alignment.CenterVertically) {
        repeat(3) { i ->
            val up = if (Pace.on) maxOf(0f, sin((t - i * .16f) * 2 * PI.toFloat())) else 0f
            Box(Modifier.graphicsLayer { translationY = -up * size.toPx() * .7f; alpha = .55f + .45f * up }.size(size).clip(CircleShape).background(ink))
        }
    }
}

/** Slow breathing, for things that are going on right now. */
@Composable
fun Modifier.breathe(by: Float = .25f): Modifier {
    val t = drift(2)
    return graphicsLayer { val s = 1f + by * sin(t * 4 * PI.toFloat()); scaleX = s; scaleY = s }
}

/** A handful of the emoji flies out of a reaction that was just given. */
@Composable
fun Burst(emoji: String, on: Boolean, was: Boolean) {
    var before by remember { mutableStateOf(was) }
    var go by remember { mutableIntStateOf(0) }
    LaunchedEffect(on) { if (on && !before && Pace.on) go++; before = on }
    if (go == 0) return
    val t = remember(go) { Animatable(0f) }
    LaunchedEffect(go) { t.animateTo(1f, tween(850, easing = FastOutSlowInEasing)) }
    if (t.value >= 1f) return
    Box(Modifier.size(0.dp), Alignment.Center) {
        repeat(8) { i ->
            val turn = i * PI.toFloat() / 4 + .3f
            val far = 34 + i % 3 * 13
            Txt(
                emoji, Modifier.wrapContentSize(unbounded = true).graphicsLayer {
                    translationX = cos(turn) * far.dp.toPx() * t.value
                    translationY = sin(turn) * far.dp.toPx() * t.value - 16.dp.toPx() * t.value
                    alpha = 1f - t.value
                    scaleX = .6f + t.value * .7f; scaleY = scaleX
                    rotationZ = (i - 4) * 14f * t.value
                }, 15, lines = 1,
            )
        }
    }
}

/** Pops in by itself, whenever it turns up. */
@Composable
fun Modifier.arrivePop(): Modifier {
    val t = remember { Animatable(if (Pace.on) 0f else 1f) }
    LaunchedEffect(Unit) { t.animateTo(1f, spring(.5f, Spring.StiffnessMedium)) }
    return graphicsLayer { scaleX = t.value; scaleY = t.value }
}
