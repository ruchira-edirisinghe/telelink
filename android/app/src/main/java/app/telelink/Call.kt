package app.telelink

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.util.Log
import android.view.WindowManager
import androidx.compose.foundation.Image
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import java.util.concurrent.Executors
import uniffi.telelink_core.LiveCall
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.view.PreviewView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.random.Random
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private val reactions = listOf(
    Triple(R.drawable.ic_heart_fill, "Heart", Color(0xFFFF7A8A)),
    Triple(R.drawable.ic_thumbs_up_fill, "Thumbs up", Color(0xFFFFC65C)),
    Triple(R.drawable.ic_balloon_fill, "Balloon", Color(0xFF7FDDD1)),
    Triple(R.drawable.ic_confetti_fill, "Confetti", Color(0xFFC9B2FF)),
    Triple(R.drawable.ic_fire_fill, "Fire", Color(0xFFFF9B5E)),
)

private class Flying(val id: Int, val icon: Int, val color: Color, val x: Float, val size: Float, val wait: Int)

/** The call screen. Without `live` it is only a preview, where just this phone's own camera works. */
@Composable
fun CallScreen(talk: Talk, live: CallEngine? = null, emoji: List<String> = emptyList(), problem: (String) -> Unit, end: () -> Unit) {
    val context = LocalContext.current
    val behind = rememberLayerBackdrop()
    var granted by remember { mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var shown by remember { mutableStateOf(talk.video && granted) }
    val camera = live?.camera ?: shown
    fun show(on: Boolean) { if (live != null) live.camera(on) else shown = on }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted = it; show(it) }
    var front by remember { mutableStateOf(true) }
    var hushed by remember { mutableStateOf(false) }
    var loud by remember { mutableStateOf(talk.video) }
    val muted = live?.muted ?: hushed
    val speaker = live?.speaker ?: loud
    val remote = live?.remote
    var light by remember { mutableStateOf(false) }
    var captions by remember { mutableStateOf(false) }
    var effects by remember { mutableStateOf(false) }
    var bars by remember { mutableStateOf(true) }
    var touched by remember { mutableIntStateOf(0) }
    var seconds by remember { mutableIntStateOf(0) }
    val flying = remember { mutableStateListOf<Flying>() }
    // The self view always rests above whatever is open at the bottom.
    var below by remember { mutableIntStateOf(0) }
    var nextId by remember { mutableIntStateOf(0) }

    LaunchedEffect(Unit) { if (talk.video && !granted) ask.launch(Manifest.permission.CAMERA) }
    LaunchedEffect(Unit) { while (true) { delay(1000); seconds++ } }
    // As in FaceTime, the controls leave after a few quiet seconds and a tap brings them back.
    LaunchedEffect(touched, bars, effects, remote != null) { if (bars && !effects && (remote != null || live == null && talk.video)) { delay(6000); bars = false } }

    val window = LocalActivity.current?.window
    DisposableEffect(window) {
        window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
    DisposableEffect(light) {
        window?.let { w -> w.attributes = w.attributes.apply { screenBrightness = if (light) 1f else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE } }
        onDispose { window?.let { w -> w.attributes = w.attributes.apply { screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE } } }
    }

    CompositionLocalProvider(LocalLook provides DarkLook) {
        BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) { detectTapGestures { bars = !bars; effects = false } }) {
            Box(Modifier.fillMaxSize().layerBackdrop(behind)) {
                if (talk.group) GroupGrid(talk) else Poster(talk)
                remote?.let { Image(it.asImageBitmap(), "${talk.name}'s camera", Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
            }
            val glow by animateFloatAsState(if (light) 1f else 0f)
            if (glow > 0f) Box(Modifier.fillMaxSize().border((26 * glow).dp, Color(0xFFFFF3DC), RoundedCornerShape(64.dp)))
            flying.forEach { f -> key(f.id) { Fly(f, maxWidth.value, maxHeight.value) { flying.remove(f) } } }

            CompositionLocalProvider(LocalBackdrop provides behind) {
                AnimatedVisibility(bars, Modifier.align(Alignment.TopCenter), fadeIn() + slideInVertically { -it }, fadeOut() + slideOutVertically { -it }) {
                    Column(
                        Modifier.fillMaxWidth().statusBarsPadding().padding(top = 26.dp, start = 24.dp, end = 24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Txt(talk.name, size = if (talk.group) 26 else 44, weight = FontWeight.Bold, color = Color.White, lines = 1)
                        Txt(
                            if (live == null) "Preview call, ${length(seconds.toUInt())}" else live.status.ifEmpty { length(live.seconds.toUInt()) },
                            size = 16, weight = FontWeight.Medium, color = Color(0xE6FFFFFF),
                        )
                        if (emoji.isNotEmpty()) {
                            Txt(emoji.joinToString("  "), Modifier.padding(top = 10.dp), 26)
                            Txt("If ${talk.name.substringBefore(' ')} sees the same four, nobody is listening in.", size = 13, color = Color(0xCCFFFFFF))
                        }
                    }
                }
                if (camera && granted) SelfView(maxWidth.value, maxHeight.value, front, bars, with(LocalDensity.current) { below.toDp().value }, live, {
                    show(false)
                    // The next try takes the other camera.
                    front = !front
                    problem("The camera could not be started. The call goes on without it.")
                }) { front = !front }
                Column(
                    Modifier.align(Alignment.BottomCenter).onSizeChanged { below = it.height }.navigationBarsPadding().padding(14.dp).fillMaxWidth(),
                    Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally,
                ) {
                    if (captions) Captions(seconds)
                    AnimatedVisibility(effects) {
                        Column(Modifier.fillMaxWidth().glass(RoundedCornerShape(30.dp)).pointerInput(Unit) { detectTapGestures { } }.padding(14.dp), Arrangement.spacedBy(12.dp)) {
                            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                                reactions.forEach { (icon, name, color) ->
                                    Box(
                                        Modifier.size(54.dp).clip(CircleShape).clickable(role = Role.Button) {
                                            repeat(12) { flying += Flying(nextId++, icon, color, Random.nextFloat(), 26f + Random.nextFloat() * 34f, Random.nextInt(700)) }
                                        }.semantics { contentDescription = name },
                                        Alignment.Center,
                                    ) { Icon(icon, null, color, 32.dp) }
                                }
                            }
                            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                                Option(R.drawable.ic_sparkle_fill, "Screen light", light, Modifier.weight(1f)) { light = !light }
                                // Captions would need sound sent to a speech service, so real calls do not have them.
                                if (live == null) Option(R.drawable.ic_closed_captioning_fill, "Captions", captions, Modifier.weight(1f)) { captions = !captions }
                            }
                        }
                    }
                    AnimatedVisibility(bars, enter = fadeIn() + slideInVertically { it }, exit = fadeOut() + slideOutVertically { it }) {
                        Row(Modifier.fillMaxWidth().glass(RoundedCornerShape(36.dp)).pointerInput(Unit) { detectTapGestures { } }.padding(vertical = 11.dp, horizontal = 6.dp), Arrangement.SpaceEvenly) {
                            Control(R.drawable.ic_speaker_high_fill, "Speaker", speaker) { if (live != null) live.speaker(!speaker) else loud = !loud; touched++ }
                            Control(if (camera) R.drawable.ic_video_camera_fill else R.drawable.ic_video_camera_slash_fill, "Camera", camera) {
                                touched++
                                if (!granted) ask.launch(Manifest.permission.CAMERA) else show(!camera)
                            }
                            Control(if (muted) R.drawable.ic_microphone_slash_fill else R.drawable.ic_microphone_fill, "Mute", muted) { if (live != null) live.mute(!muted) else hushed = !hushed; touched++ }
                            Control(R.drawable.ic_sparkle_fill, "Effects", effects) { effects = !effects }
                            Control(R.drawable.ic_phone_disconnect_fill, "End", false, Color(0xFFD93A2B), end)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Poster(talk: Talk) {
    val c = faceColor(talk.id)
    val top = lerp(c, Color(0xFF7FC9C0), .3f)
    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(lerp(top, Color.Black, .15f), lerp(c, Color.Black, .62f))))) {
        val picture = remember(talk.avatar) { talk.avatar?.let { BitmapFactory.decodeFile(it)?.asImageBitmap() } }
        if (picture != null) {
            Image(picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            // Keeps the name and the controls readable on a bright photo.
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0x8C000000), Color.Transparent, Color(0x99000000)))))
        } else Face(talk.id, talk.name, null, 210.dp, modifier = Modifier.align(Alignment.Center).clip(CircleShape).border(3.dp, Color(0x59FFFFFF), CircleShape))
    }
}

