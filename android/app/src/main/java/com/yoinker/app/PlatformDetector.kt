package com.yoinker.app

enum class Platform {
    UNKNOWN,
    YOUTUBE,
    YOUTUBE_SHORTS,
    TIKTOK,
    INSTAGRAM,
    X,
    REDDIT,
    TWITCH,
    VIMEO,
    SOUNDCLOUD,
    OTHER
}

object PlatformDetector {
    private val urlRegex = Regex("""https?://\S+""")

    fun extractFirstUrl(text: String): String {
        val trimmed = text.trim()
        val match = urlRegex.find(trimmed)
        return match?.value?.trimEnd(')', ']', '.', ',') ?: trimmed
    }

    fun detect(rawUrl: String): Pair<Platform, String> {
        val s = rawUrl.trim()
        if (s.isEmpty()) return Platform.UNKNOWN to ""

        val noScheme = s.removePrefix("https://").removePrefix("http://")
        if (!noScheme.contains('.')) return Platform.UNKNOWN to ""

        val slashIdx = noScheme.indexOf('/')
        val hostPort = if (slashIdx >= 0) noScheme.substring(0, slashIdx) else noScheme
        val path = if (slashIdx >= 0) noScheme.substring(slashIdx).lowercase() else ""

        val host = hostPort.substringBefore(':')
            .lowercase()
            .removePrefix("www.")
            .removePrefix("m.")
            .removePrefix("mobile.")

        return when {
            host == "youtu.be" || host == "youtube.com" || host.endsWith(".youtube.com") -> {
                if (path.startsWith("/shorts/")) Platform.YOUTUBE_SHORTS to "YouTube Shorts"
                else Platform.YOUTUBE to "YouTube"
            }
            host == "tiktok.com" || host.endsWith(".tiktok.com") -> Platform.TIKTOK to "TikTok"
            host == "instagram.com" || host.endsWith(".instagram.com") || host == "instagr.am" -> {
                when {
                    path.startsWith("/reel/") || path.startsWith("/reels/") -> Platform.INSTAGRAM to "Instagram Reel"
                    path.startsWith("/stories/") -> Platform.INSTAGRAM to "Instagram Story"
                    else -> Platform.INSTAGRAM to "Instagram"
                }
            }
            host == "x.com" || host == "twitter.com" || host.endsWith(".twitter.com") ||
                host == "vxtwitter.com" || host == "fxtwitter.com" -> Platform.X to "X"
            host == "reddit.com" || host.endsWith(".reddit.com") || host == "redd.it" -> Platform.REDDIT to "Reddit"
            host == "twitch.tv" || host.endsWith(".twitch.tv") -> Platform.TWITCH to "Twitch"
            host == "vimeo.com" || host.endsWith(".vimeo.com") -> Platform.VIMEO to "Vimeo"
            host == "soundcloud.com" || host.endsWith(".soundcloud.com") -> Platform.SOUNDCLOUD to "SoundCloud"
            s.startsWith("http://") || s.startsWith("https://") -> Platform.OTHER to host
            else -> Platform.UNKNOWN to ""
        }
    }

    fun formatDuration(seconds: Double): String {
        val total = seconds.toLong().coerceAtLeast(0L)
        val h = total / 3600
        val m = (total % 3600) / 60
        val s = total % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
    }

    fun formatViews(views: Long): String = when {
        views >= 1_000_000_000L -> "%.1fB views".format(views / 1_000_000_000.0)
        views >= 1_000_000L -> "%.1fM views".format(views / 1_000_000.0)
        views >= 1_000L -> "%.1fK views".format(views / 1_000.0)
        else -> "$views views"
    }

    fun formatBytes(bytes: Long): String {
        val kb = 1024.0
        val mb = kb * 1024.0
        val gb = mb * 1024.0
        val b = bytes.toDouble()
        return when {
            b >= gb -> "%.2f GB".format(b / gb)
            b >= mb -> "%.1f MB".format(b / mb)
            b >= kb -> "%.0f KB".format(b / kb)
            else -> "$bytes B"
        }
    }
}
