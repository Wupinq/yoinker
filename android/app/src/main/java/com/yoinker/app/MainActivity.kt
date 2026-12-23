package com.yoinker.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.text.Editable
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.res.ResourcesCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.util.TreeMap
import kotlin.math.min
import kotlin.math.roundToInt

data class QualityOption(val label: String, val height: Int, val detail: String)
data class RecentItem(val title: String, val meta: String, val uri: Uri?, val mime: String)

class MainActivity : AppCompatActivity() {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    private lateinit var tvEngineStatus: TextView
    private lateinit var tvDetectedPlatform: TextView
    private lateinit var btnClear: TextView
    private lateinit var btnPaste: TextView
    private lateinit var etUrl: EditText
    private lateinit var btnFetch: TextView

    private lateinit var cardInfo: View
    private lateinit var tvFetchingMsg: TextView
    private lateinit var boxVideoMeta: View
    private lateinit var tvInfoPlatform: TextView
    private lateinit var tvInfoStats: TextView
    private lateinit var btnCopyStream: TextView
    private lateinit var tvVideoTitle: TextView
    private lateinit var tvVideoChannel: TextView

    private lateinit var segVideo: TextView
    private lateinit var segAudio: TextView
    private lateinit var boxContainer: View
    private lateinit var segMp4: TextView
    private lateinit var segMkv: TextView
    private lateinit var chipsContainer: LinearLayout
    private lateinit var tvQualityDetail: TextView
    private lateinit var tvSavePath: TextView

    private lateinit var btnYoink: TextView

    private lateinit var cardProgress: View
    private lateinit var tvProgressTitle: TextView
    private lateinit var tvProgressPct: TextView
    private lateinit var progressBar: ProgressBar
    private lateinit var tvProgressDetail: TextView
    private lateinit var btnOpenLast: TextView

    private lateinit var tvRecentCount: TextView
    private lateinit var recentContainer: LinearLayout

    private var engineReady = false
    private var isFetching = false
    private var isDownloading = false
    private var activeProcessId: String? = null
    private var cancelledByUser = false

    private var modeAudio = false
    private var containerMkv = false
    private var selectedVideoIdx = 0
    private var selectedAudioIdx = 0

    private var videoQualities = defaultVideoQualities()
    private val audioQualities = listOf(
        QualityOption("MP3", 0, "MP3 • VBR 0 (~320 kbps)"),
        QualityOption("M4A", 1, "M4A • AAC"),
        QualityOption("Opus", 2, "Opus • Best bitrate"),
        QualityOption("WAV", 3, "WAV • Lossless PCM"),
    )

    private var currentStreamUrl = ""
    private var currentTitle = ""
    private var lastSavedUri: Uri? = null
    private var lastSavedMime: String = "video/mp4"
    private val recentItems = mutableListOf<RecentItem>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        setContentView(R.layout.activity_main)