private val members = listOf("Asha", "Kasun", "Dilini", "Ravi")

/** Whoever is speaking gets more room, so a group call never becomes a wall of equal tiles. */
@Composable
private fun GroupGrid(talk: Talk) {
    var speaking by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(3500); speaking = (speaking + 1) % members.size } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    Column(
        Modifier.fillMaxSize().background(lerp(faceColor(talk.id), Color.Black, .75f)).padding(10.dp).padding(top = top + 96.dp, bottom = 160.dp),
        Arrangement.spacedBy(10.dp),
    ) {
        listOf(0, 1).forEach { r ->
            val tall by animateFloatAsState(if (speaking / 2 == r) 1.45f else 1f, spring(stiffness = Spring.StiffnessLow))
            Row(Modifier.weight(tall).fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                listOf(0, 1).forEach { i ->
                    val n = r * 2 + i
                    val on = n == speaking
                    val wide by animateFloatAsState(if (on) 1.5f else 1f, spring(stiffness = Spring.StiffnessLow))
                    val ring by animateColorAsState(if (on) DarkLook.accent else Color.Transparent)
                    Box(
                        Modifier.weight(wide).fillMaxSize().clip(RoundedCornerShape(30.dp)).background(lerp(faceColor(n + 20L), Color.Black, .35f))
                            .border(3.dp, ring, RoundedCornerShape(30.dp)),
                        Alignment.Center,
                    ) {
                        Face(n + 20L, members[n], null, 76.dp)
                        Txt(members[n], Modifier.align(Alignment.BottomStart).padding(16.dp), 15, FontWeight.SemiBold, Color.White, 1)
                    }
                }
            }
        }
    }
}

