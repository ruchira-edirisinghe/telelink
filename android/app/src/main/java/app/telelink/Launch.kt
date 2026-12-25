package app.telelink

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutLinearInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.sin

/** One piece of the welcome picture: where it belongs (of 840), when it comes and from which side. */
private class Part3(val art: Int, val left: Int, val top: Int, val right: Int, val bottom: Int, val at: Float, val fromX: Float = 0f, val fromY: Float = 0f, val turn: Float = 0f)

private val parts3 = listOf(
    Part3(R.drawable.launch_1, 576, 67, 722, 161, 0f, .5f),
    Part3(R.drawable.launch_7, 471, 657, 632, 763, .04f, .6f),
    Part3(R.drawable.launch_3, 0, 167, 674, 797, .02f, -.75f, .55f, -38f),
    Part3(R.drawable.launch_0, 162, 42, 354, 213, .30f, turn = -25f),
    Part3(R.drawable.launch_4, 671, 240, 840, 400, .38f, turn = 25f),
    Part3(R.drawable.launch_5, 617, 526, 782, 682, .46f, turn = -20f),
    Part3(R.drawable.launch_2, 380, 127, 408, 157, .42f),
    Part3(R.drawable.launch_6, 111, 565, 146, 600, .48f),
    Part3(R.drawable.launch_8, 324, 702, 364, 742, .52f),
    Part3(R.drawable.launch_9, 403, 751, 426, 776, .56f),
)

/** Goes a little past its goal and settles. */
private val over = CubicBezierEasing(.2f, 1.45f, .4f, 1f)

/**
 * The first two seconds. The chats load behind it, so it hides the wait instead of adding one.
 * A tap goes straight on.
 */
@Composable
fun Launch(leave: () -> Unit, done: () -> Unit) {
    val time = remember { Animatable(0f) }
    val out = remember { Animatable(0f) }
    var hurry by remember { mutableStateOf(false) }
    LaunchedEffect(hurry) {
        if (!hurry) time.animateTo(1f, tween(1750, easing = LinearEasing))
        leave()
        out.animateTo(1f, tween(380, easing = FastOutLinearInEasing))
        done()
    }
    BackHandler { hurry = true }
    val float = drift(5) * 2 * PI.toFloat()
    BoxWithConstraints(
        Modifier.fillMaxSize().graphicsLayer { alpha = 1f - out.value }.pointerInput(Unit) { detectTapGestures { hurry = true } }.clearAndSetSemantics { contentDescription = "TeleLink is opening" },
        Alignment.Center,
    ) {
        Water(lively = true)
        val side = minOf(maxWidth * .9f, maxHeight * .52f)
        Column(Modifier.graphicsLayer { val s = 1f + out.value * .5f; scaleX = s; scaleY = s }, Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
            Box(Modifier.size(side)) {
                parts3.forEachIndexed { i, p ->
                    Image(
                        painterResource(p.art), null,
                        Modifier.offset(side * (p.left / 840f), side * (p.top / 840f)).size(side * ((p.right - p.left) / 840f), side * ((p.bottom - p.top) / 840f)).graphicsLayer {
                            val raw = ((time.value - p.at) / .36f).coerceIn(0f, 1f)
                            val t = over.transform(raw)
                            val pop = p.fromX == 0f
                            alpha = (raw * 4).coerceAtMost(1f)
                            if (pop) { scaleX = t; scaleY = t }
                            translationX = (1f - t) * p.fromX * side.toPx()
                            translationY = (1f - t) * p.fromY * side.toPx() + sin(float * 2 + i) * 5.dp.toPx() * raw
                            rotationZ = (1f - t) * p.turn
                        },
                    )
                }
            }
            Row {
                "TeleLink".forEachIndexed { i, c ->
                    Txt("$c", Modifier.graphicsLayer {
                        val raw = ((time.value - .4f - i * .03f) / .26f).coerceIn(0f, 1f)
                        alpha = raw
                        translationY = (1f - over.transform(raw)) * 34.dp.toPx()
                    }, 42, FontWeight.Bold)
                }
            }
            val ink = look.accent
            Canvas(Modifier.padding(top = 4.dp).size(132.dp, 5.dp).graphicsLayer { alpha = ((time.value - .3f) * 5).coerceIn(0f, 1f) }) {
                val round = CornerRadius(size.height)
                drawRoundRect(ink.copy(alpha = .2f), cornerRadius = round)
                val w = size.width * ((time.value - .3f) / .7f).coerceIn(0f, 1f)
                drawRoundRect(ink, size = Size(w, size.height), cornerRadius = round)
                val x = w * ((time.value * 3f) % 1f)
                drawRoundRect(Brush.horizontalGradient(listOf(Color.Transparent, Color.White.copy(alpha = .8f), Color.Transparent), x - 26.dp.toPx(), x + 26.dp.toPx()), Offset.Zero, Size(w, size.height), round)
            }
        }
    }
}
