package app.telelink

import android.Manifest
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.telelink_core.paper
import kotlin.math.abs
import kotlinx.coroutines.launch
import uniffi.telelink_core.Login

private class Scene(val picture: Int, val title: String, val text: String)

private val scenes = listOf(
    Scene(R.drawable.scene_hello, "Your chats, in calm water", "All of your Telegram, in an app that is quick, simple and looks the way you like."),
    Scene(R.drawable.scene_together, "Close, however far", "Messages, voice and video calls, photos and files. One tap from any chat."),
    Scene(R.drawable.scene_private, "Yours alone", "Chats are encrypted on this phone. No ads of our own, no tracking, no password unless you want one."),
    Scene(R.drawable.scene_together, "Used TeleLink before?", "Bring your theme, text size and other settings along. On your other device, open Settings, Settings file, and save them to a file."),
)

/** A picture over the whole screen. It moves less than the finger, so it seems to lie deeper. */
@Composable
private fun Backdrop(picture: Int, lean: () -> Float = { 0f }) = Image(
    painterResource(picture), null,
    Modifier.fillMaxSize().graphicsLayer { val s = 1.08f; scaleX = s; scaleY = s; translationX = lean() * size.width * .04f }, contentScale = androidx.compose.ui.layout.ContentScale.Crop,
)

/** Behind the login and other forms: the picture is only a mood there, so everything can be read. */
@Composable
fun Mood(picture: Int = R.drawable.scene_hello) {
    Backdrop(picture)
    Box(Modifier.fillMaxSize().background(look.base.copy(alpha = .76f)))
}

@Composable
fun Onboarding(store: Store) {
    val pager = rememberPagerState { scenes.size }
    val scope = rememberCoroutineScope()
    val last = pager.currentPage == scenes.size - 1
    val base = look.base
    // Some file managers call it a text and some nothing at all, so every file can be picked.
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { if (it != null) store.loadSettings(it) }
    Box(Modifier.fillMaxSize().background(base)) {
        // Nothing else opens before the terms and the privacy policy are accepted.
        HorizontalPager(pager, Modifier.fillMaxSize(), beyondViewportPageCount = 1, userScrollEnabled = store.agreed) { i ->
            fun lean() = (pager.currentPage - i + pager.currentPageOffsetFraction).coerceIn(-1f, 1f)
            Box(Modifier.fillMaxSize().clip(androidx.compose.ui.graphics.RectangleShape)) { Backdrop(scenes[i].picture) { lean() * 8 } }
        }
        Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Brush.verticalGradient(.36f to Color.Transparent, .68f to base.copy(alpha = .86f), 1f to base)))
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().height(60.dp).padding(start = 20.dp, end = 8.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Image(painterResource(R.drawable.brand), null, Modifier.size(34.dp))
                Txt("TeleLink", Modifier.weight(1f), 19, FontWeight.Bold, Color.White)
                if (!last && store.agreed) Quiet("Skip", Color.White) { store.welcomed() }
            }
            androidx.compose.foundation.layout.Spacer(Modifier.weight(1f))
            AnimatedContent(pager.currentPage, transitionSpec = { (fadeIn(tween(260, 80)) + slideInVertically { it / 8 }) togetherWith fadeOut(tween(120)) }) { i ->
                Column(Modifier.fillMaxWidth().padding(horizontal = 26.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                    Txt(scenes[i].title, size = 33, weight = FontWeight.Bold, color = Color.White, align = TextAlign.Center)
                    Txt(scenes[i].text, size = 17, color = Color(0xFFD5D8DE), align = TextAlign.Center)
                }
            }
            Row(Modifier.padding(20.dp), Arrangement.spacedBy(7.dp)) {
                repeat(scenes.size) { i ->
                    val w by animateDpAsState(if (i == pager.currentPage) 26.dp else 7.dp, spring(stiffness = Spring.StiffnessMediumLow))
                    Box(Modifier.height(7.dp).width(w).clip(CircleShape).background(Color.White.copy(alpha = if (i == pager.currentPage) 1f else .35f)))
                }
            }
            Pill(if (!store.agreed) "Agree and continue" else if (last) "Use my settings file" else "Next", Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
                store.agree()
                if (store.welcomed) store.welcomed() else if (last) store.pick { file.launch(arrayOf("*/*")) } else scope.launch { pager.animateScrollToPage(pager.currentPage + 1) }
            }
            // Telegram asks every independent app to say this up front.
            if (!store.agreed) Column(Modifier.padding(20.dp, 12.dp, 20.dp, 14.dp), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
                Papers("continuing")
                Txt("An independent app that uses the Telegram API. It is not made by Telegram.", size = 13, color = look.muted, align = TextAlign.Center)
            } else if (last) Box(Modifier.padding(vertical = 6.dp)) { Quiet("Skip, I'm new here", Color.White) { store.welcomed() } }
            else androidx.compose.foundation.layout.Spacer(Modifier.height(30.dp))
        }
    }
}