@Composable
private fun Captions(seconds: Int) {
    val lines = listOf("Hi, can you hear me?", "The rain has just started here", "Shall we meet after four?", "Great, see you there")
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(Color(0xB3000000)).padding(16.dp, 12.dp)) {
        Txt("Sample captions", size = 13, color = Color(0xCCFFFFFF))
        Txt(lines[seconds / 4 % lines.size], size = 18, weight = FontWeight.Medium, color = Color.White)
    }
}

@Composable
private fun Option(icon: Int, text: String, on: Boolean, modifier: Modifier, tap: () -> Unit) {
    val ink = if (on) Color(0xFF10201F) else Color.White
    Row(
        modifier.clip(CircleShape).background(if (on) Color.White else Color(0x26FFFFFF)).clickable(role = Role.Switch, onClick = tap)
            .semantics { stateDescription = if (on) "On" else "Off" }.padding(16.dp, 12.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        Icon(icon, null, ink, 20.dp)
        Txt(text, size = 14, weight = FontWeight.SemiBold, color = ink, lines = 1)
    }
}

@Composable
private fun Control(icon: Int, text: String, on: Boolean, fill: Color? = null, tap: () -> Unit) {
    val back = fill ?: if (on) Color.White else Color(0x33FFFFFF)
    // The word under the circle is part of the button.
    Column(
        Modifier.clip(RoundedCornerShape(24.dp)).clickable(role = Role.Button, onClick = tap)
            .semantics { if (fill == null) stateDescription = if (on) "On" else "Off" }.padding(3.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(58.dp).clip(CircleShape).background(back), Alignment.Center) { Icon(icon, null, if (on && fill == null) Color(0xFF10201F) else Color.White, 26.dp) }
        Txt(text, size = 12, weight = FontWeight.Medium, color = Color.White)
    }
}

@Composable
private fun Fly(f: Flying, width: Float, height: Float, done: () -> Unit) {
    val t = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        delay(f.wait.toLong())
        t.animateTo(1f, tween(2600, easing = LinearEasing))
        done()
    }
    if (t.value == 0f) return
    Icon(f.icon, null, f.color, f.size.dp, Modifier.graphicsLayer {
        val p = t.value
        translationX = ((width - f.size) * f.x + sin(p * 7f + f.id) * 22f).dp.toPx()
        translationY = (height * (.86f - p * .86f)).dp.toPx()
        alpha = ((1f - p) * 3f).coerceAtMost(1f)
        rotationZ = sin(p * 5f + f.id) * 16f
        (p * 8f).coerceAtMost(1f).let { scaleX = it; scaleY = it }
    })
}

