package app.telelink

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/** Comes up when the picture at the top right is held: the accounts to switch to, and one more. */
@Composable
fun Accounts(store: Store, on: Boolean, close: () -> Unit) = Sheet(on, close) {
    SheetTitle("Accounts")
    store.everyAccount().forEach { a ->
        val here = a.slot == store.account
        Row(
            Modifier.arrive().fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(look.accent.copy(alpha = if (here) .13f else 0f))
                .selectable(here, role = Role.RadioButton) { close(); store.switchTo(a.slot) }.heightIn(min = 72.dp).padding(12.dp, 9.dp),
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            Face(a.id, a.name, a.photo, 52.dp)
            Column(Modifier.weight(1f)) {
                Txt(a.name, size = 17, weight = FontWeight.SemiBold, lines = 1)
                Txt(if (here) "Open now" else if (a.unread > 0) "New messages" else "All read", size = 14, color = look.muted, lines = 1)
            }
            if (here) Icon(R.drawable.ic_check_circle_fill, "Open now", look.accent)
            else if (a.unread > 0) Box(Modifier.clip(CircleShape).background(look.unread).padding(9.dp, 3.dp)) { Txt("${a.unread}", size = 13, weight = FontWeight.Bold, color = look.onUnread) }
        }
    }
    if (store.mayAdd) Row(
        Modifier.arrive().fillMaxWidth().clip(RoundedCornerShape(22.dp)).selectable(false, role = Role.Button) { close(); store.addAccount() }.heightIn(min = 72.dp).padding(12.dp, 9.dp),
        Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
    ) {
        Box(Modifier.size(52.dp).clip(CircleShape).background(look.accent.copy(alpha = .15f)), Alignment.Center) { Icon(R.drawable.ic_plus, null, look.accent, 24.dp) }
        Column { Txt("Add account", size = 17, weight = FontWeight.SemiBold); Txt("All of them stay connected", size = 14, color = look.muted) }
    } else Txt("Three accounts is the most Telegram gives an app without Premium.", Modifier.padding(12.dp, 6.dp), 14, color = look.muted)
}
