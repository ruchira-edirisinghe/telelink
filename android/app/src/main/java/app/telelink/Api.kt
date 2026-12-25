package app.telelink

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import uniffi.telelink_core.ApiCheck
import uniffi.telelink_core.ApiStep
import uniffi.telelink_core.apiSteps
import uniffi.telelink_core.checkApi

/** Before the login: everybody brings the API details of their own Telegram app. This explains how to get them. */
@Composable
fun ApiGuide(store: Store) {
    val steps = remember { apiSteps() }
    val form = steps.size + 1
    val now = (store.guide ?: 0).coerceIn(0, form + 1)
    val go = store::openGuide
    // The details are saved.
    val ready = now > form
    BackHandler(now > 0) { if (ready || now == form && store.api != null) store.closeGuide() else go(now - 1) }
    Box(Modifier.fillMaxSize().background(look.base)) {
        Mood(R.drawable.scene_private)
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().imePadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 12.dp), Arrangement.End, Alignment.CenterVertically) {
                if (!ready) Quiet("Skip for now") { store.skipGuide() }
            }
            AnimatedContent(
                now, Modifier.weight(1f),
                {
                    val way = if (targetState > initialState) 1 else -1
                    (slideInHorizontally { way * it / 3 } + fadeIn()) togetherWith (slideOutHorizontally { -way * it / 3 } + fadeOut())
                },
            ) { page ->
                Column(
                    Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp, 8.dp),
                    Arrangement.spacedBy(13.dp, Alignment.CenterVertically), Alignment.CenterHorizontally,
                ) {
                    when (page) {
                        0 -> {
                            Art(R.drawable.art_private, 210.dp)
                            Words("Your own key to Telegram", "Telegram lets an app log in only with API details. TeleLink has none of its own, so you create yours on Telegram's website. It is free, takes three steps, and you do it only once.")
                            Aside(R.drawable.ic_shield_check, "Your details are kept encrypted on this phone and go to Telegram only.")
                            Aside(R.drawable.ic_info, "You need a Telegram account already. Telegram watches accounts in independent apps more closely, so never use yours for spam.")
                            Papers("continuing")
                        }
                        form -> ApiForm(store)
                        form + 1 -> {
                            Art(R.drawable.art_ready, 290.dp)
                            Words("You're all set", "TeleLink now has a key of its own to Telegram. From here on you only log in, like in any other Telegram app.")
                        }
                        else -> Step(page, steps)
                    }
                }
            }
            if (ready) Pill("Log in to Telegram", Modifier.fillMaxWidth().padding(24.dp, 12.dp, 24.dp, 22.dp)) { store.closeGuide() }
            else Row(Modifier.padding(12.dp), Arrangement.spacedBy(7.dp)) {
                repeat(form + 1) { Box(Modifier.height(8.dp).width(if (it == now) 26.dp else 8.dp).clip(CircleShape).background(if (it == now) look.accent else look.muted.copy(alpha = .35f))) }
            }
            if (now < form) Column(Modifier.fillMaxWidth().padding(24.dp, 2.dp, 24.dp, 10.dp), Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally) {
                Pill(if (now == 0) "Show me how" else "I have done this", Modifier.fillMaxWidth()) { go(now + 1) }
                if (now + 1 < form) Quiet(if (now == 0) "I already have my API details" else "Already completed? Enter details") { go(form) }
            }
        }
    }
}

@Composable
private fun Step(page: Int, steps: List<ApiStep>) {
    val context = LocalContext.current
    val step = steps[page - 1]
    Art(listOf(R.drawable.art_site, R.drawable.art_create, R.drawable.art_values)[(page - 1).coerceAtMost(2)], 165.dp)
    Txt("Step $page of ${steps.size}", Modifier.clip(CircleShape).background(look.accent.copy(alpha = .15f)).padding(14.dp, 5.dp), 14, FontWeight.SemiBold, look.accent)
    Words(step.title, step.text)
    if (step.values.isNotEmpty()) Column(Modifier.fillMaxWidth().resting().padding(vertical = 6.dp)) {
        step.values.forEach { v ->
            Row(Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(start = 18.dp, end = 8.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Txt(v.name, size = 13, color = look.muted)
                    Txt(v.value, size = 16, weight = FontWeight.Medium)
                }
                if (v.copy) Soft(R.drawable.ic_copy, "Copy the ${v.name.lowercase()}") {
                    context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(v.name, v.value))
                }
            }
        }
    }
    Row(
        Modifier.clip(CircleShape).background(look.accent.copy(alpha = .15f)).clickable(role = Role.Button) { openLink(context, step.url) }.padding(20.dp, 13.dp),
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Icon(R.drawable.ic_globe, null, look.accent, 20.dp)
        Txt(step.button, size = 16, weight = FontWeight.SemiBold, color = look.accent)
    }
    Aside(R.drawable.ic_info, step.hint)
}

@Composable
private fun ApiForm(store: Store) {
    // The number survives a trip to the browser. The hash is never written into the saved state.
    var id by rememberSaveable { mutableStateOf(store.api?.id?.toString().orEmpty()) }
    var hash by remember { mutableStateOf("") }
    var wrong by remember { mutableStateOf<String?>(null) }
    Image(painterResource(R.drawable.brand), null, Modifier.size(76.dp))
    Words("Enter your API details", "Copy both values from your app's page on my.telegram.org.")
    // The password type keeps the keyboard from learning the hash. It stays readable, to compare it.
    Entry("App api_id", "A number", id, KeyboardType.Number) { id = it; wrong = null }
    Entry("App api_hash", "32 letters and numbers", hash, KeyboardType.Password) { hash = it; wrong = null }
    wrong?.let { Txt(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, 15, color = look.danger, align = TextAlign.Center) }
    Pill("Save my details", Modifier.fillMaxWidth()) {
        when (val c = checkApi(id, hash)) {
            is ApiCheck.Bad -> wrong = c.text
            is ApiCheck.Good -> if (!store.keepApi(c.key)) wrong = "The details could not be kept on this phone."
        }
    }
    Quiet("Where do I find them?") { store.openGuide(1) }
    if (store.api != null) {
        Quiet("Keep the ones I have") { store.closeGuide() }
        Quiet("Remove them from this phone", look.danger) { store.forgetApi() }
    }
}

@Composable
private fun Entry(name: String, hint: String, value: String, type: KeyboardType, change: (String) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(5.dp)) {
    Txt(name, Modifier.padding(start = 18.dp), 14, color = look.muted)
    Field(value, hint, Modifier.fillMaxWidth().clip(CircleShape).background(look.solid), keyboard = KeyboardOptions(autoCorrectEnabled = false, keyboardType = type), change = change)
}

@Composable
private fun Aside(icon: Int, text: String) = Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp), Arrangement.spacedBy(10.dp)) {
    Icon(icon, null, look.accent, 19.dp)
    Txt(text, Modifier.weight(1f), 14, color = look.muted)
}