/** Your own picture. It can be thrown to any corner and lands in the one it was heading for. */
@Composable
private fun SelfView(width: Float, height: Float, front: Boolean, bars: Boolean, below: Float, live: CallEngine?, lost: () -> Unit, flip: () -> Unit) {
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val w = 112f
    val h = 160f
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding().value + 14f
    fun corner(right: Boolean, low: Boolean) = with(density) {
        Offset((if (right) width - w - 14f else 14f).dp.toPx(), (if (low) height - h - below else top + if (bars) 96f else 0f).dp.toPx())
    }
    var right by remember { mutableStateOf(true) }
    var low by remember { mutableStateOf(true) }
    val at = remember { Animatable(corner(true, true), Offset.VectorConverter) }
    val settle = spring<Offset>(dampingRatio = .78f, stiffness = 320f)
    LaunchedEffect(bars, below, width, height) { at.animateTo(corner(right, low), settle) }
    val now by androidx.compose.runtime.rememberUpdatedState(bars)
    Box(
        Modifier.offset { IntOffset(at.value.x.roundToInt(), at.value.y.roundToInt()) }.size(w.dp, h.dp).clip(RoundedCornerShape(26.dp)).background(Color(0xFF1B2527))
            .pointerInput(width, height, now, below) {
                val speed = VelocityTracker()
                detectDragGestures(
                    onDragStart = { speed.resetTracking() },
                    onDragEnd = {
                        val v = speed.calculateVelocity()
                        // Where it would coast to decides the corner, so a small flick is enough.
                        val x = at.value.x + v.x * .15f + w.dp.toPx() / 2
                        val y = at.value.y + v.y * .15f + h.dp.toPx() / 2
                        right = x > width.dp.toPx() / 2
                        low = y > height.dp.toPx() / 2
                        scope.launch { at.animateTo(corner(right, low), settle, Offset(v.x, v.y)) }
                    },
                ) { change, drag ->
                    change.consume()
                    val to = at.value + drag
                    speed.addPosition(change.uptimeMillis, to)
                    scope.launch { at.snapTo(to) }
                }
            },
    ) {
        Camera(front, live, lost)
        Box(
            Modifier.align(Alignment.BottomEnd).padding(4.dp).size(48.dp).clickable(role = Role.Button, onClick = flip)
                .semantics { contentDescription = "Switch camera" },
            Alignment.Center,
        ) { Box(Modifier.size(34.dp).clip(CircleShape).background(Color(0x80000000)), Alignment.Center) { Icon(R.drawable.ic_camera_rotate_fill, null, Color.White, 19.dp) } }
    }
}

