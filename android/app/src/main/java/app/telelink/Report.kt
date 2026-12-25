package app.telelink

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import uniffi.telelink_core.ReportStep
import uniffi.telelink_core.reportRequest
import uniffi.telelink_core.reportStep

/** Sends a chat, or some of its [messages], to Telegram's moderators. Telegram asks its own questions on the way. Closed while [messages] is null. */
@Composable
fun ReportSheet(store: Store, chat: Long, messages: List<Long>?, close: () -> Unit) {
    var step by remember(messages) { mutableStateOf<ReportStep?>(null) }
    var text by remember(messages) { mutableStateOf("") }
    val single = remember { mutableStateOf(false) }
    if (messages != null) single.value = messages.isNotEmpty()
    fun send(option: String) {
        store.ask(JSONObject(reportRequest(chat, messages ?: return, option, text))) {
            val next = reportStep(it.toString())
            if (next is ReportStep.Choose || next is ReportStep.Write) step = next
            else {
                store.problem = when (next) {
                    is ReportStep.Failed -> next.text
                    is ReportStep.Messages -> "Telegram wants to know which message. Hold it in the chat and choose Report."
                    else -> "Thank you. Telegram's moderators will look at it."
                }
                close()
            }
        }
    }
    Sheet(messages != null, close) {
        when (val now = step) {
            is ReportStep.Choose -> {
                SheetTitle(now.title)
                now.options.forEach { o -> SheetRow(R.drawable.ic_flag, o.text) { send(o.id) } }
            }
            is ReportStep.Write -> {
                SheetTitle("Tell the moderators more")
                FormField("What happened?", text) { text = it }
                Pill("Send report", Modifier.fillMaxWidth().padding(top = 8.dp)) { if (now.optional || text.isNotBlank()) send(now.option) }
            }
            else -> {
                SheetTitle(if (single.value) "Report this message?" else "Report this chat?")
                Txt("It goes to Telegram's moderators, who may ask what is wrong. The other side is not told who reported it.", Modifier.padding(horizontal = 6.dp), color = look.muted)
                SheetRow(R.drawable.ic_flag, "Report", true) { send("") }
                SheetRow(R.drawable.ic_x, "Cancel", tap = close)
            }
        }
    }
}