        val rootContainer = findViewById<View>(R.id.rootContainer)
        val basePadH = dp(18)
        val basePadTop = dp(18)
        val basePadBot = dp(28)
        ViewCompat.setOnApplyWindowInsetsListener(rootContainer) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
            v.setPadding(basePadH + bars.left, basePadTop + bars.top, basePadH + bars.right, basePadBot + bars.bottom)
            insets
        }

        bindViews()
        setupListeners()
        rebuildQualityChips()
        updateModeUi()
        updateButtonsState()
        initEmbeddedEngine()
        handleIncomingShare(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingShare(intent)
    }

    override fun onDestroy() {
        activeProcessId?.let { YoutubeDL.getInstance().destroyProcessById(it) }
        scope.cancel()
        super.onDestroy()
    }

    private fun bindViews() {
        tvEngineStatus = findViewById(R.id.tvEngineStatus)
        tvDetectedPlatform = findViewById(R.id.tvDetectedPlatform)
        btnClear = findViewById(R.id.btnClear)
        btnPaste = findViewById(R.id.btnPaste)
        etUrl = findViewById(R.id.etUrl)
        btnFetch = findViewById(R.id.btnFetch)

        cardInfo = findViewById(R.id.cardInfo)
        tvFetchingMsg = findViewById(R.id.tvFetchingMsg)
        boxVideoMeta = findViewById(R.id.boxVideoMeta)
        tvInfoPlatform = findViewById(R.id.tvInfoPlatform)
        tvInfoStats = findViewById(R.id.tvInfoStats)
        btnCopyStream = findViewById(R.id.btnCopyStream)
        tvVideoTitle = findViewById(R.id.tvVideoTitle)
        tvVideoChannel = findViewById(R.id.tvVideoChannel)

        segVideo = findViewById(R.id.segVideo)
        segAudio = findViewById(R.id.segAudio)
        boxContainer = findViewById(R.id.boxContainer)
        segMp4 = findViewById(R.id.segMp4)
        segMkv = findViewById(R.id.segMkv)
        chipsContainer = findViewById(R.id.chipsContainer)
        tvQualityDetail = findViewById(R.id.tvQualityDetail)
        tvSavePath = findViewById(R.id.tvSavePath)

        btnYoink = findViewById(R.id.btnYoink)

        cardProgress = findViewById(R.id.cardProgress)
        tvProgressTitle = findViewById(R.id.tvProgressTitle)
        tvProgressPct = findViewById(R.id.tvProgressPct)
        progressBar = findViewById(R.id.progressBar)
        tvProgressDetail = findViewById(R.id.tvProgressDetail)
        btnOpenLast = findViewById(R.id.btnOpenLast)

        tvRecentCount = findViewById(R.id.tvRecentCount)
        recentContainer = findViewById(R.id.recentContainer)
    }

    private fun setupListeners() {
        etUrl.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                val txt = s?.toString()?.trim().orEmpty()
                btnClear.visibility = if (txt.isNotEmpty()) View.VISIBLE else View.GONE
                val (_, label) = PlatformDetector.detect(txt)
                if (label.isNotEmpty()) {
                    tvDetectedPlatform.text = label
                    tvDetectedPlatform.visibility = View.VISIBLE
                } else {
                    tvDetectedPlatform.visibility = View.GONE
                }
                updateButtonsState()
            }
        })

        etUrl.setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_SEARCH || actionId == EditorInfo.IME_ACTION_DONE) {
                if (engineReady && !isFetching && !isDownloading && etUrl.text.isNotBlank()) {
                    fetchInfo()
                }
                true
            } else false
        }

        btnClear.setOnClickListener {
            etUrl.setText("")
            cardInfo.visibility = View.GONE
            currentStreamUrl = ""
            currentTitle = ""
            videoQualities = defaultVideoQualities()
            selectedVideoIdx = 0
            rebuildQualityChips()
        }

        btnPaste.setOnClickListener {
            val cb = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val clipText = cb.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
            val url = PlatformDetector.extractFirstUrl(clipText)
            if (url.isNotEmpty()) {
                etUrl.setText(url)
                etUrl.setSelection(url.length)
                if ((url.startsWith("http://") || url.startsWith("https://")) && engineReady && !isFetching && !isDownloading) {
                    fetchInfo()
                }
            }
        }

        btnFetch.setOnClickListener { fetchInfo() }

        btnCopyStream.setOnClickListener {
            if (currentStreamUrl.isNotEmpty()) {
                val cb = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cb.setPrimaryClip(ClipData.newPlainText("Stream URL", currentStreamUrl))
                btnCopyStream.text = "Copied"
                btnCopyStream.postDelayed({ btnCopyStream.text = "Stream URL" }, 1500)
            }
        }

        segVideo.setOnClickListener {
            if (modeAudio) {
                modeAudio = false
                updateModeUi()
                rebuildQualityChips()
            }
        }
        segAudio.setOnClickListener {
            if (!modeAudio) {
                modeAudio = true
                updateModeUi()
                rebuildQualityChips()
            }
        }
        segMp4.setOnClickListener {
            containerMkv = false
            updateModeUi()
        }
        segMkv.setOnClickListener {
            containerMkv = true
            updateModeUi()
        }

        btnYoink.setOnClickListener {
            if (isDownloading) {
                cancelDownload()
            } else {
                startDownload()
            }
        }

        btnOpenLast.setOnClickListener {
            lastSavedUri?.let { openMediaUri(it, lastSavedMime) }
        }
    }

    private fun handleIncomingShare(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val shared = intent.getStringExtra(Intent.EXTRA_TEXT).orEmpty()
            val url = PlatformDetector.extractFirstUrl(shared)
            if (url.startsWith("http://") || url.startsWith("https://")) {
                etUrl.setText(url)
                etUrl.setSelection(url.length)
                if (engineReady && !isFetching && !isDownloading) {
                    fetchInfo()
                }
            }
        }
    }

    private fun initEmbeddedEngine() {
        scope.launch {
            val ok = withContext(Dispatchers.IO) {
                try {
                    YoutubeDL.getInstance().init(application)
                    FFmpeg.getInstance().init(application)
                    true
                } catch (_: Throwable) {
                    false
                }
            }
            engineReady = ok
            if (ok) {
                tvEngineStatus.visibility = View.GONE
                val current = etUrl.text.toString().trim()
                if ((current.startsWith("http://") || current.startsWith("https://")) && !isFetching && !isDownloading) {
                    fetchInfo()
                }
            } else {
                tvEngineStatus.text = "Engine error"
                tvEngineStatus.visibility = View.VISIBLE
            }
            updateButtonsState()
        }
    }

    private fun fetchInfo() {
        val url = PlatformDetector.extractFirstUrl(etUrl.text.toString())
        if (url.isEmpty() || !engineReady || isFetching || isDownloading) return

        isFetching = true
        updateButtonsState()
        cardInfo.visibility = View.VISIBLE
        tvFetchingMsg.visibility = View.VISIBLE
        boxVideoMeta.visibility = View.GONE
        cardProgress.visibility = View.GONE

        scope.launch {
            val result = withContext(Dispatchers.IO) {
                try {
                    val req = YoutubeDLRequest(url).apply {
                        addOption("--dump-single-json")
                        addOption("--no-playlist")
                        addOption("--no-warnings")
                        addOption("--skip-download")
                    }
                    val resp = YoutubeDL.getInstance().execute(req)
                    Result.success(JSONObject(resp.out))
                } catch (t: Throwable) {
                    Result.failure(t)
                }
            }

            isFetching = false
            tvFetchingMsg.visibility = View.GONE

            result.onSuccess { json ->
                val (_, detectedLabel) = PlatformDetector.detect(url)
                val title = json.optString("title").ifBlank { "Untitled" }
                val channel = json.optString("channel").ifBlank {
                    json.optString("uploader").ifBlank { "Unknown" }
                }
                val duration = if (json.has("duration") && !json.isNull("duration")) {
                    PlatformDetector.formatDuration(json.optDouble("duration", 0.0))
                } else "Live"
                val views = if (json.has("view_count") && !json.isNull("view_count")) {
                    PlatformDetector.formatViews(json.optLong("view_count", 0L))
                } else ""
                val platform = detectedLabel.ifBlank { json.optString("extractor_key", "Web") }

                currentTitle = title
                parseFormatsAndQualities(json)

                tvInfoPlatform.text = platform
                tvInfoStats.text = if (views.isNotEmpty()) "$duration  •  $views" else duration
                tvVideoTitle.text = title
                tvVideoChannel.text = channel
                btnCopyStream.visibility = if (currentStreamUrl.isNotEmpty()) View.VISIBLE else View.GONE
                boxVideoMeta.visibility = View.VISIBLE
                cardInfo.visibility = View.VISIBLE
                rebuildQualityChips()
            }.onFailure { err ->
                cardInfo.visibility = View.GONE
                showError("Fetch failed", cleanError(err.message))
            }
            updateButtonsState()
        }
    }

    private fun parseFormatsAndQualities(json: JSONObject) {
        val formatsArr = json.optJSONArray("formats")
        var bestAudioBytes = 0L
        var bestCombinedRes = 0
        var bestCombinedUrl = json.optString("url", "")
        val byRes = TreeMap<Int, Triple<Long, Int, String>>()

        if (formatsArr != null) {
            for (i in 0 until formatsArr.length()) {
                val f = formatsArr.optJSONObject(i) ?: continue
                val vcodec = f.optString("vcodec", "none")
                val acodec = f.optString("acodec", "none")
                val size = f.optLong("filesize", 0L).takeIf { it > 0L } ?: f.optLong("filesize_approx", 0L)

                if (vcodec == "none" && acodec != "none") {
                    if (size > bestAudioBytes) bestAudioBytes = size
                    continue
                }
                if (vcodec == "none") continue

                val w = f.optInt("width", 0)
                val h = f.optInt("height", 0)
                val eff = if (w > 0 && h > 0) min(w, h) else maxOf(w, h)
                if (eff < 144) continue

                if (acodec != "none") {
                    val furl = f.optString("url", "")
                    if (furl.isNotEmpty() && eff >= bestCombinedRes) {
                        bestCombinedRes = eff
                        bestCombinedUrl = furl
                    }
                }

                val bucket = normalizeHeight(eff)
                val fps = f.optDouble("fps", 0.0).roundToInt()
                val codec = shortCodec(vcodec)
                val existing = byRes[bucket]
                if (existing == null || size > existing.first || (size == existing.first && fps > existing.second)) {
                    byRes[bucket] = Triple(size, fps, codec)
                }
            }
        }

        currentStreamUrl = bestCombinedUrl

        val list = mutableListOf<QualityOption>()
        val maxSize = byRes.values.maxOfOrNull { it.first } ?: 0L
        val bestDetail = if (maxSize > 0L) {
            "Highest available • ~${PlatformDetector.formatBytes(maxSize + bestAudioBytes)}"
        } else "Highest available"
        list += QualityOption("Best", 0, bestDetail)

        for ((res, info) in byRes.descendingMap()) {
            if (list.size >= 7) break
            val label = when (res) {
                2160 -> "4K"
                else -> "${res}p"
            }
            val parts = mutableListOf<String>()
            if (info.second >= 50) parts += "${info.second} fps"
            if (info.third.isNotEmpty()) parts += info.third
            if (info.first > 0L) parts += "~${PlatformDetector.formatBytes(info.first + bestAudioBytes)}"
            list += QualityOption(label, res, if (parts.isEmpty()) "${res}p" else parts.joinToString(" • "))
        }

        videoQualities = if (list.size > 1) list else defaultVideoQualities()
        selectedVideoIdx = 0
    }

    private fun startDownload() {
        val url = PlatformDetector.extractFirstUrl(etUrl.text.toString())
        if (url.isEmpty() || !engineReady || isDownloading || isFetching) return

        isDownloading = true
        cancelledByUser = false
        val pid = "yoink-${System.currentTimeMillis()}"
        activeProcessId = pid

        val qLabel = if (!modeAudio) {
            val q = videoQualities.getOrElse(selectedVideoIdx) { videoQualities.first() }
            val ext = if (containerMkv) "MKV" else "MP4"
            "${q.label} $ext"
        } else {
            audioQualities.getOrElse(selectedAudioIdx) { audioQualities.first() }.label
        }

        cardProgress.visibility = View.VISIBLE
        btnOpenLast.visibility = View.GONE
        tvProgressTitle.text = "Yoinking — $qLabel"
        tvProgressPct.text = "0%"
        progressBar.progress = 0
        tvProgressDetail.text = "Starting..."
        updateButtonsState()

        val selectedHeight = videoQualities.getOrNull(selectedVideoIdx)?.height ?: 0
        val audioFmt = when (selectedAudioIdx) {
            1 -> "m4a"
            2 -> "opus"
            3 -> "wav"
            else -> "mp3"
        }
        val isAudioMode = modeAudio
        val isMkv = containerMkv
        val fallbackTitle = currentTitle

        scope.launch {
            val tempDir = File(cacheDir, "yoink_${System.currentTimeMillis()}").apply { mkdirs() }
            val result = withContext(Dispatchers.IO) {
                try {
                    val req = YoutubeDLRequest(url).apply {
                        addOption("--no-playlist")
                        addOption("--no-warnings")
                        addOption("--restrict-filenames")
                        addOption("-o", File(tempDir, "%(title,id).100B.%(ext)s").absolutePath)

                        if (!isAudioMode) {
                            val container = if (isMkv) "mkv" else "mp4"
                            val h264Fmt =
                                "bestvideo[vcodec~='^(avc|h264)']+bestaudio[acodec~='^(mp4a|aac)']/best[vcodec~='^(avc|h264)'][acodec~='^(mp4a|aac)']/bestvideo[vcodec~='^(avc|h264)']+bestaudio/best[vcodec~='^(avc|h264)']/bestvideo+bestaudio/best"
                            if (selectedHeight == 0) {
                                if (!isMkv) {
                                    addOption("-S", "vcodec:h264,acodec:aac,ext:mp4:m4a")
                                    addOption("-f", h264Fmt)
                                    addOption("--merge-output-format", "mp4")
                                } else {
                                    addOption("-f", "bestvideo+bestaudio/best")
                                    addOption("--merge-output-format", "mkv")
                                }
                            } else {
                                if (!isMkv && selectedHeight <= 1080) {
                                    addOption("-S", "res:$selectedHeight,vcodec:h264,acodec:aac,ext:mp4:m4a")
                                    addOption("-f", h264Fmt)
                                } else if (!isMkv) {
                                    addOption("-S", "res:$selectedHeight,acodec:aac,ext:mp4:m4a")
                                    addOption("-f", "bestvideo+bestaudio/best")
                                } else {
                                    addOption("-S", "res:$selectedHeight")
                                    addOption("-f", "bestvideo+bestaudio/best")
                                }
                                addOption("--merge-output-format", container)
                            }
                        } else {
                            val sel = if (audioFmt == "m4a") "bestaudio[ext=m4a]/bestaudio/best" else "bestaudio/best"
                            addOption("-f", sel)
                            addOption("-x")
                            addOption("--audio-format", audioFmt)
                            addOption("--audio-quality", "0")
                        }
                    }

                    YoutubeDL.getInstance().execute(req, pid) { progress, etaSec, line ->
                        runOnUiThread {
                            if (cancelledByUser) return@runOnUiThread
                            if (progress >= 0f) {
                                val clamped = progress.coerceIn(0f, 100f)
                                progressBar.progress = (clamped * 10f).roundToInt()
                                tvProgressPct.text = "%.1f%%".format(clamped)
                                tvProgressTitle.text = if (isAudioMode) "Yoinking audio — $qLabel" else "Yoinking video — $qLabel"
                                tvProgressDetail.text = if (etaSec > 0) "ETA ${PlatformDetector.formatDuration(etaSec.toDouble())}" else line.take(64)
                            } else if (line.contains("Merger", true) || line.contains("ExtractAudio", true)) {
                                tvProgressTitle.text = if (isAudioMode) "Converting audio..." else "Muxing streams..."
                                tvProgressPct.text = "..."
                                progressBar.progress = 1000
                            }
                        }
                    }

                    val outputFile = tempDir.listFiles()
                        ?.filter { it.isFile && !it.name.endsWith(".part") && !it.name.endsWith(".ytdl") }
                        ?.maxByOrNull { it.length() }
                        ?: throw IllegalStateException("No output file produced.")

                    val saved = saveToMediaStore(outputFile, isAudioMode)
                    val sizeText = PlatformDetector.formatBytes(outputFile.length())
                    val name = fallbackTitle.ifBlank { outputFile.nameWithoutExtension }
                    tempDir.deleteRecursively()
                    Result.success(Triple(name, sizeText, saved))
                } catch (t: Throwable) {
                    tempDir.deleteRecursively()
                    Result.failure(t)
                }
            }

            isDownloading = false
            activeProcessId = null

            if (cancelledByUser) {
                tvProgressTitle.text = "Cancelled"
                tvProgressPct.text = "—"
                tvProgressDetail.text = ""
                progressBar.progress = 0
                btnOpenLast.visibility = View.GONE
            } else {
                result.onSuccess { (title, sizeText, savedPair) ->
                    val (uri, mime) = savedPair
                    lastSavedUri = uri
                    lastSavedMime = mime
                    progressBar.progress = 1000
                    tvProgressPct.text = "100%"
                    tvProgressTitle.text = "Yoinked"
                    tvProgressDetail.text = "$qLabel  •  $sizeText"
                    btnOpenLast.visibility = if (uri != null) View.VISIBLE else View.GONE

                    recentItems.add(0, RecentItem(title, "$qLabel  •  $sizeText", uri, mime))
                    if (recentItems.size > 25) recentItems.removeAt(recentItems.lastIndex)
                    rebuildRecentList()
                }.onFailure { err ->
                    showError("Failed", cleanError(err.message))
                }
            }
            updateButtonsState()
        }
    }

    private fun cancelDownload() {
        cancelledByUser = true
        activeProcessId?.let { YoutubeDL.getInstance().destroyProcessById(it) }
    }

    private fun saveToMediaStore(file: File, isAudio: Boolean): Pair<Uri?, String> {
        val ext = file.extension.lowercase()
        val mime = when (ext) {
            "mp4" -> "video/mp4"
            "mkv" -> "video/x-matroska"
            "webm" -> "video/webm"
            "mp3" -> "audio/mpeg"
            "m4a" -> "audio/mp4"
            "opus" -> "audio/opus"
            "wav" -> "audio/wav"
            else -> if (isAudio) "audio/*" else "video/mp4"
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val collection = if (isAudio) {
                MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            } else {
                MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            }
            val relPath = if (isAudio) {
                "${Environment.DIRECTORY_MUSIC}/Yoinker"
            } else {
                "${Environment.DIRECTORY_MOVIES}/Yoinker"
            }
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
                put(MediaStore.MediaColumns.MIME_TYPE, mime)
                put(MediaStore.MediaColumns.RELATIVE_PATH, relPath)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = contentResolver.insert(collection, values)
            if (uri != null) {
                contentResolver.openOutputStream(uri)?.use { out ->
                    file.inputStream().use { inp -> inp.copyTo(out) }
                }
                val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
                contentResolver.update(uri, done, null, null)
                return uri to mime
            }
        }

        // Legacy fallback (Android 8–9)
        val baseDir = getExternalFilesDir(
            if (isAudio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_MOVIES
        ) ?: filesDir
        val destDir = File(baseDir, "Yoinker").apply { mkdirs() }
        val dest = File(destDir, file.name)
        file.copyTo(dest, overwrite = true)
        return Uri.fromFile(dest) to mime
    }

    private fun openMediaUri(uri: Uri, mime: String) {
        try {
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(intent)
        } catch (_: Throwable) {
        }
    }

    private fun updateModeUi() {
        val sbFont = ResourcesCompat.getFont(this, R.font.inter_semibold)
        val medFont = ResourcesCompat.getFont(this, R.font.inter_medium)

        if (!modeAudio) {
            segVideo.setBackgroundResource(R.drawable.bg_chip_selected)
            segVideo.setTextColor(Color.BLACK)
            segVideo.typeface = sbFont
            segAudio.background = null
            segAudio.setTextColor(getColor(R.color.text_secondary))
            segAudio.typeface = medFont
            boxContainer.visibility = View.VISIBLE
            tvSavePath.text = "Movies/Yoinker"
        } else {
            segAudio.setBackgroundResource(R.drawable.bg_chip_selected)
            segAudio.setTextColor(Color.BLACK)
            segAudio.typeface = sbFont
            segVideo.background = null
            segVideo.setTextColor(getColor(R.color.text_secondary))
            segVideo.typeface = medFont
            boxContainer.visibility = View.GONE
            tvSavePath.text = "Music/Yoinker"
        }

        if (!containerMkv) {
            segMp4.setBackgroundResource(R.drawable.bg_chip_selected)
            segMp4.setTextColor(Color.BLACK)
            segMp4.typeface = sbFont
            segMkv.background = null
            segMkv.setTextColor(getColor(R.color.text_secondary))
            segMkv.typeface = medFont
        } else {
            segMkv.setBackgroundResource(R.drawable.bg_chip_selected)
            segMkv.setTextColor(Color.BLACK)
            segMkv.typeface = sbFont
            segMp4.background = null
            segMp4.setTextColor(getColor(R.color.text_secondary))
            segMp4.typeface = medFont
        }
    }

    private fun rebuildQualityChips() {
        chipsContainer.removeAllViews()
        val items = if (!modeAudio) videoQualities else audioQualities
        val activeIdx = if (!modeAudio) selectedVideoIdx else selectedAudioIdx
        val sbFont = ResourcesCompat.getFont(this, R.font.inter_semibold)
        val medFont = ResourcesCompat.getFont(this, R.font.inter_medium)

        items.forEachIndexed { idx, opt ->
            val selected = idx == activeIdx
            val chip = TextView(this).apply {
                text = opt.label
                gravity = Gravity.CENTER
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                typeface = if (selected) sbFont else medFont
                setTextColor(if (selected) Color.BLACK else Color.WHITE)
                setBackgroundResource(if (selected) R.drawable.bg_chip_selected else R.drawable.bg_chip_idle)
                setPadding(dp(14), 0, dp(14), 0)
                minWidth = dp(56)
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                    dp(36)
                ).apply {
                    if (idx > 0) marginStart = dp(8)
                }
                setOnClickListener {
                    if (!modeAudio) selectedVideoIdx = idx else selectedAudioIdx = idx
                    rebuildQualityChips()
                }
            }
            chipsContainer.addView(chip)
        }

        tvQualityDetail.text = items.getOrNull(activeIdx)?.detail.orEmpty()
    }

    private fun rebuildRecentList() {
        recentContainer.removeAllViews()
        if (recentItems.isEmpty()) {
            tvRecentCount.visibility = View.GONE
            return
        }
        tvRecentCount.visibility = View.VISIBLE
        tvRecentCount.text = if (recentItems.size == 1) "1 file" else "${recentItems.size} files"

        val medFont = ResourcesCompat.getFont(this, R.font.inter_medium)
        val regFont = ResourcesCompat.getFont(this, R.font.inter_regular)

        recentItems.forEachIndexed { idx, item ->
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setBackgroundResource(R.drawable.bg_chip_idle)
                setPadding(dp(12), dp(10), dp(10), dp(10))
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply {
                    if (idx > 0) topMargin = dp(8)
                }
            }

            val textCol = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }

            val tvT = TextView(this).apply {
                text = item.title
                typeface = medFont
                setTextColor(Color.WHITE)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.END
            }
            val tvM = TextView(this).apply {
                text = item.meta
                typeface = regFont
                setTextColor(getColor(R.color.text_muted))
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
                maxLines = 1
            }
            textCol.addView(tvT)
            textCol.addView(tvM)
            row.addView(textCol)

            if (item.uri != null) {
                val openBtn = TextView(this).apply {
                    text = "Open"
                    typeface = medFont
                    gravity = Gravity.CENTER
                    setTextColor(Color.WHITE)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
                    setBackgroundResource(R.drawable.bg_btn_secondary)
                    setPadding(dp(12), 0, dp(12), 0)
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT,
                        dp(30)
                    ).apply { marginStart = dp(10) }
                    setOnClickListener { openMediaUri(item.uri, item.mime) }
                }
                row.addView(openBtn)
            }
            recentContainer.addView(row)
        }
    }

    private fun updateButtonsState() {
        val hasUrl = etUrl.text.toString().trim().isNotEmpty()
        btnFetch.isEnabled = engineReady && !isFetching && !isDownloading && hasUrl
        btnFetch.text = if (isFetching) "..." else "Fetch"
        btnFetch.alpha = if (btnFetch.isEnabled) 1f else 0.45f

        if (isDownloading) {
            btnYoink.isEnabled = true
            btnYoink.text = "Cancel"
            btnYoink.setBackgroundResource(R.drawable.bg_btn_secondary)
            btnYoink.setTextColor(Color.WHITE)
        } else {
            val enabled = engineReady && !isFetching && hasUrl
            btnYoink.isEnabled = enabled
            btnYoink.text = "Yoink It"
            btnYoink.setBackgroundResource(R.drawable.bg_btn_primary)
            btnYoink.setTextColor(if (enabled) Color.BLACK else getColor(R.color.text_muted))
        }
    }

    private fun showError(title: String, detail: String) {
        cardProgress.visibility = View.VISIBLE
        btnOpenLast.visibility = View.GONE
        tvProgressTitle.text = title
        tvProgressPct.text = "—"
        progressBar.progress = 0
        tvProgressDetail.text = detail
    }

    private fun cleanError(msg: String?): String {
        val line = msg.orEmpty()
            .lines()
            .lastOrNull { it.isNotBlank() }
            ?.trim()
            ?.removePrefix("ERROR:")
            ?.trim()
            .orEmpty()
        return line.ifEmpty { "Something went wrong." }
    }

    private fun defaultVideoQualities() = listOf(
        QualityOption("Best", 0, "Highest available"),
        QualityOption("1080p", 1080, "1080p"),
        QualityOption("720p", 720, "720p"),
        QualityOption("480p", 480, "480p"),
    )

    private fun normalizeHeight(h: Int): Int = when (h) {
        in 2000..2300 -> 2160
        in 1300..1550 -> 1440
        in 1000..1150 -> 1080
        in 680..780 -> 720
        in 520..600 -> 540
        in 440..519 -> 480
        in 320..400 -> 360
        in 220..270 -> 240
        else -> h
    }

    private fun shortCodec(vcodec: String): String {
        val l = vcodec.lowercase()
        return when {
            l.startsWith("av01") -> "AV1"
            l.startsWith("vp9") || l.startsWith("vp09") -> "VP9"
            l.startsWith("avc") || l.startsWith("h264") -> "H.264"
            l.startsWith("hev") || l.startsWith("hvc") || l.startsWith("bytevc1") -> "HEVC"
            else -> ""
        }
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).roundToInt()
}