/** What a camera sees. `lost` is told when it can't be started. */
@Composable
internal fun Camera(front: Boolean, live: CallEngine?, lost: () -> Unit) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val view = remember {
        PreviewView(context).apply {
            // A texture view keeps the rounded corners and moves with the tile.
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
    }
    val preview = remember { Preview.Builder().build().apply { surfaceProvider = view.surfaceProvider } }
    var provider by remember { mutableStateOf<ProcessCameraProvider?>(null) }
    val thread = remember { Executors.newSingleThreadExecutor() }
    val frames = remember {
        val size = ResolutionSelector.Builder().setResolutionStrategy(
            ResolutionStrategy(android.util.Size(CallEngine.WIDTH, CallEngine.HEIGHT), ResolutionStrategy.FALLBACK_RULE_CLOSEST_LOWER_THEN_HIGHER),
        ).build()
        ImageAnalysis.Builder().setResolutionSelector(size).setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build().apply {
            setAnalyzer(thread) { p -> p.use { live?.send(planes(it), it.width, it.height, it.imageInfo.rotationDegrees) } }
        }
    }
    LaunchedEffect(front) {
        try {
            val p = ProcessCameraProvider.awaitInstance(context)
            provider = p
            val want = if (front) CameraSelector.DEFAULT_FRONT_CAMERA else CameraSelector.DEFAULT_BACK_CAMERA
            val use = if (p.hasCamera(want)) want else p.availableCameraInfos.firstOrNull()?.cameraSelector ?: return@LaunchedEffect lost()
            p.unbindAll()
            if (live != null) p.bindToLifecycle(owner, use, preview, frames) else p.bindToLifecycle(owner, use, preview)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // A new Android can have cameras that CameraX does not know yet.
            Log.w("TeleLink", "The camera could not be started", e)
            lost()
        }
    }
    DisposableEffect(Unit) { onDispose { provider?.unbindAll(); thread.shutdown() } }
    AndroidView({ view }, Modifier.fillMaxSize())
}

/** Copies a camera picture into the tight Y, U, V order the call engine takes. */
private fun planes(p: ImageProxy): ByteArray {
    val out = ByteArray(p.width * p.height + 2 * ((p.width + 1) / 2) * ((p.height + 1) / 2))
    var at = 0
    p.planes.forEachIndexed { i, plane ->
        val w = if (i == 0) p.width else (p.width + 1) / 2
        val h = if (i == 0) p.height else (p.height + 1) / 2
        val b = plane.buffer
        val line = ByteArray(plane.rowStride)
        for (y in 0 until h) {
            b.position(y * plane.rowStride)
            // The last line may be shorter than the others.
            val n = minOf(plane.rowStride, b.remaining())
            b.get(line, 0, n)
            if (plane.pixelStride == 1) { System.arraycopy(line, 0, out, at, w); at += w } else for (x in 0 until w) out[at++] = line[x * plane.pixelStride]
        }
    }
    return out
}

/** Someone is calling. */
@Composable
fun Ringing(call: LiveCall, decline: () -> Unit, accept: () -> Unit) {
    val talk = Talk(call.userId, call.name, call.avatar, false, call.video, call.userId)
    val beat = drift(2)
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        Poster(talk)
        Column(Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 150.dp, start = 24.dp, end = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Txt(call.name.ifBlank { "Someone" }, size = 42, weight = FontWeight.Bold, color = Color.White, lines = 1)
            Txt(if (call.video) "TeleLink video call" else "TeleLink voice call", size = 17, color = Color(0xE6FFFFFF))
        }
        Row(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 54.dp).fillMaxWidth(), Arrangement.SpaceEvenly) {
            Big(R.drawable.ic_phone_disconnect_fill, "Decline", Color(0xFFD93A2B), 0f, decline)
            Big(if (call.video) R.drawable.ic_video_camera_fill else R.drawable.ic_phone_fill, "Answer", Color(0xFF1E9E5A), beat, accept)
        }
    }
}

@Composable
private fun Big(icon: Int, text: String, fill: Color, beat: Float, tap: () -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
    Box(contentAlignment = Alignment.Center) {
        if (beat > 0f) Box(Modifier.size(78.dp).graphicsLayer { scaleX = 1f + beat * .5f; scaleY = scaleX; alpha = (1f - beat) * .6f }.clip(CircleShape).background(fill))
        Box(Modifier.size(78.dp).clip(CircleShape).background(fill).clickable(role = Role.Button, onClickLabel = text, onClick = tap), Alignment.Center) { Icon(icon, text, Color.White, 34.dp) }
    }
    Txt(text, size = 15, weight = FontWeight.Medium, color = Color.White)
}