/** Right after the first login: what the first screens need is fetched once, with a bar to watch. */
@Composable
fun SettingUp(store: Store) {
    // Keeps its last words while it fades away.
    var s by remember { mutableStateOf(store.setup) }
    if (store.setup.running) s = store.setup
    val part by androidx.compose.animation.core.animateFloatAsState(s.percent.toInt().coerceIn(2, 100) / 100f, tween(500))
    Box(Modifier.fillMaxSize().background(look.base).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) {}) {
        Water(lively = true)
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(28.dp), Arrangement.spacedBy(14.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Art(R.drawable.art_ready, 260.dp)
            Words("Setting things up for you", "This happens only once. After it, your chats open right away.")
            val ink = look.accent
            androidx.compose.foundation.Canvas(Modifier.fillMaxWidth(.8f).height(8.dp)) {
                val round = androidx.compose.ui.geometry.CornerRadius(size.height)
                drawRoundRect(ink.copy(alpha = .2f), cornerRadius = round)
                drawRoundRect(ink, size = androidx.compose.ui.geometry.Size(size.width * part, size.height), cornerRadius = round)
            }
            Txt("${s.step}, ${s.percent}%", size = 14, color = look.muted)
            Quiet("Go to my chats now") { store.skipSetup() }
        }
    }
}

@Composable
fun LoginScreen(store: Store) {
    Box(Modifier.fillMaxSize().background(look.base)) {
        Mood()
        AnimatedContent(
            if (store.started) store.login else null, Modifier.fillMaxSize(),
            { (slideInHorizontally { it / 3 } + fadeIn()) togetherWith (slideOutHorizontally { -it / 3 } + fadeOut()) }, contentKey = { it?.let { l -> l::class } },
        ) { step ->
            Column(
                Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding().verticalScroll(rememberScrollState(), reverseScrolling = true).padding(24.dp, 26.dp),
                Arrangement.spacedBy(13.dp, Alignment.Bottom), Alignment.CenterHorizontally,
            ) {
                when (step) {
                    null -> {
                        Art(R.drawable.art_welcome, 250.dp)
                        Words("Look around", "The chat database could not be opened.")
                    }
                    is Login.Phone -> {
                        Image(painterResource(R.drawable.brand), "TeleLink", Modifier.size(104.dp))
                        Ask("Your phone number", "Telegram sends a code to a device where you are signed in, or by text message.", "+94 77 123 4567", KeyboardType.Phone, "Send code") { store.phone(it) }
                    }
                    is Login.Code -> {
                        Art(R.drawable.art_code, 210.dp)
                        Ask("Enter the code", "Look in ${step.sentTo}.", "Code", KeyboardType.Number, "Log in") { store.code(it) }
                        Quiet("Send it another way") { store.resend() }
                    }
                    is Login.Password -> {
                        Art(R.drawable.art_private, 210.dp)
                        Ask("Your Telegram password", "Your Telegram account has a two-step password, and Telegram asks for it on every new device. It is not the password of this phone." + if (step.hint.isBlank()) "" else " Hint: ${step.hint}", "Telegram password", KeyboardType.Password, "Log in") { store.password(it) }
                    }
                    is Login.Email -> {
                        Art(R.drawable.art_code, 210.dp)
                        Ask("Your email address", "Telegram wants to send this account's codes by email.", "Email", KeyboardType.Email, "Send code") { store.email(it) }
                    }
                    is Login.EmailCode -> {
                        Art(R.drawable.art_code, 210.dp)
                        Ask("Check your email", "The code went to ${step.sentTo}.", "Code", KeyboardType.Number, "Log in") { store.emailCode(it) }
                    }
                    is Login.Unsupported -> { Art(R.drawable.art_empty, 210.dp); Words("One more step elsewhere", step.reason) }
                    is Login.LoggedOut -> {
                        Art(R.drawable.art_empty, 210.dp)
                        Words("You are logged out", "Your chats are safe on Telegram.")
                    }
                    else -> { Image(painterResource(R.drawable.brand), null, Modifier.size(104.dp)); Words("Opening", "This only takes a moment.") }
                }
                if (step is Login.Phone || step is Login.Code || step is Login.Password || step is Login.Email || step is Login.EmailCode) Papers("logging in")
                // One set of details serves every account, so it stays once one of them is logged in.
                if (step is Login.Phone && store.accounts.size == 1) Quiet("Change my API details") { store.changeApi() }
                if (store.accounts.size > 1) Quiet("Back to my other account") { store.dropAccount() }
                else if (step == null || step is Login.Phone || step is Login.Unsupported) Quiet("Look around with sample chats") { store.start(true) }
            }
        }
    }
}

