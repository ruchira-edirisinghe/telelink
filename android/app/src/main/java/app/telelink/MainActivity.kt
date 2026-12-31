package app.telelink

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.LocalIndication
import androidx.compose.ui.platform.AndroidUiDispatcher
import androidx.compose.ui.platform.createLifecycleAwareWindowRecomposer
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import android.Manifest
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import uniffi.telelink_core.CallStage
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import kotlinx.coroutines.delay
import uniffi.telelink_core.Filter
import uniffi.telelink_core.Login

@OptIn(androidx.compose.ui.InternalComposeUiApi::class, androidx.compose.ui.ExperimentalComposeUiApi::class)
class MainActivity : ComponentActivity() {
    private val store get() = (application as TeleLinkApp).store

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        Pace.read(this)
        Pace.want(store.pref("motion") != "0")
        // Someone who comes from a notification wants the message, not a show.
        launching = savedInstanceState == null && Pace.on && intent?.hasExtra("chat") != true && intent?.hasExtra("answer") != true && store.live == null
        Player.pace(store.pref("speed").toFloatOrNull() ?: 1f)
        follow(intent)
        // Our own clock, so one switch stops every animation in the app.
        val clock = window.decorView.createLifecycleAwareWindowRecomposer(AndroidUiDispatcher.CurrentThread + Pace, lifecycle)
        setContent(clock) {
            LaunchedEffect(store.pref("motion")) { Pace.want(store.pref("motion") != "0") }
            // Secret and disappearing things must not end up in screenshots or the list of recent apps.
            // With the app lock on, the list of recent apps shows no chats either. Older phones can only do both at once.
            val lock = store.hasLock
            val newer = android.os.Build.VERSION.SDK_INT >= 33
            if (newer) LaunchedEffect(lock) { setRecentsScreenshotEnabled(!lock) }
            val hidden = store.pref("no-capture") == "1" || (lock && !newer) || !store.demo && (store.open?.let { it.secret != null || it.protected } == true || store.viewing?.once == true)
            LaunchedEffect(hidden) { if (hidden) window.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE) else window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE) }
            // Nobody may draw over the fields for the login code and the password, or over the app lock.
            val alone = store.login != Login.Ready || store.locked
            if (android.os.Build.VERSION.SDK_INT >= 31) LaunchedEffect(alone) { window.setHideOverlayWindows(alone) }
            LaunchedEffect(store.live != null) { overLock() }
            val system = isSystemInDarkTheme()
            // The evening look follows the clock.
            val hour by androidx.compose.runtime.produceState(java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY)) {
                while (true) { delay(60_000); value = java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY) }
            }
            // The first screens lie over pictures of the night.
            val early = !store.welcomed || !store.agreed || store.needsGuide || !store.started || store.login != Login.Ready
            val theme = if (early) null else store.theme(store.isDark(system, hour))
            val colors = remember(theme) { (theme?.colors ?: uniffi.telelink_core.plainTheme("lagoon", true).colors).palette }
            LaunchedEffect(colors.dark) {
                val clear = android.graphics.Color.TRANSPARENT
                val style = if (colors.dark) SystemBarStyle.dark(clear) else SystemBarStyle.light(clear, clear)
                enableEdgeToEdge(style, style)
            }
            CompositionLocalProvider(
                LocalLook provides colors,
                LocalFont provides typeface(store.pref("font")),
                LocalLongClock provides (store.pref("clock") == "24"),
                LocalClearGlass provides (store.pref("glass") == "1"),
                LocalMotion provides Pace.on,
                LocalIndication provides Springy,
                LocalTextScale provides (store.pref("text").toIntOrNull() ?: 100) / 100f,
            ) {
                Box(Modifier.fillMaxSize().putsKeysAway().background(look.base)) {
                    var leaving by remember { mutableStateOf(!launching) }
                    val near by animateFloatAsState(if (leaving) 1f else .9f, spring(.8f, Spring.StiffnessMediumLow))
                    // The first screen is made while the launch animation still covers it.
                    Box(Modifier.fillMaxSize().graphicsLayer { scaleX = near; scaleY = near }) { TeleLink(store, answer) { answer = false } }
                    if (launching) Launch({ store.ready }, { leaving = true }) { launching = false }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    /** A tap on a notification. */
    private fun follow(intent: Intent?) {
        val chat = intent?.getLongExtra("chat", 0) ?: 0
        if (chat != 0L) { store.switchTo(intent?.getIntExtra("account", store.account) ?: store.account); store.openChat(chat) }
        if (intent?.getStringExtra("answer") == Alerts.PASS) answer = true
        intent?.removeExtra("chat")
        intent?.removeExtra("answer")
    }

    private fun overLock() {
        // An incoming call has to be seen on a locked phone; nothing else may.
        val ringing = store.live != null
        if (android.os.Build.VERSION.SDK_INT >= 27) { setShowWhenLocked(ringing); setTurnScreenOn(ringing) }
    }

    private var launching by mutableStateOf(false)
    private var answer by mutableStateOf(false)

    override fun onStart() {
        super.onStart()
        Beat.awake = true
        Pace.read(this)
        store.foreground(true)
    }

    override fun onStop() {
        store.foreground(false)
        Beat.awake = false
        super.onStop()
    }
}

enum class Tab(val title: String, val icon: Int, val active: Int) {
    Chats("Chats", R.drawable.ic_chat_circle, R.drawable.ic_chat_circle_fill),
    Calls("Calls", R.drawable.ic_phone, R.drawable.ic_phone_fill),
    People("People", R.drawable.ic_users, R.drawable.ic_users_fill),
    Settings("Settings", R.drawable.ic_gear_six, R.drawable.ic_gear_six_fill),
}

/** Who a call is with. */
data class Talk(val id: Long, val name: String, val avatar: String?, val group: Boolean, val video: Boolean, val user: Long = 0)

@Composable
fun TeleLink(store: Store, answer: Boolean, answered: () -> Unit) {
    var talk by remember { mutableStateOf<Talk?>(null) }
    /** A call waiting for the microphone permission. */
    var wanted by remember { mutableStateOf<Talk?>(null) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val allow = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { ok ->
        val w = wanted
        wanted = null
        if (ok[Manifest.permission.RECORD_AUDIO] != true) store.problem = "Calls need the microphone."
        else if (w != null) store.calling.start(w.user, w.video) else store.calling.accept()
    }
    fun permissions(video: Boolean) = if (video) arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA) else arrayOf(Manifest.permission.RECORD_AUDIO)
    fun ready(video: Boolean) = permissions(video).all { androidx.core.content.ContextCompat.checkSelfPermission(context, it) == android.content.pm.PackageManager.PERMISSION_GRANTED }
    LaunchedEffect(wanted) { wanted?.let { if (ready(it.video)) { store.calling.start(it.user, it.video); wanted = null } else allow.launch(permissions(it.video)) } }
    val accept = { store.live?.let { if (ready(it.video)) store.calling.accept() else allow.launch(permissions(it.video)) }; Unit }
    LaunchedEffect(answer, store.live?.id) { if (answer && store.live != null) { answered(); accept() } }
    val call: (Talk) -> Unit = {
        if (store.demo) talk = it
        else if (it.group || it.user == 0L) store.problem = "Group calls are not in this version yet."
        else wanted = it
    }
    val covered = store.locked && store.welcomed && store.agreed && store.login == Login.Ready
    Box(Modifier.fillMaxSize().background(look.base)) {
        // Screen readers must not read out what the lock covers.
        Box(if (covered) Modifier.fillMaxSize().clearAndSetSemantics {} else Modifier.fillMaxSize()) {
        if (!store.welcomed || !store.agreed) Onboarding(store)
        else if (store.needsGuide) ApiGuide(store)
        else if (!store.started || store.login != Login.Ready) LoginScreen(store)
        else {
            // The list steps back a little while a chat comes in over it.
            val away by animateFloatAsState(if (store.open != null || store.pages.isNotEmpty()) 1f else 0f, spring(1f, Spring.StiffnessMediumLow))
            Box(Modifier.fillMaxSize().graphicsLayer { translationX = -away * size.width * .22f }) { Home(store, call) }
            Pushed(store.open != null, { store.closeChat() }) { ChatScreen(store, call) }
            // Each page keeps its content while it slides away.
            Pages(store)
            Overlays(store)
            if (!store.prepared && !store.demo) Prepare(store)
            AnimatedVisibility(store.setup.running, enter = fadeIn(), exit = fadeOut(tween(420))) { SettingUp(store) }
            Leaving(store)
        }
        }
        if (covered) LockScreen(store)
        AnimatedVisibility(talk != null, enter = fadeIn() + slideInVertically { it / 6 }, exit = fadeOut() + slideOutVertically { it / 6 }) {
            var last by remember { mutableStateOf(talk) }
            if (talk != null) last = talk
            last?.let { CallScreen(it, problem = { p -> store.problem = p }) { talk = null } }
        }
        BackHandler(talk != null) { talk = null }
        store.live?.let { c ->
            if (c.stage is CallStage.Incoming) Ringing(c, { store.calling.end() }, accept)
            else CallScreen(Talk(c.userId, c.name, c.avatar, false, c.video, c.userId), store.calling, c.emoji, { store.problem = it }) { store.calling.end() }
        }
        Problem(store)
    }
}

@Composable
private fun Pages(store: Store) {
    val depth = store.pages.size
    AnimatedContent(
        store.pages.toList(), Modifier.fillMaxSize(),
        {
            if (targetState.size > initialState.size) slideInHorizontally { it } togetherWith slideOutHorizontally { -it / 4 }
            else slideInHorizontally { -it / 4 } togetherWith slideOutHorizontally { it }
        },
    ) { pages -> pages.lastOrNull()?.let { if (it == "root") Rooted(store) else SettingsPageScreen(store, it) } }
    BackHandler(depth > 0) { store.closePage() }
}

/** The settings as opened from the picture at the top right. */
@Composable
private fun Rooted(store: Store) = Box(Modifier.fillMaxSize().background(look.base)) {
    Water()
    SettingsScreen(store)
    Box(Modifier.align(Alignment.TopEnd).statusBarsPadding().padding(12.dp, 8.dp)) { Round(R.drawable.ic_x, "Close", fill = look.solid) { store.closePage() } }
}

@Composable
private fun Pushed(on: Boolean, back: () -> Unit, content: @Composable () -> Unit) {
    AnimatedVisibility(on, enter = slideInHorizontally(spring(.9f, Spring.StiffnessMediumLow)) { it }, exit = slideOutHorizontally(spring(1f, Spring.StiffnessMediumLow)) { it }) { content() }
    BackHandler(on, back)
}

@Composable
private fun Problem(store: Store) {
    var text by remember { mutableStateOf("") }
    store.problem?.let { text = it }
    LaunchedEffect(store.problem) {
        if (store.problem == null) return@LaunchedEffect
        delay(maxOf(5000L, store.problem.orEmpty().length * 60L)) // long enough to read it
        store.problem = null
    }
    AnimatedVisibility(store.problem != null, enter = slideInVertically(spring(.62f, Spring.StiffnessMediumLow)) { -it / 5 } + fadeIn(), exit = slideOutVertically { -it / 5 } + fadeOut()) { Box(Modifier.fillMaxSize().statusBarsPadding().padding(14.dp), Alignment.TopCenter) {
        Txt(
            text,
            Modifier.clip(RoundedCornerShape(20.dp)).background(look.text).clickable { store.problem = null }
                .padding(horizontal = 18.dp, vertical = 13.dp),
            color = look.base, weight = FontWeight.Medium,
        )
    } }
}

@Composable
private fun Home(store: Store, call: (Talk) -> Unit) {
    var tab by rememberSaveable { mutableStateOf(Tab.Chats) }
    val behind = rememberLayerBackdrop()
    BackHandler(tab != Tab.Chats) { tab = Tab.Chats }
    BackHandler(tab == Tab.Chats && store.filter != Filter.All) { store.show(Filter.All) }
    var accounts by remember { mutableStateOf(false) }
    val haptic = androidx.compose.ui.platform.LocalHapticFeedback.current
    Box(Modifier.fillMaxSize()) {
        // Only this layer is seen through the glass. The bars must stay outside it.
        Box(Modifier.fillMaxSize().seen(behind)) {
            Behind(store, "home")
            AnimatedContent(tab, Modifier.fillMaxSize(), {
                val way = if (targetState.ordinal > initialState.ordinal) 1 else -1
                (slideInHorizontally(spring(.85f, Spring.StiffnessMediumLow)) { it / 5 * way } + fadeIn(tween(200))) togetherWith (slideOutHorizontally { -it / 6 * way } + fadeOut(tween(130)))
            }) { shown -> Together(shown) { when (shown) {
                Tab.Chats -> ChatsScreen(store)
                Tab.Calls -> CallsScreen(store, call)
                Tab.People -> PeopleScreen(store, call)
                Tab.Settings -> SettingsScreen(store)
            } } }
        }
        CompositionLocalProvider(LocalBackdrop provides behind) {
            AnimatedVisibility(tab != Tab.Settings && Panels.open == 0, Modifier.align(Alignment.TopEnd), scaleIn(spring(.6f, Spring.StiffnessMediumLow)) + fadeIn(), scaleOut() + fadeOut()) { Box(
                Modifier.statusBarsPadding().padding(12.dp, 8.dp).size(56.dp).glass(CircleShape)
                    .combinedClickable(
                        role = Role.Button, onClickLabel = "Open settings", onLongClickLabel = "Switch account",
                        onLongClick = { haptic.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.LongPress); accounts = true },
                    ) { store.openPage("root") }.semantics { contentDescription = "Your profile and settings" },
                Alignment.Center,
            ) { Box(Modifier.bump(store.account, .5f)) { Face(store.myId(), store.myName().ifBlank { "You" }, store.myPhoto(), 46.dp) } } }
            AnimatedVisibility(Panels.open == 0, Modifier.align(Alignment.BottomCenter), slideInVertically(spring(.8f, Spring.StiffnessMediumLow)) { it } + fadeIn(), slideOutVertically { it } + fadeOut()) { Column(
                Modifier.navigationBarsPadding().padding(horizontal = 14.dp, vertical = 10.dp),
                Arrangement.spacedBy(9.dp),
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Tabs(tab, Modifier.weight(1f)) { tab = it }
                    AnimatedVisibility(tab == Tab.Chats, enter = expandHorizontally(spring(.8f, Spring.StiffnessMediumLow)) + scaleIn(spring(.6f, Spring.StiffnessMediumLow)), exit = shrinkHorizontally() + scaleOut()) {
                        Round(R.drawable.ic_pencil_simple_bold, "New message", Modifier.padding(start = 9.dp), size = 62.dp, tint = look.onAccent, fill = look.accent) {
                            tab = Tab.People
                        }
                    }
                }
            } }
        }
    }
    Accounts(store, accounts) { accounts = false }
}

