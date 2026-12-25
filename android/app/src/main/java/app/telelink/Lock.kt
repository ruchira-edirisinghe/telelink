package app.telelink

import android.app.Activity
import android.app.KeyguardManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/**
 * Covers the chats until the phone's own fingerprint, face or PIN check says yes. It keeps people who hold
 * the unlocked phone out; the database is encrypted whether this is on or not.
 */
@Composable
fun LockScreen(store: Store) {
    val activity = LocalActivity.current
    val guard = LocalContext.current.getSystemService(KeyguardManager::class.java)
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { if (it.resultCode == Activity.RESULT_OK) store.unlocked() }
    val unlock = {
        // Taking the screen lock off the phone already needed the PIN, so there is nothing left to ask for.
        if (!guard.isDeviceSecure) { store.setPref("app-lock", "0"); store.unlocked() }
        else {
            // One call that shows whatever this phone has, from Android 8 on.
            @Suppress("DEPRECATION")
            guard.createConfirmDeviceCredentialIntent("Unlock TeleLink", null)?.let { runCatching { ask.launch(it) } }
        }
        Unit
    }
    val focus = LocalFocusManager.current
    LaunchedEffect(Unit) { focus.clearFocus(true); unlock() }
    BackHandler { activity?.moveTaskToBack(true) }
    Box(Modifier.fillMaxSize().background(look.base).clickable(remember { MutableInteractionSource() }, null) {}, Alignment.Center) {
        Water()
        Column(Modifier.padding(32.dp), Arrangement.spacedBy(20.dp), Alignment.CenterHorizontally) {
            Image(painterResource(R.drawable.brand), null, Modifier.size(104.dp))
            Txt("TeleLink is locked", size = 28, weight = FontWeight.Bold)
            Pill("Unlock", Modifier.fillMaxWidth().padding(top = 8.dp)) { unlock() }
        }
    }
}
