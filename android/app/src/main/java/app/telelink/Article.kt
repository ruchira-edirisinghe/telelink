package app.telelink

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject

private data class Part(val kind: String, val text: String)

/** The words of Telegram's nested rich text. */
private fun words(v: Any?): String = when (v) {
    is JSONObject -> when {
        v.has("texts") -> v.getJSONArray("texts").let { a -> (0 until a.length()).joinToString("") { words(a[it]) } }
        v.opt("text") is String -> v.getString("text")
        else -> words(v.opt("text"))
    }
    else -> ""
}

private fun parts(blocks: JSONArray?, out: MutableList<Part> = mutableListOf()): List<Part> {
    for (i in 0 until (blocks?.length() ?: 0)) {
        val b = blocks!!.getJSONObject(i)
        when (val kind = b.optString("@type")) {
            "pageBlockTitle" -> out += Part("title", words(b.opt("title")))
            "pageBlockSubtitle" -> out += Part("lead", words(b.opt("subtitle")))
            "pageBlockHeader" -> out += Part("head", words(b.opt("header")))
            "pageBlockSubheader" -> out += Part("head", words(b.opt("subheader")))
            "pageBlockSectionHeading" -> out += Part("head", words(b.opt("text")))
            "pageBlockAuthorDate" -> out += Part("small", words(b.opt("author")))
            "pageBlockKicker" -> out += Part("small", words(b.opt("kicker")))
            "pageBlockFooter" -> out += Part("small", words(b.opt("footer")))
            "pageBlockParagraph", "pageBlockPreformatted" -> out += Part("text", words(b.opt("text")))
            "pageBlockPullQuote" -> out += Part("quote", words(b.opt("text")))
            "pageBlockBlockQuote", "pageBlockExpandableBlockQuote", "pageBlockDetails", "pageBlockCollage", "pageBlockSlideshow" -> parts(b.optJSONArray("blocks"), out)
            "pageBlockCover" -> b.optJSONObject("cover")?.let { parts(JSONArray().put(it), out) }
            "pageBlockList" -> b.optJSONArray("items")?.let { a ->
                for (n in 0 until a.length()) {
                    val inner = parts(a.getJSONObject(n).optJSONArray("blocks") ?: a.getJSONObject(n).optJSONArray("page_blocks"))
                    out += Part("item", inner.joinToString("\n") { it.text })
                }
            }
            "pageBlockPhoto" -> {
                val sizes = b.optJSONObject("photo")?.optJSONArray("sizes")
                val best = (0 until (sizes?.length() ?: 0)).map { sizes!!.getJSONObject(it) }.filter { it.optInt("width") <= 1280 }.maxByOrNull { it.optInt("width") }
                best?.optJSONObject("photo")?.let { out += Part("photo", it.optInt("id").toString()) }
                words(b.optJSONObject("caption")?.opt("text")).let { if (it.isNotBlank()) out += Part("small", it) }
            }
            else -> if (kind == "pageBlockDivider") out += Part("line", "")
        }
    }
    return out.filter { it.text.isNotBlank() || it.kind == "line" }
}

/** A web article in plain, large type. Pages Telegram has no reader version of open in the browser. */
@Composable
fun Article(store: Store, url: String) {
    val context = LocalContext.current
    var list by remember(url) { mutableStateOf<List<Part>?>(null) }
    LaunchedEffect(url) {
        store.ask(JSONObject().put("@type", "getWebPageInstantView").put("url", url).put("only_local", false)) { v ->
            val found = parts(v.optJSONArray("blocks"))
            if (found.isEmpty()) { store.article = null; openLink(context, url) } else list = found
        }
    }
    BackHandler(store.article != null) { store.article = null }
    val shown = list ?: return
    Column(Modifier.fillMaxSize().background(look.solid).statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(8.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Round(R.drawable.ic_caret_left, "Back") { store.article = null }
            Round(R.drawable.ic_globe, "Open in the browser") { openLink(context, url) }
        }
        LazyColumn(Modifier.fillMaxSize().navigationBarsPadding(), contentPadding = PaddingValues(20.dp, 6.dp, 20.dp, 40.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            items(shown) { p ->
                when (p.kind) {
                    "title" -> Txt(p.text, size = 32, weight = FontWeight.Bold)
                    "lead" -> Txt(p.text, size = 20, color = look.muted)
                    "head" -> Txt(p.text, Modifier.padding(top = 8.dp), 22, FontWeight.SemiBold)
                    "small" -> Txt(p.text, size = 14, color = look.muted)
                    "quote" -> Txt(p.text, Modifier.padding(horizontal = 18.dp), 20, FontWeight.Medium, look.accent)
                    "item" -> Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Box(Modifier.padding(top = 9.dp).clip(RoundedCornerShape(4.dp)).background(look.accent).padding(3.5.dp))
                        RichText(p.text, look.text, 18)
                    }
                    "photo" -> Remote(store, p.text.toInt())
                    "line" -> Box(Modifier.fillMaxWidth().height(1.dp).background(look.muted.copy(alpha = .3f)))
                    else -> RichText(p.text, look.text, 18)
                }
            }
        }
    }
}

@Composable
private fun Remote(store: Store, file: Int) {
    var path by remember(file) { mutableStateOf<String?>(null) }
    LaunchedEffect(file) {
        val ask = JSONObject().put("@type", "downloadFile").put("file_id", file).put("priority", 16).put("offset", 0).put("limit", 0).put("synchronous", true)
        store.ask(ask) { path = it.optJSONObject("local")?.optString("path")?.ifBlank { null } }
    }
    if (path != null) Picture(path, "Picture from the article", Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)), 1280, androidx.compose.ui.layout.ContentScale.FillWidth)
}