/** The tabs above the chats: everything, unread, the user's tags, and folders. */
@Composable
fun Filters(store: Store) {
    val all = listOf(Filter.All to "All", Filter.Unread to "Unread") + store.tags.map { Filter.Tag(it.id) to it.name } +
        listOf(Filter.Groups to "Groups", Filter.Channels to "Channels") + store.folders.map { Filter.Folder(it.id) to it.name }
    val (away, news) = store.boxed
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
    Row(Modifier.weight(1f).clip(CircleShape).horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
        all.forEach { (f, name) ->
            val on = store.filter == f
            val fill by animateFloatAsState(if (on) 1f else 0f)
            Box(
                Modifier.height(38.dp).clip(CircleShape).background(look.accent.copy(alpha = fill))
                    .selectable(on, role = Role.Tab) { store.show(f) },
                Alignment.Center,
            ) { Row(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(7.dp), Alignment.CenterVertically) {
                store.tags.find { f == Filter.Tag(it.id) }?.takeIf { !on }?.let { TagDot(it) }
                Txt(name, size = 14, weight = FontWeight.SemiBold, color = lerp(look.text, look.onAccent, fill), lines = 1)
            } }
        }
        Box(Modifier.size(44.dp, 38.dp).clip(CircleShape).clickable(role = Role.Button) { store.openPage("tags") }.semantics { contentDescription = "Your tags" }, Alignment.Center) {
            Icon(R.drawable.ic_tag, null, look.accent, 20.dp)
        }
    }
    // Only there when something is in the archive.
    AnimatedVisibility(away > 0, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) { Box {
        Round(R.drawable.ic_archive, "Archived chats, $away", size = 42.dp, tint = look.accent, fill = look.card) { store.show(Filter.Archived) }
        if (news > 0) Txt("$news", Modifier.align(Alignment.TopEnd).clip(CircleShape).background(look.unread).padding(6.dp, 1.dp), 11, FontWeight.Bold, look.onUnread)
    } }
    }
}

