package app.telelink

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.util.LruCache
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A picture or a film in the phone's gallery. */
class Shot(val uri: Uri, val id: Long, val film: Boolean, val seconds: Int)

private val shots = object : LruCache<Long, ImageBitmap>((Runtime.getRuntime().maxMemory() / 10).toInt()) {
    override fun sizeOf(key: Long, value: ImageBitmap) = value.width * value.height * 4
}

private fun allowed(context: Context, what: String) = context.checkSelfPermission(what) == PackageManager.PERMISSION_GRANTED

private val galleryRights: Array<String> = when {
    Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
    Build.VERSION.SDK_INT >= 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
    else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
}

/** The newest first. Two thousand are more than anybody scrolls through here; older ones are behind "Albums". */
private fun gallery(context: Context): List<Shot> = runCatching {
    val from = MediaStore.Files.getContentUri("external")
    val kind = MediaStore.Files.FileColumns.MEDIA_TYPE
    val want = arrayOf(MediaStore.MediaColumns._ID, kind, "duration")
    val which = "$kind IN (${MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE}, ${MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO})"
    val out = ArrayList<Shot>()
    context.contentResolver.query(from, want, which, null, "${MediaStore.MediaColumns.DATE_ADDED} DESC")?.use { c ->
        while (c.moveToNext() && out.size < 2000) {
            val film = c.getInt(1) == MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO
            val home = if (film) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
            out += Shot(ContentUris.withAppendedId(home, c.getLong(0)), c.getLong(0), film, (c.getLong(2) / 1000).toInt())
        }
    }
    out
}.getOrDefault(emptyList())

private fun small(context: Context, s: Shot): ImageBitmap? = runCatching {
    if (Build.VERSION.SDK_INT >= 29) context.contentResolver.loadThumbnail(s.uri, android.util.Size(320, 320), null)
    else @Suppress("DEPRECATION") if (s.film) MediaStore.Video.Thumbnails.getThumbnail(context.contentResolver, s.id, MediaStore.Video.Thumbnails.MINI_KIND, null)
    else @Suppress("DEPRECATION") MediaStore.Images.Thumbnails.getThumbnail(context.contentResolver, s.id, MediaStore.Images.Thumbnails.MINI_KIND, null)
}.getOrNull()?.asImageBitmap()

/** One way to send something: its icon while it is open and otherwise, its name, and what a tap does. */
class Way(val icon: Int, val name: String, val open: () -> Unit)

/**
 * The gallery with the camera in it, or the files, and all other ways along the lower edge.
 * `take` gets what was chosen, and whether it goes out as it is.
 */