@Composable
fun Papers(by: String) {
    val context = LocalContext.current
    val link = TextLinkStyles(SpanStyle(color = look.accent, fontWeight = FontWeight.SemiBold))
    val text = remember(look) {
        buildAnnotatedString {
            append("By $by you agree to TeleLink's ")
            withLink(LinkAnnotation.Clickable("terms", link) { openLink(context, paper("TERMS")) }) { append("terms") }
            append(" and ")
            withLink(LinkAnnotation.Clickable("privacy", link) { openLink(context, paper("PRIVACY")) }) { append("privacy policy") }
            append(".")
        }
    }
    BasicText(text, Modifier.padding(horizontal = 10.dp), TextStyle(color = look.muted, fontSize = (14 * LocalTextScale.current).sp, lineHeight = (20 * LocalTextScale.current).sp, fontFamily = type, textAlign = TextAlign.Center))
}

@Composable
fun Quiet(text: String, color: Color = look.accent, tap: () -> Unit) = Txt(text, Modifier.clip(CircleShape).clickable(role = Role.Button, onClick = tap).padding(18.dp, 12.dp), 16, FontWeight.SemiBold, color)

@Composable
fun Words(title: String, text: String) {
    Txt(title, size = 31, weight = FontWeight.Bold, align = TextAlign.Center)
    Txt(text, Modifier.padding(bottom = 6.dp), 16, color = look.muted, align = TextAlign.Center)
}

@Composable
private fun Ask(title: String, text: String, hint: String, type: KeyboardType, button: String, go: (String) -> Unit) {
    var value by remember(title) { mutableStateOf("") }
    Words(title, text)
    Field(
        value, hint, Modifier.fillMaxWidth().clip(CircleShape).background(look.solid), keyboard = KeyboardOptions(keyboardType = type),
        hide = if (type == KeyboardType.Password) PasswordVisualTransformation() else VisualTransformation.None,
    ) { value = it }
    Pill(button, Modifier.fillMaxWidth()) { if (value.isNotBlank()) go(if (type == KeyboardType.Password) value else value.trim()) }
}

@android.annotation.SuppressLint("BatteryLife")
fun allowBackground(context: Context) {
    val package_ = Uri.parse("package:${context.packageName}")
    runCatching { context.startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, package_)) }
        .onFailure { runCatching { context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, package_)) } }
}

/** Shown once after the first login: without these two, a closed app cannot ring. */
@Composable
fun Prepare(store: Store) {
    val context = LocalContext.current
    val finish = {
        store.prepared()
        Stay.update(context.applicationContext, store)
        (context.applicationContext as TeleLinkApp).alerts.let { if (!it.fullScreen) it.allowFullScreen() }
        if (!context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName)) allowBackground(context)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { finish() }
    Box(Modifier.fillMaxSize().background(look.base).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) {}) {
        Water(lively = true)
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(24.dp), Arrangement.spacedBy(13.dp, Alignment.Bottom), Alignment.CenterHorizontally) {
            Art(R.drawable.art_bell, 270.dp)
            Words("Never miss a message", "Allow notifications, and let TeleLink stay connected while it is closed. Calls and messages then arrive on any phone, with or without Google services.")
            Pill("Turn on notifications", Modifier.fillMaxWidth()) { if (Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) else finish() }
            Quiet("Not now") { store.prepared() }
        }
    }
}