@Composable
private fun Tabs(tab: Tab, modifier: Modifier, pick: (Tab) -> Unit) {
    val at by animateFloatAsState(tab.ordinal.toFloat(), spring(.68f, Spring.StiffnessMediumLow))
    val drop = look.accent.copy(alpha = .17f)
    Row(modifier.glass(RoundedCornerShape(32.dp)).padding(4.dp).drawBehind {
        // One drop runs from tab to tab and stretches on the way.
        val w = size.width / Tab.entries.size
        val pull = kotlin.math.abs(at - tab.ordinal).coerceAtMost(1f) * w * .16f
        drawRoundRect(drop, Offset(at * w - pull / 2, pull * .12f), Size(w + pull, size.height - pull * .24f), CornerRadius(28.dp.toPx()))
    }) {
        Tab.entries.forEach { t ->
            val on = t == tab
            Column(
                Modifier.weight(1f).height(54.dp).clip(RoundedCornerShape(28.dp)).selectable(on, role = Role.Tab) { pick(t) },
                Arrangement.Center, Alignment.CenterHorizontally,
            ) {
                Icon(if (on) t.active else t.icon, null, if (on) look.accent else look.text, modifier = Modifier.bump(on, if (on) .6f else 1f))
                Txt(t.title, size = 11, weight = FontWeight.SemiBold, color = if (on) look.accent else look.text, lines = 1)
            }
        }
    }
}
