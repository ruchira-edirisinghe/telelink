package app.telelink

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import uniffi.telelink_core.ChatKind
import uniffi.telelink_core.ChatRow
import uniffi.telelink_core.Secret

private val quick = listOf(0 to "Off", 5 to "5 seconds", 30 to "30 seconds", 60 to "1 minute", 3600 to "1 hour", 86_400 to "1 day", 604_800 to "1 week")
/** Telegram allows ordinary chats whole days only. */
private val slow = listOf(0 to "Off", 86_400 to "1 day", 604_800 to "1 week", 2_678_400 to "1 month")

fun timerName(seconds: Int): String = (quick + slow).find { it.first == seconds }?.second ?: when {
    seconds % 86_400 == 0 -> "${seconds / 86_400} days"
    seconds % 3600 == 0 -> "${seconds / 3600} hours"
    else -> "$seconds seconds"
}

/** What a profile offers for privacy: an encrypted chat, its key, and messages that delete themselves. */
@Composable
fun Privately(store: Store, chat: ChatRow, ask: (String) -> Unit) {
    if (chat.kind != ChatKind.PERSON && !chat.canSend) return
    Column(Modifier.fillMaxWidth().clip(Card).background(look.card).padding(vertical = 4.dp)) {
        if (chat.secret != null) {
            if (chat.secret == Secret.READY) SheetRow(R.drawable.ic_key, "Compare the encryption key") { ask("key") }
            if (chat.secret != Secret.CLOSED) SheetRow(R.drawable.ic_lock_open, "End this secret chat", true) { ask("close") }
        } else if (chat.kind == ChatKind.PERSON) SheetRow(R.drawable.ic_lock, "Start a secret chat") { ask("secret") }
        if (chat.secret == null || chat.secret == Secret.READY) SheetRow(R.drawable.ic_timer, "Delete new messages after: ${timerName(chat.timer)}") { ask("timer") }
    }
}

@Composable
fun PrivateSheets(store: Store, chat: ChatRow, asked: String?, close: () -> Unit) {
    val name = chat.title.substringBefore(' ')
    @Composable
    fun Note(text: String) = Txt(text, Modifier.padding(6.dp, 0.dp, 6.dp, 6.dp), color = look.muted)
    Sheet(asked == "secret", close) {
        SheetTitle("Start a secret chat with ${chat.title}?")
        Note("Messages are encrypted from this phone to theirs. Not even Telegram can read them.")
        Note("They stay on this phone only: they don't show up on your other devices, and they are gone if you log out or remove TeleLink. $name has to come online once before you can write.")
        SheetRow(R.drawable.ic_lock_fill, "Start") { close(); store.startSecret(chat.userId) }
        SheetRow(R.drawable.ic_x, "Cancel") { close() }
    }
    Sheet(asked == "close", close) {
        SheetTitle("End this secret chat?")
        Note("Nobody can write in it any more. You can start a new one whenever you like.")
        SheetRow(R.drawable.ic_lock_open, "End it", true) { close(); store.closeSecret(chat.id) }
        SheetRow(R.drawable.ic_x, "Cancel") { close() }
    }
    Sheet(asked == "timer", close) {
        SheetTitle("Delete new messages after")
        Note(if (chat.secret != null) "The time starts when a message has been seen." else "This is for everybody in the chat, and for new messages only.")
        (if (chat.secret != null) quick else slow).forEach { (s, text) -> SheetRow(null, text, mark = chat.timer == s) { store.setTimer(chat.id, s); close() } }
    }
    Sheet(asked == "key", close) {
        var pixels by remember { mutableStateOf<List<UInt>>(emptyList()) }
        LaunchedEffect(chat.id) { store.secretPicture(chat.id) { pixels = it } }
        SheetTitle("Encryption key")
        Canvas(Modifier.align(Alignment.CenterHorizontally).size(228.dp).clip(RoundedCornerShape(22.dp)).semantics { contentDescription = "Picture of the encryption key" }) {
            val step = size.width / 12
            pixels.forEachIndexed { i, c -> drawRect(Color(0xFF000000 or c.toLong()), Offset(i % 12 * step, i / 12 * step), Size(step + 1, step + 1)) }
        }
        Note("If $name sees the same picture on their phone, nobody is reading along. Compare it face to face or in a call.")
    }
}

/** In place of the text field while a secret chat cannot be written in. */
@Composable
fun SecretState(chat: ChatRow, modifier: Modifier) = Row(
    modifier.fillMaxWidth().glass(RoundedCornerShape(26.dp)).padding(18.dp, 15.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    val waiting = chat.secret == Secret.PENDING
    Icon(if (waiting) R.drawable.ic_hourglass else R.drawable.ic_lock_open, null, look.accent, 22.dp)
    Txt(if (waiting) "Waiting for ${chat.title.substringBefore(' ')} to come online" else "This secret chat has ended", Modifier.weight(1f), weight = FontWeight.Medium)
    if (waiting) Dots(look.accent)
}