@Composable
fun AttachPanel(store: Store, ways: List<Way>, camera: () -> Unit, albums: () -> Unit, folders: () -> Unit, take: (List<Uri>, Boolean) -> Unit) {
    val context = LocalContext.current
    var files by remember { mutableStateOf(false) }
    var whole by remember { mutableStateOf(false) }
    val chosen = remember { mutableStateListOf<Shot>() }
    Box(Modifier.fillMaxWidth().height((LocalConfiguration.current.screenHeightDp * .68f).dp)) {
        AnimatedContent(files, label = "what is shown") { on ->
            if (on) Files(store, folders, { whole = true; files = false }) { take(listOf(it), true) } else Gallery(context, chosen, camera, albums) { take(listOf(it.uri), whole) }
        }
        Column(Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            if (chosen.isNotEmpty()) Row(Modifier.arrivePop().lifted(CircleShape).clip(CircleShape).background(look.accent).clickable(role = Role.Button) { take(chosen.map { it.uri }, whole) }.padding(26.dp, 13.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Txt("Next", size = 16, weight = FontWeight.SemiBold, color = look.onAccent)
                Txt("${chosen.size}", Modifier.bump(chosen.size.toUInt()).clip(CircleShape).background(look.onAccent.copy(alpha = .22f)).padding(9.dp, 1.dp), 14, FontWeight.Bold, look.onAccent)
            }
            Row(Modifier.lifted(CircleShape).glass(CircleShape).horizontalScroll(rememberScrollState()).padding(5.dp)) {
                Tab(R.drawable.ic_image_fill, "Gallery", !files) { files = false; whole = false; chosen.clear() }
                Tab(R.drawable.ic_file_fill, "File", files) { files = true; chosen.clear() }
                ways.forEach { Tab(it.icon, it.name, false, it.open) }
            }
        }
    }
}

@Composable
private fun Tab(icon: Int, name: String, on: Boolean, tap: () -> Unit) = Column(
    Modifier.clip(CircleShape).background(if (on) look.accent.copy(alpha = .18f) else Color.Transparent).clickable(role = Role.Tab, onClick = tap).widthIn(min = 68.dp).padding(12.dp, 8.dp),
    Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally,
) {
    val ink = if (on) look.accent else look.text
    Icon(icon, null, ink, 23.dp)
    Txt(name, size = 12, weight = FontWeight.SemiBold, color = ink, lines = 1)
}

@Composable
private fun Gallery(context: Context, chosen: MutableList<Shot>, camera: () -> Unit, albums: () -> Unit, one: (Shot) -> Unit) {
    var asked by remember { mutableIntStateOf(0) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { asked++ }
    var all by remember { mutableStateOf<List<Shot>?>(null) }
    val may = remember(asked) { galleryRights.any { allowed(context, it) } }
    val some = remember(asked) { Build.VERSION.SDK_INT >= 34 && may && !allowed(context, Manifest.permission.READ_MEDIA_IMAGES) }
    LaunchedEffect(Unit) { if (!may) ask.launch(galleryRights) }
    LaunchedEffect(asked) { if (may) all = withContext(Dispatchers.IO) { gallery(context) } }
    fun pick(s: Shot) { if (chosen.none { it.id == s.id }) { if (chosen.size < 20) chosen += s } else chosen.removeAll { it.id == s.id } }
    val tile: @Composable (Shot, Modifier) -> Unit = { s, m -> Tile(context, s, chosen.indexOfFirst { it.id == s.id } + 1, m, { pick(s) }) { if (chosen.isEmpty()) one(s) else pick(s) } }
    val shown = all.orEmpty()
    val gap = Arrangement.spacedBy(3.dp)
    LazyVerticalGrid(GridCells.Fixed(3), Modifier.fillMaxSize().clip(RoundedCornerShape(22.dp)), contentPadding = PaddingValues(bottom = 150.dp), verticalArrangement = gap, horizontalArrangement = gap) {
        item(span = { GridItemSpan(3) }) {
            Row(Modifier.fillMaxWidth().aspectRatio(1.5f), gap) {
                Lens(context, Modifier.weight(1f).fillMaxHeight(), camera)
                Column(Modifier.weight(2f).fillMaxHeight(), gap) {
                    if (may) (0..1).forEach { y ->
                        Row(Modifier.weight(1f), gap) { (0..1).forEach { x -> shown.getOrNull(y * 2 + x)?.let { tile(it, Modifier.weight(1f).fillMaxHeight()) } ?: Box(Modifier.weight(1f).fillMaxHeight().background(look.muted.copy(alpha = .1f))) } }
                    } else Column(Modifier.fillMaxSize().padding(14.dp), Arrangement.spacedBy(10.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                        Txt("Let TeleLink see your photos, and they are shown here. Nothing leaves the phone until you send it.", size = 13, color = look.muted, align = androidx.compose.ui.text.style.TextAlign.Center)
                        Pill("Show my photos") {
                            // After two refusals Android does not ask any more. The phone's own picker always works.
                            if (asked > 0) albums() else ask.launch(galleryRights)
                        }
                    }
                }
            }
        }
        items(shown.drop(4), { it.id }) { tile(it, Modifier.aspectRatio(1f)) }
        item(span = { GridItemSpan(3) }) {
            Column(Modifier.padding(6.dp)) {
                if (some) SheetRow(R.drawable.ic_image_fill, "Show more of my photos here") { ask.launch(galleryRights) }
                SheetRow(R.drawable.ic_folder_fill, "Albums") { albums() }
            }
        }
    }
}

@Composable
private fun Tile(context: Context, s: Shot, number: Int, modifier: Modifier, pick: () -> Unit, open: () -> Unit) {
    var picture by remember(s.id) { mutableStateOf(shots.get(s.id)) }
    LaunchedEffect(s.id) { if (picture == null) picture = withContext(Dispatchers.IO) { small(context, s) }?.also { shots.put(s.id, it) } }
    val size by animateFloatAsState(if (number > 0) .86f else 1f)
    Box(modifier.background(look.accent.copy(alpha = .14f)).clickable(role = Role.Button, onClickLabel = "Open", onClick = open)) {
        picture?.let { Image(it, if (s.film) "Video" else "Photo", Modifier.fillMaxSize().graphicsLayer { scaleX = size; scaleY = size; clip = true; shape = RoundedCornerShape(if (number > 0) 14.dp else 0.dp) }, contentScale = ContentScale.Crop) }
        if (s.film) Txt(length(s.seconds.toUInt()), Modifier.align(Alignment.BottomStart).padding(6.dp).clip(CircleShape).background(Color(0x8C000000)).padding(7.dp, 1.dp), 12, FontWeight.Medium, Color.White)
        Box(Modifier.align(Alignment.TopEnd).size(44.dp).clickable(role = Role.Checkbox, onClick = pick).semantics { contentDescription = if (number > 0) "Chosen, number $number" else "Choose" }, Alignment.Center) {
            Box(Modifier.size(25.dp).clip(CircleShape).background(if (number > 0) look.accent else Color(0x33000000)).border(2.dp, Color.White, CircleShape), Alignment.Center) {
                if (number > 0) Txt("$number", size = 13, weight = FontWeight.Bold, color = look.onAccent)
            }
        }
    }
}

/** What the camera sees, as long as it may be used. */
@Composable
private fun Lens(context: Context, modifier: Modifier, tap: () -> Unit) = Box(modifier.clipToBounds().background(Color.Black).clickable(role = Role.Button, onClickLabel = "Take a photo", onClick = tap)) {
    var may by remember { mutableStateOf(allowed(context, Manifest.permission.CAMERA)) }
    // Without the live picture a photo can still be taken.
    if (may) Camera(false, null) { may = false }
    Box(Modifier.align(if (may) Alignment.TopEnd else Alignment.Center).padding(10.dp)) { Icon(R.drawable.ic_camera, "Camera", Color.White, if (may) 26.dp else 34.dp) }
}

@Composable
private fun Files(store: Store, folders: () -> Unit, whole: () -> Unit, take: (Uri) -> Unit) {
    val context = LocalContext.current
    var recent by remember { mutableStateOf<List<File>>(emptyList()) }
    LaunchedEffect(Unit) {
        recent = withContext(Dispatchers.IO) { File(store.home(), "documents").listFiles().orEmpty().filter { it.isFile && it.length() > 0 }.sortedByDescending { it.lastModified() }.take(40) }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 150.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        item { FileRow(R.drawable.ic_folder_fill, "Phone storage", "Look through your folders", folders) }
        item { FileRow(R.drawable.ic_image_fill, "Gallery", "Photos and videos as files, without making them smaller", whole) }
        if (recent.isNotEmpty()) item { Section("Recent files") }
        items(recent, { it.path }) { f ->
            val about = "${android.text.format.Formatter.formatShortFileSize(context, f.length())}, ${android.text.format.DateUtils.getRelativeTimeSpanString(f.lastModified())}"
            FileRow(R.drawable.ic_file_fill, f.name, about) { runCatching { take(androidx.core.content.FileProvider.getUriForFile(context, "${context.packageName}.files", f)) } }
        }
    }
}

@Composable
private fun FileRow(icon: Int, name: String, about: String, tap: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).clickable(role = Role.Button, onClick = tap).heightIn(min = 62.dp).padding(10.dp, 7.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    Box(Modifier.size(46.dp).clip(CircleShape).background(look.accent.copy(alpha = .16f)), Alignment.Center) { Icon(icon, null, look.accent, 23.dp) }
    Column(Modifier.weight(1f)) {
        Txt(name, size = 16, weight = FontWeight.Medium, lines = 1)
        Txt(about, size = 13, color = look.muted, lines = 1)
    }
}
