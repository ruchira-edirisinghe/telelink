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

private class Card3(val art: Int, val title: String, val text: String)

private val cards = listOf(
    Card3(R.drawable.art_welcome, "Welcome to TeleLink", "Your Telegram chats, in a home that feels like yours."),
    Card3(R.drawable.art_fast, "No more waiting", "It keeps its own connection and mends it by itself when the network drops."),
    Card3(R.drawable.art_calls, "Hear them, see them", "Voice and video calls, end-to-end encrypted, one tap from any chat."),
    Card3(R.drawable.art_media, "Send anything", "Photos, videos, music, places, voice messages, and the stickers you already have."),
    Card3(R.drawable.art_private, "Yours alone", "Chats are locked on this phone with a key only this phone holds."),
)

@Composable
fun Onboarding(store: Store) {
    val pager = rememberPagerState { cards.size + 1 }
    val scope = rememberCoroutineScope()
    val last = pager.currentPage == cards.size
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // The picture gives way on short screens, never the words.
        val art: Dp = minOf(maxWidth * .84f, maxHeight * .44f)
        Water(lively = true)
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 12.dp), Arrangement.End, Alignment.CenterVertically) {
                if (!last && store.agreed) Txt("Skip", Modifier.clip(CircleShape).clickable(role = Role.Button) { store.welcomed() }.padding(16.dp, 12.dp), 16, FontWeight.SemiBold)
            }
            // Nothing else opens before the terms and the privacy policy are accepted.
            HorizontalPager(pager, Modifier.weight(1f), userScrollEnabled = store.agreed) { i ->
                val lean = (pager.currentPage - i + pager.currentPageOffsetFraction).coerceIn(-1f, 1f)
                Column(
                    Modifier.fillMaxSize().padding(horizontal = 26.dp).graphicsLayer { alpha = 1f - abs(lean) * .7f }, Arrangement.spacedBy(12.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
                ) {
                    if (i < cards.size) {
                        Art(cards[i].art, art, lean = lean)
                        Txt(cards[i].title, size = 32, weight = FontWeight.Bold, align = TextAlign.Center)
                        Txt(cards[i].text, size = 17, color = look.muted, align = TextAlign.Center)
                        // Telegram asks every independent app to say this up front.
                        if (i == 0) Txt("An independent app that uses the Telegram API. It is not made by Telegram.", size = 14, color = look.muted, align = TextAlign.Center)
                        if (i == 0 && !store.agreed) Papers("continuing")
                    } else {
                        Image(painterResource(R.drawable.brand), null, Modifier.size(92.dp))
                        Txt("Pick your colours", size = 32, weight = FontWeight.Bold, align = TextAlign.Center)
                        Txt("You can change them whenever you like.", size = 17, color = look.muted, align = TextAlign.Center)
                        Themes(store, Modifier.padding(horizontal = 0.dp))
                        Row(Modifier.clip(CircleShape).background(look.card).padding(4.dp)) {
                            listOf("system" to "Same as phone", "light" to "Light", "dark" to "Dark").forEach { (v, name) ->
                                val on = store.pref("mode") == v
                                Box(Modifier.clip(CircleShape).background(look.accent.copy(alpha = if (on) 1f else 0f)).clickable { store.setPref("mode", v) }.padding(16.dp, 11.dp)) {
                                    Txt(name, size = 14, weight = FontWeight.SemiBold, color = if (on) look.onAccent else look.text)
                                }
                            }
                        }
                    }
                }
            }
            Row(Modifier.padding(18.dp), Arrangement.spacedBy(7.dp)) {
                repeat(cards.size + 1) { i ->
                    val w by animateDpAsState(if (i == pager.currentPage) 26.dp else 8.dp, spring(stiffness = Spring.StiffnessMediumLow))
                    Box(Modifier.height(8.dp).width(w).clip(CircleShape).background(if (i == pager.currentPage) look.accent else look.muted.copy(alpha = .35f)))
                }
            }
            Pill(if (!store.agreed) "Agree and continue" else if (last) "Start" else "Next", Modifier.fillMaxWidth().padding(24.dp, 4.dp, 24.dp, 22.dp)) {
                store.agree()
                if (last || store.welcomed) store.welcomed() else scope.launch { pager.animateScrollToPage(pager.currentPage + 1) }
            }
        }
    }
}

@Composable
fun LoginScreen(store: Store) {
    Box(Modifier.fillMaxSize()) {
        Water(lively = true)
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
                        Ask("Your two-step password", if (step.hint.isBlank()) "The password you set in Telegram." else "Hint: ${step.hint}", "Password", KeyboardType.Password, "Log in") { store.password(it) }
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
    BasicText(text, Modifier.padding(horizontal = 10.dp), TextStyle(color = look.muted, fontSize = 14.sp, lineHeight = 20.sp, fontFamily = Onest, textAlign = TextAlign.Center))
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
