package app.telelink

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Shader
import android.graphics.Typeface
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import androidx.core.app.ServiceCompat
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.ContextCompat
import androidx.core.content.LocusIdCompat
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.createBitmap
import androidx.core.graphics.drawable.IconCompat
import uniffi.telelink_core.Change
import uniffi.telelink_core.LiveCall
import uniffi.telelink_core.Login

/** Everything that appears in the notification shade. */
class Alerts(private val app: Context) {
    private val manager = NotificationManagerCompat.from(app)
    private val threads = HashMap<String, Thread>()
    private val me = Person.Builder().setName("You").build()
    private val later = Handler(Looper.getMainLooper())
    private val tidy = Runnable { runCatching { ShortcutManagerCompat.removeAllDynamicShortcuts(app) } }

    /** What the notification of one chat says. Kept, because a picture may come after the words. */
    private class Thread(val slot: Int, val chat: Long, val title: String, val group: Boolean) {
        val lines = ArrayList<Line>()
        var photo: String? = null
        var channel = "messages"
        var open = false
        var account: String? = null
    }
    private class Line(val message: Long, val text: String, val at: Long, val who: Long, val name: String, var face: String?)

    init {
        // In case the app was stopped before it could do that.
        tidy.run()
        val ring = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
        val calls = NotificationChannel("calls", "Incoming calls", NotificationManager.IMPORTANCE_HIGH).apply {
            setSound(ring, AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build())
            enableVibration(true)
            vibrationPattern = longArrayOf(0, 900, 700)
        }
        app.getSystemService(NotificationManager::class.java).createNotificationChannels(
            listOf(
                NotificationChannel("messages", "Messages", NotificationManager.IMPORTANCE_HIGH),
                NotificationChannel("quiet", "Silent messages", NotificationManager.IMPORTANCE_LOW),
                calls,
                NotificationChannel("updates", "New versions of TeleLink", NotificationManager.IMPORTANCE_DEFAULT),
                NotificationChannel("ongoing", "Call in progress", NotificationManager.IMPORTANCE_DEFAULT).apply { setSound(null, null); setShowBadge(false) },
                NotificationChannel("stay", "Staying connected", NotificationManager.IMPORTANCE_MIN).apply { setShowBadge(false) },
            ),
        )
    }

    /** Two accounts can be in the same group. */
    private fun key(slot: Int, chat: Long) = "$slot:$chat"

    private fun tap(slot: Int, chat: Long): PendingIntent = PendingIntent.getActivity(
        app, key(slot, chat).hashCode(), Intent(app, MainActivity::class.java).putExtra("chat", chat).putExtra("account", slot).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private fun act(what: String, slot: Int, chat: Long, message: Long, open: Boolean = false): PendingIntent = PendingIntent.getBroadcast(
        app, "$what${key(slot, chat)}".hashCode(), Intent(app, Act::class.java).setAction(what).putExtra("account", slot).putExtra("chat", chat).putExtra("message", message),
        // A typed reply is written into the intent, so that one has to stay changeable.
        PendingIntent.FLAG_UPDATE_CURRENT or if (open && Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else if (open) 0 else PendingIntent.FLAG_IMMUTABLE,
    )

    private fun post(id: Int, n: Notification) {
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(app, "android.permission.POST_NOTIFICATIONS") != PackageManager.PERMISSION_GRANTED) return
        manager.notify(id, n)
    }

    fun newVersion(version: String) = post(
        "updates".hashCode(),
        NotificationCompat.Builder(app, "updates").setSmallIcon(R.drawable.ic_paper_plane_tilt_fill).setContentTitle("TeleLink $version is here")
            .setContentText("Tap to download it. Your chats stay as they are.").setAutoCancel(true)
            .setContentIntent(PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)).build(),
    )

