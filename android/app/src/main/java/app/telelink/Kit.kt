package app.telelink

import androidx.compose.animation.core.spring
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.tween
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import uniffi.telelink_core.artParts
import kotlin.math.PI
import kotlin.math.sin

/** Whether the finger went down where people type, so the keyboard is still needed. */
private var stays = false

/** Around fields and what belongs to them: a tap here leaves the keyboard open. */
fun Modifier.keepsKeys() = pointerInput(Unit) { awaitEachGesture { awaitFirstDown(false, PointerEventPass.Initial); stays = true } }

/** Around the whole app: a tap on anything that needs no keyboard puts it away. */
@Composable
fun Modifier.putsKeysAway(): Modifier {
    val focus = LocalFocusManager.current
    return pointerInput(focus) {
        awaitEachGesture {
            val down = awaitFirstDown(false, PointerEventPass.Initial)
            // Whoever is touched further in says so after this.
            stays = false
            while (true) {
                val now = awaitPointerEvent(PointerEventPass.Final).changes.find { it.id == down.id } ?: break
                if ((now.position - down.position).getDistance() > viewConfiguration.touchSlop) break
                if (!now.pressed) { if (!stays) focus.clearFocus(); break }
            }
        }
    }
}

/** How many panels are open. The bars floating over the first screen make room for them. */
object Panels { var open by androidx.compose.runtime.mutableIntStateOf(0) }

/** A panel from the bottom edge, with everything behind it darkened. A tap beside it or Back closes it. */
@Composable
fun Sheet(on: Boolean, close: () -> Unit, above: (@Composable () -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    if (on) androidx.compose.runtime.DisposableEffect(Unit) { Panels.open++; onDispose { Panels.open-- } }
    AnimatedVisibility(on, enter = fadeIn(), exit = fadeOut()) {
        Box(Modifier.fillMaxSize().background(Color(0xA6000000)).clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Close", onClick = close))
    }
    AnimatedVisibility(on, enter = slideInVertically(spring(.82f, Spring.StiffnessMediumLow)) { it }, exit = slideOutVertically(tween(210)) { it }) { Together {
        Box(Modifier.fillMaxSize().statusBarsPadding().imePadding(), Alignment.BottomCenter) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                // Something that stands on its own over the sheet.
                above?.let { Box(Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) { it() } }
                Column(
                    Modifier.weight(1f, false).fillMaxWidth().clip(RoundedCornerShape(topStart = 30.dp, topEnd = 30.dp)).background(look.solid)
                        .clickable(remember { MutableInteractionSource() }, null) {}
                        .verticalScroll(rememberScrollState()).navigationBarsPadding().padding(16.dp),
                    Arrangement.spacedBy(6.dp), content = content,
                )
            }
        }
    } }
    BackHandler(on, close)
}

@Composable
fun SheetTitle(text: String) = Txt(text, Modifier.arrive().padding(6.dp, 4.dp, 6.dp, 8.dp), 22, FontWeight.SemiBold)

@Composable
fun SheetRow(icon: Int?, text: String, danger: Boolean = false, mark: Boolean = false, end: (@Composable () -> Unit)? = null, tap: () -> Unit) = Row(
    Modifier.arrive().fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button, onClick = tap).heightIn(min = 52.dp).padding(horizontal = 14.dp),
    Arrangement.spacedBy(15.dp), Alignment.CenterVertically,
) {
    val ink = if (danger) look.danger else look.text
    if (icon != null) Icon(icon, null, ink, 22.dp)
    Txt(text, Modifier.weight(1f), 16, FontWeight.Medium, ink)
    if (mark) Icon(R.drawable.ic_check_bold, "Chosen", look.accent, 18.dp)
    end?.invoke()
}

@Composable
fun FormField(label: String, value: String, secret: Boolean = false, type: KeyboardType = KeyboardType.Text, change: (String) -> Unit) = Field(
    value, label, Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(look.muted.copy(alpha = .14f)),
    keyboard = KeyboardOptions(keyboardType = if (secret) KeyboardType.Password else type),
    hide = if (secret) PasswordVisualTransformation() else VisualTransformation.None, change = change,
)