    /** What the assistant has to say while the app is closed. */
    fun helper(text: String) = post(
        "helper".hashCode(),
        NotificationCompat.Builder(app, "messages").setSmallIcon(R.drawable.ic_robot).setContentTitle("Your assistant").setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text)).setAutoCancel(true).setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setContentIntent(PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)).build(),
    )

    /** `account` is given when there are several, so it is clear who was written to. */
    fun message(slot: Int, n: Change.Notify, showOnLock: Boolean, account: String? = null) {
        val key = key(slot, n.chatId)
        val store = (app as TeleLinkApp).store
        // In the quiet hours messages wait in the shade without a sound.
        val low = if (n.silent || store.isQuiet(java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY))) "quiet" else "messages"
        // Behind the app lock, or in a locked chat, not even the name is shown, and nobody can answer from here.
        if (store.shut || store.isLocked(slot, n.chatId)) {
            threads.remove(key)
            return post(
                key.hashCode(),
                NotificationCompat.Builder(app, low).setSmallIcon(R.drawable.ic_paper_plane_tilt_fill)
                    .setContentTitle("TeleLink").setContentText("New message").setContentIntent(tap(slot, n.chatId)).setAutoCancel(true)
                    .setCategory(NotificationCompat.CATEGORY_MESSAGE).build(),
            )
        }
        val t = threads.getOrPut(key) { Thread(slot, n.chatId, n.title.ifEmpty { "Someone" }, n.sender.isNotEmpty()) }
        // Android shows no more than this many.
        while (t.lines.size >= NotificationCompat.MessagingStyle.MAXIMUM_RETAINED_MESSAGES) t.lines.removeAt(0)
        t.lines += Line(n.messageId, n.text, System.currentTimeMillis(), n.who, n.sender.ifEmpty { t.title }, n.face)
        t.photo = n.photo
        t.channel = low
        t.open = showOnLock
        t.account = account
        show(t, false)
    }

    /** A picture that was still missing when the words came. */
    fun picture(slot: Int, n: Change.NotifyPhoto) {
        val key = key(slot, n.chatId)
        val t = threads[key] ?: return
        val who = t.lines.find { it.message == n.messageId }?.who
        if (n.face != null) t.lines.forEach { if (it.who == who) it.face = n.face }
        t.photo = n.photo ?: t.photo
        // What was swiped away does not come back for a picture.
        if (!(app as TeleLinkApp).store.shut && manager.activeNotifications.any { it.id == key.hashCode() }) show(t, true)
    }

    private fun show(t: Thread, again: Boolean) {
        val key = key(t.slot, t.chat)
        val style = NotificationCompat.MessagingStyle(me)
        if (t.group) style.setConversationTitle(t.title).setGroupConversation(true)
        val people = t.lines.associate { it.who to Person.Builder().setName(it.name).setKey("${it.who}").setIcon(face(app, it.face, it.who, it.name)).build() }
        t.lines.forEach { style.addMessage(it.text, it.at, people[it.who]) }
        // Only what belongs to a conversation has its picture in front, instead of the sign of the app.
        val chat = ShortcutInfoCompat.Builder(app, key).setLongLived(true).setShortLabel(t.title).setIcon(face(app, t.photo, t.chat, t.title)).setLocusId(LocusIdCompat(key))
            .setIntent(Intent(app, MainActivity::class.java).setAction(Intent.ACTION_VIEW).putExtra("chat", t.chat).putExtra("account", t.slot))
        if (!t.group) people.values.last().let(chat::setPerson)
        val talk = chat.build()
        runCatching { ShortcutManagerCompat.pushDynamicShortcut(app, talk) }
        val last = t.lines.last().message
        val answer = NotificationCompat.Action.Builder(R.drawable.ic_arrow_bend_up_left, "Reply", act("reply", t.slot, t.chat, last, true))
            .addRemoteInput(RemoteInput.Builder("text").setLabel("Reply").build()).setAllowGeneratedReplies(true).build()
        post(
            key.hashCode(),
            NotificationCompat.Builder(app, t.channel).setShortcutInfo(talk)
                .setSmallIcon(R.drawable.ic_paper_plane_tilt_fill).setStyle(style).setContentIntent(tap(t.slot, t.chat)).setAutoCancel(true).setSubText(t.account)
                .setLargeIcon(t.photo?.let(::round)).setCategory(NotificationCompat.CATEGORY_MESSAGE).setSilent(again)
                .setVisibility(if (t.open) NotificationCompat.VISIBILITY_PUBLIC else NotificationCompat.VISIBILITY_PRIVATE)
                .addAction(answer).addAction(R.drawable.ic_checks_bold, "Mark as read", act("read", t.slot, t.chat, last)).build(),
        )
        // Android has its own copy for the notification now. The list behind the sign of the app on the home screen
        // must not say who was written with.
        later.removeCallbacks(tidy)
        later.postDelayed(tidy, 3000)
    }

    /** The names and pictures of an account that was left do not stay behind in Android. */
    fun forget(slot: Int) {
        threads.values.filter { it.slot == slot }.forEach { clear(slot, it.chat) }
        val all = ShortcutManagerCompat.getShortcuts(app, ShortcutManagerCompat.FLAG_MATCH_DYNAMIC or ShortcutManagerCompat.FLAG_MATCH_CACHED)
        ShortcutManagerCompat.removeLongLivedShortcuts(app, all.map { it.id }.filter { it.startsWith("$slot:") })
    }

    /** A chat that was just locked: Android must not know it any longer. */
    fun hide(slot: Int, chat: Long) {
        clear(slot, chat)
        ShortcutManagerCompat.removeLongLivedShortcuts(app, listOf(key(slot, chat)))
    }

    fun clear(slot: Int, chat: Long) {
        threads.remove(key(slot, chat))
        manager.cancel(key(slot, chat).hashCode())
    }

    fun incoming(call: LiveCall) {
        val who = caller(call)
        val open = PendingIntent.getActivity(
            app, 7, Intent(app, MainActivity::class.java).putExtra("answer", PASS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val show = PendingIntent.getActivity(
            app, 8, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE,
        )
        post(
            RINGING,
            NotificationCompat.Builder(app, "calls").setSmallIcon(R.drawable.ic_phone_fill)
                .setStyle(NotificationCompat.CallStyle.forIncomingCall(who, act("decline", 0, call.id.toLong(), 0), open))
                .setContentText(if (call.video) "Video call" else "Voice call").setCategory(NotificationCompat.CATEGORY_CALL)
                .setPriority(NotificationCompat.PRIORITY_MAX).setFullScreenIntent(show, true).setOngoing(true).build()
                .apply { flags = flags or Notification.FLAG_INSISTENT },
        )
    }

    fun stopRinging() = manager.cancel(RINGING)

    private fun caller(call: LiveCall) = call.name.ifEmpty { "Someone" }.let { Person.Builder().setName(it).setImportant(true).setIcon(face(app, call.avatar, call.userId, it)).build() }

    /** Stays in the notification bar during a call: who it is, how long it takes, and a button to hang up. */
    fun ongoing(call: LiveCall, since: Long): Notification {
        val who = caller(call)
        val back = PendingIntent.getActivity(app, 8, Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE)
        return NotificationCompat.Builder(app, "ongoing").setSmallIcon(R.drawable.ic_phone_fill)
            .setStyle(NotificationCompat.CallStyle.forOngoingCall(who, act("decline", 0, call.id.toLong(), 0)))
            .setContentText(if (since == 0L) "Connecting" else if (call.video) "Video call" else "Voice call").setCategory(NotificationCompat.CATEGORY_CALL)
            .setContentIntent(back).setOngoing(true).setSilent(true).setUsesChronometer(since != 0L).setShowWhen(since != 0L).setWhen(since).build()
    }

    /** From Android 14 on, calls fill the screen only when the user allows it. */
    val fullScreen get() = Build.VERSION.SDK_INT < 34 || app.getSystemService(NotificationManager::class.java).canUseFullScreenIntent()

    fun allowFullScreen() {
        if (Build.VERSION.SDK_INT >= 34) runCatching {
            app.startActivity(Intent(android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, android.net.Uri.parse("package:${app.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    fun staying(text: String): Notification = NotificationCompat.Builder(app, "stay").setSmallIcon(R.drawable.ic_paper_plane_tilt_fill)
        .setContentTitle(text).setOngoing(true).setSilent(true)
        .setContentIntent(PendingIntent.getActivity(app, 9, Intent(app, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)).build()

    companion object {
        private const val RINGING = 2
        /**
         * Any app may open TeleLink's first screen and add what it likes. Only our own notification knows
         * this word, so nobody else can pick up a call and listen in.
         */
        val PASS: String = java.util.UUID.randomUUID().toString()
    }
}

/** A picture from Telegram as a circle, as Android wants it for people. */
private fun round(path: String): Bitmap? {
    val from = BitmapFactory.decodeFile(path) ?: return null
    val side = minOf(from.width, from.height)
    val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = BitmapShader(from, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP) }
    return createBitmap(side, side).also { Canvas(it).drawCircle(side / 2f, side / 2f, side / 2f, ink) }
}

/** The same picture as in the list of chats: the photo, or else the first letter on a colour. */
private fun face(app: Context, path: String?, id: Long, name: String): IconCompat {
    val picture = path?.let(::round) ?: createBitmap(160, 160).also {
        val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = faceColor(id).toArgb() }
        val paper = Canvas(it)
        paper.drawCircle(80f, 80f, 80f, ink)
        // A bare phone number has no letter to show.
        if (name.trim().firstOrNull() == '+') ContextCompat.getDrawable(app, R.drawable.ic_user)?.mutate()?.apply { setTint(android.graphics.Color.WHITE); setBounds(43, 43, 117, 117); draw(paper) }
        else {
            ink.apply { color = android.graphics.Color.WHITE; textSize = 66f; textAlign = Paint.Align.CENTER; typeface = Typeface.DEFAULT_BOLD }
            paper.drawText(name.initial(), 80f, 80f - (ink.ascent() + ink.descent()) / 2, ink)
        }
    }
    return IconCompat.createWithBitmap(picture)
}

/** The buttons on a notification. */
class Act : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as TeleLinkApp
        val chat = intent.getLongExtra("chat", 0)
        val message = intent.getLongExtra("message", 0)
        val slot = intent.getIntExtra("account", 0)
        when (intent.action) {
            "reply" -> {
                val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence("text")?.toString().orEmpty()
                app.store.reply(slot, chat, text)
                app.store.read(slot, chat, message)
            }
            "read" -> app.store.read(slot, chat, message)
            "decline" -> app.store.calling.end()
        }
        if (intent.action != "decline") app.alerts.clear(slot, chat)
    }
}

/**
 * Keeps the connection open while the app is closed. Messages and calls then arrive without Google's push
 * service, so it works the same on phones that do not have it.
 */
class Stay : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as TeleLinkApp
        val busy = app.store.calling.active
        var type = 0
        if (Build.VERSION.SDK_INT >= 34) type = ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
        // Android only lets a closed app use the microphone when its service says so.
        if (busy && Build.VERSION.SDK_INT >= 30) {
            fun has(p: String) = ContextCompat.checkSelfPermission(this, p) == PackageManager.PERMISSION_GRANTED
            if (has(android.Manifest.permission.RECORD_AUDIO)) type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            if (has(android.Manifest.permission.CAMERA)) type = type or ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA
        }
        runCatching { ServiceCompat.startForeground(this, 1, app.store.live?.takeIf { busy }?.let { app.alerts.ongoing(it, app.store.calling.since) } ?: app.alerts.staying("Connected for new messages"), type) }
            .onFailure { stopSelf() }
        return START_STICKY
    }

    companion object {
        fun update(app: Context, store: Store) {
            val on = store.calling.active || (!store.demo && store.login == Login.Ready && store.pref("background") == "1")
            val intent = Intent(app, Stay::class.java)
            // Android refuses this when the app has just been put away; the next opening tries again.
            if (on) runCatching { ContextCompat.startForegroundService(app, intent) } else app.stopService(intent)
        }
    }
}

class Boot : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as TeleLinkApp
        // Creating the store connects; once it is logged in, it starts the service itself.
        if (intent.action == Intent.ACTION_BOOT_COMPLETED) app.store
    }
}

/** Switches the launcher icon. */
object Launcher {
    private val all = mapOf("neon" to "IconNeon", "light" to "IconLight", "sunset" to "IconSunset", "mono" to "IconMono")
    private var now: String? = null

    fun use(app: Context, name: String) {
        if (name == now || name !in all) return
        now = name
        val on = PackageManager.COMPONENT_ENABLED_STATE_ENABLED
        val off = PackageManager.COMPONENT_ENABLED_STATE_DISABLED
        // The new one goes on first, so the launcher never sees the app without an icon.
        for ((key, alias) in all.entries.sortedByDescending { it.key == name }) {
            val part = ComponentName(app.packageName, "app.telelink.$alias")
            val want = if (key == name) on else off
            val has = app.packageManager.getComponentEnabledSetting(part)
            val same = has == want || (has == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT && (key == "neon") == (key == name))
            if (!same) app.packageManager.setComponentEnabledSetting(part, want, PackageManager.DONT_KILL_APP)
        }
    }
}