/** A few fields and one button. */
@Composable
fun ColumnScope.Form(title: String, fields: List<Triple<String, String, Boolean>>, submit: String, done: (List<String>) -> Unit) {
    val values = remember(title) { mutableStateListOf(*fields.map { it.second }.toTypedArray()) }
    SheetTitle(title)
    fields.forEachIndexed { i, (label, _, secret) -> FormField(label, values[i], secret) { values[i] = it } }
    Pill(submit, Modifier.fillMaxWidth().padding(top = 8.dp)) { done(values.toList()) }
}

/** The pieces of a picture, each where it belongs. [move] is asked for every piece and frame, and pivots on the middle of the picture. */
@android.annotation.SuppressLint("DiscouragedApi")
@Composable
fun Pieces(name: String, side: Dp, modifier: Modifier = Modifier, move: androidx.compose.ui.graphics.GraphicsLayerScope.(Int) -> Unit) {
    val context = LocalContext.current
    val parts = remember(name) { artParts(name).mapIndexed { i, b -> b to context.resources.getIdentifier("part_${name}_$i", "drawable", context.packageName) } }
    Box(modifier.size(side)) {
        parts.forEachIndexed { i, (b, id) ->
            val (w, h) = (b.right - b.left) to (b.bottom - b.top)
            Image(
                painterResource(id), null,
                Modifier.offset(side * (b.left / 840f), side * (b.top / 840f)).size(side * (w / 840f), side * (h / 840f)).graphicsLayer {
                    transformOrigin = TransformOrigin((420f - b.left) / w, (420f - b.top) / h)
                    move(i)
                },
            )
        }
    }
}

/** An illustration whose pieces spring out of its middle, and then float, each in its own time. */
@Composable
fun Art(id: Int, size: Dp, modifier: Modifier = Modifier, lean: Float = 0f) {
    if (!Pace.on) return Image(painterResource(id), null, modifier.size(size))
    val resources = LocalContext.current.resources
    val name = remember(id) { resources.getResourceEntryName(id).removePrefix("art_") }
    val float = drift(6) * 2 * PI.toFloat()
    val time = remember(id) { Animatable(0f) }
    LaunchedEffect(id) { time.animateTo(1f, tween(1500, easing = LinearEasing)) }
    val light = look.accent
    Pieces(
        name, size,
        modifier.graphicsLayer {
            rotationZ = lean * 5f
            (1f - kotlin.math.abs(lean) * .18f).let { scaleX = it; scaleY = it }
        }.drawBehind {
            val r = this.size.minDimension * (.5f + sin(float) * .03f)
            drawCircle(Brush.radialGradient(listOf(light.copy(alpha = .26f), Color.Transparent), radius = r), r)
        },
    ) { i ->
        val raw = ((time.value - (i * .05f).coerceAtMost(.45f)) / .5f).coerceIn(0f, 1f)
        val t = over.transform(raw)
        alpha = (raw * 4).coerceAtMost(1f)
        scaleX = t; scaleY = t
        // The pieces in front move further, so the picture gets depth when it is swiped.
        translationX = -lean * size.toPx() * (.3f + i * .07f)
        translationY = sin(float + i * 1.7f) * (if (i == 0) 5.dp else 9.dp).toPx() * raw
    }
}

@Composable
fun Blank(art: Int, title: String, text: String) = Column(
    Modifier.fillMaxWidth().padding(vertical = 26.dp, horizontal = 26.dp), Arrangement.spacedBy(7.dp), Alignment.CenterHorizontally,
) {
    Art(art, 190.dp)
    Txt(title, size = 20, weight = FontWeight.SemiBold, align = TextAlign.Center)
    Txt(text, color = look.muted, align = TextAlign.Center)
}
