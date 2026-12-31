package com.lucide.ui.components

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideIcons
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale
import java.util.UUID
import kotlin.math.max
import kotlin.math.min

private const val MAX_ATTACHMENT_BYTES = 16L * 1024L * 1024L

/** Diskte sifreli `.lmd` medya dosyalarini UI katmaninda cozen saglayici. */
data class MediaDecryptor(
    val readBytes: (String) -> ByteArray? = { path -> File(path).takeIf(File::isFile)?.readBytes() },
    val resolvePlayableFile: (String) -> File? = { path -> File(path).takeIf(File::isFile) },
)

val LocalMediaDecryptor = staticCompositionLocalOf { MediaDecryptor() }

data class PickedAttachment(
    val filePath: String,
    val fileName: String,
    val mime: String,
    val sizeBytes: Long,
)

/**
 * Secilen foto/dosyayi uygulama sandbox'ina (`filesDir/media/`) kopyalar.
 */
fun copyUriToMediaCache(context: Context, uri: Uri, mediaDir: File): PickedAttachment? {
    return runCatching {
        if (!mediaDir.exists()) mediaDir.mkdirs()
        var displayName = "dosya.bin"
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0 && cursor.moveToFirst()) {
                cursor.getString(idx)?.takeIf { it.isNotBlank() }?.let { displayName = it }
            }
        }
        val mime = context.contentResolver.getType(uri)?.takeIf { it.isNotBlank() }
            ?: guessMimeFromName(displayName)
        val safeName = displayName.replace(Regex("[^A-Za-z0-9._-]"), "_").take(56).ifBlank { "dosya.bin" }
        val target = File(mediaDir, "out_${UUID.randomUUID().toString().take(8)}_$safeName")
        var total = 0L
        context.contentResolver.openInputStream(uri)?.use { input ->
            target.outputStream().use { output ->
                val buf = ByteArray(16 * 1024)
                while (true) {
                    val read = input.read(buf)
                    if (read <= 0) break
                    total += read
                    if (total > MAX_ATTACHMENT_BYTES) {
                        target.delete()
                        return null
                    }
                    output.write(buf, 0, read)
                }
            }
        } ?: return null
        if (total <= 0L) {
            target.delete()
            return null
        }
        PickedAttachment(
            filePath = target.absolutePath,
            fileName = displayName,
            mime = mime,
            sizeBytes = total,
        )
    }.getOrNull()
}

private fun guessMimeFromName(name: String): String {
    val lower = name.lowercase(Locale.US)
    return when {
        lower.endsWith(".jpg") || lower.endsWith(".jpeg") -> "image/jpeg"
        lower.endsWith(".png") -> "image/png"
        lower.endsWith(".webp") -> "image/webp"
        lower.endsWith(".m4a") || lower.endsWith(".mp4") -> "audio/mp4"
        lower.endsWith(".ogg") || lower.endsWith(".opus") -> "audio/ogg"
        lower.endsWith(".pdf") -> "application/pdf"
        else -> "application/octet-stream"
    }
}

fun formatFileSize(bytes: Long): String = when {
    bytes < 1024L -> "$bytes B"
    bytes < 1024L * 1024L -> String.format(Locale.US, "%.1f KB", bytes / 1024.0)
    else -> String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
}

fun formatDurationMs(ms: Int): String {
    val totalSec = max(0, ms / 1000)
    val mins = totalSec / 60
    val secs = totalSec % 60
    return String.format(Locale.US, "%d:%02d", mins, secs)
}

/**
 * Faz 5.2b: Canli sesli not kayit cubugu (`MediaRecorder` AAC .m4a + gercek dalga formu ornekleme).
 */
@Composable
fun VoiceNoteRecorderBar(
    context: Context,
    mediaDir: File,
    onCancel: () -> Unit,
    onComplete: (filePath: String, durationMs: Int, waveform: List<Int>) -> Unit,
) {
    val outputFile = remember {
        if (!mediaDir.exists()) mediaDir.mkdirs()
        File(mediaDir, "voice_${UUID.randomUUID().toString().take(8)}.m4a")
    }
    var recorder by remember { mutableStateOf<MediaRecorder?>(null) }
    var elapsedMs by remember { mutableIntStateOf(0) }
    var failed by remember { mutableStateOf(false) }
    val samples = remember { mutableStateListOf<Int>() }

    DisposableEffect(Unit) {
        val started = runCatching {
            val mr = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                MediaRecorder(context)
            } else {
                @Suppress("DEPRECATION")
                MediaRecorder()
            }
            mr.setAudioSource(MediaRecorder.AudioSource.MIC)
            mr.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            mr.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            mr.setAudioSamplingRate(44100)
            mr.setAudioEncodingBitRate(64000)
            mr.setOutputFile(outputFile.absolutePath)
            mr.prepare()
            mr.start()
            mr
        }.getOrNull()
        if (started == null) {
            failed = true
        } else {
            recorder = started
        }
        onDispose {
            runCatching { recorder?.stop() }
            runCatching { recorder?.release() }
            recorder = null
        }
    }

    LaunchedEffect(recorder, failed) {
        if (failed) {
            onCancel()
            return@LaunchedEffect
        }
        val startMs = System.currentTimeMillis()
        while (recorder != null) {
            delay(120L)
            elapsedMs = (System.currentTimeMillis() - startMs).toInt()
            val amp = runCatching { recorder?.maxAmplitude ?: 0 }.getOrDefault(0)
            val norm = min(100, max(16, (amp * 100) / 14000))
            samples.add(norm)
        }
    }

    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(tokens.surfaceVariant)
                .clickable {
                    runCatching { recorder?.stop() }
                    runCatching { recorder?.release() }
                    recorder = null
                    runCatching { outputFile.delete() }
                    onCancel()
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = LucideIcons.X,
                contentDescription = "Kaydı iptal et",
                tint = tokens.error,
                modifier = Modifier.size(18.dp),
            )
        }
        Spacer(Modifier.width(10.dp))
        Surface(
            modifier = Modifier.weight(1f),
            color = tokens.background,
            shape = RoundedCornerShape(20.dp),
            border = BorderStroke(1.dp, tokens.error.copy(alpha = 0.55f)),
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(tokens.error),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = formatDurationMs(elapsedMs),
                    color = tokens.textPrimary,
                    fontSize = 13.sp,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.SemiBold,
                )
                Spacer(Modifier.width(10.dp))
                val visibleBars = samples.takeLast(20)
                Row(
                    modifier = Modifier.weight(1f),
                    horizontalArrangement = Arrangement.spacedBy(2.dp, Alignment.End),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    visibleBars.forEach { level ->
                        Box(
                            modifier = Modifier
                                .width(3.dp)
                                .height((6 + (level * 16) / 100).dp)
                                .clip(RoundedCornerShape(2.dp))
                                .background(tokens.accent),
                        )
                    }
                }
            }
        }
        Spacer(Modifier.width(10.dp))
        Box(
            modifier = Modifier
                .size(44.dp)
                .clip(CircleShape)
                .background(tokens.accent)
                .clickable {
                    val mr = recorder
                    recorder = null
                    val ok = runCatching {
                        mr?.stop()
                        mr?.release()
                        outputFile.exists() && outputFile.length() > 0L
                    }.getOrDefault(false)
                    if (ok) {
                        val compacted = compactWaveform(samples, targetBars = 24)
                        onComplete(outputFile.absolutePath, max(500, elapsedMs), compacted)
                    } else {
                        runCatching { outputFile.delete() }
                        onCancel()
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = LucideIcons.Send,
                contentDescription = "Sesli notu gönder",
                tint = tokens.onAccent,
                modifier = Modifier.size(19.dp),
            )
        }
    }
}

private fun compactWaveform(raw: List<Int>, targetBars: Int): List<Int> {
    if (raw.isEmpty()) return List(targetBars) { 28 }
    if (raw.size <= targetBars) return raw.toList()
    return List(targetBars) { idx ->
        val start = (idx * raw.size) / targetBars
        val end = max(start + 1, ((idx + 1) * raw.size) / targetBars)
        raw.subList(start, min(end, raw.size)).average().toInt().coerceIn(15, 100)
    }
}

/**
 * Mesaj balonu icinde dalga formlu sesli not oynatici (sifreli `.lmd` destekli).
 */
@Composable
fun VoiceNotePlayerRow(
    filePath: String,
    durationMs: Int,
    waveform: List<Int>,
    outgoing: Boolean,
) {
    val tokens = LocalLucideTokens.current
    val decryptor = LocalMediaDecryptor.current
    val coroutineScope = rememberCoroutineScope()
    var playing by remember(filePath) { mutableStateOf(false) }
    var progress by remember(filePath) { mutableStateOf(0f) }
    var player by remember(filePath) { mutableStateOf<MediaPlayer?>(null) }

    DisposableEffect(filePath) {
        onDispose {
            runCatching { player?.stop() }
            runCatching { player?.release() }
            player = null
        }
    }

    LaunchedEffect(playing, player) {
        while (playing) {
            val p = player
            if (p != null && p.isPlaying) {
                val dur = max(1, p.duration)
                progress = (p.currentPosition.toFloat() / dur.toFloat()).coerceIn(0f, 1f)
            }
            delay(80L)
        }
    }

    val bars = remember(waveform) {
        if (waveform.isNotEmpty()) waveform.take(24) else listOf(28, 52, 74, 44, 88, 62, 35, 70, 56, 40, 82, 48, 30, 64, 50, 36)
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(36.dp)
                .clip(CircleShape)
                .background(if (outgoing) tokens.accent else tokens.surfaceVariant)
                .clickable {
                    if (playing) {
                        runCatching { player?.pause() }
                        playing = false
                    } else {
                        val existing = player
                        if (existing != null) {
                            runCatching { existing.start(); playing = true }
                        } else {
                            coroutineScope.launch {
                                val playable = withContext(Dispatchers.IO) {
                                    decryptor.resolvePlayableFile(filePath)
                                } ?: return@launch
                                runCatching {
                                    val mp = MediaPlayer().apply {
                                        setDataSource(playable.absolutePath)
                                        prepare()
                                        setOnCompletionListener {
                                            playing = false
                                            progress = 0f
                                            runCatching { seekTo(0) }
                                        }
                                        start()
                                    }
                                    player = mp
                                    playing = true
                                }
                            }
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (playing) LucideIcons.Pause else LucideIcons.Play,
                contentDescription = if (playing) "Duraklat" else "Oynat",
                tint = if (outgoing) tokens.onAccent else tokens.accent,
                modifier = Modifier.size(16.dp),
            )
        }
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                bars.forEachIndexed { index, level ->
                    val ratio = index.toFloat() / max(1, bars.size - 1).toFloat()
                    val active = ratio <= progress && progress > 0f
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .height((6 + (level.coerceIn(15, 100) * 18) / 100).dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(
                                if (active) tokens.accent else tokens.textSecondary.copy(alpha = 0.45f),
                            ),
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            Text(
                text = "Sesli not · ${formatDurationMs(durationMs)}",
                color = tokens.textSecondary,
                fontSize = 10.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}

/**
 * Mesaj balonu icinde bellek icinde cozulen fotograf onizlemesi + tam ekran goruntuleyici.
 */
@Composable
fun ImageAttachmentCard(
    filePath: String,
    fileName: String,
) {
    val tokens = LocalLucideTokens.current
    val decryptor = LocalMediaDecryptor.current
    var thumb by remember(filePath) { mutableStateOf<Bitmap?>(null) }
    var fullScreen by remember(filePath) { mutableStateOf(false) }

    LaunchedEffect(filePath) {
        thumb = withContext(Dispatchers.IO) {
            val bytes = decryptor.readBytes(filePath) ?: return@withContext null
            try {
                decodeSampledBitmapFromBytes(bytes, maxDim = 900)
            } finally {
                bytes.fill(0)
            }
        }
    }

    val bmp = thumb
    if (bmp != null) {
        Image(
            bitmap = bmp.asImageBitmap(),
            contentDescription = fileName,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .fillMaxWidth()
                .height(190.dp)
                .clip(RoundedCornerShape(12.dp))
                .clickable { fullScreen = true },
        )
    } else {
        FileAttachmentRow(fileName = fileName, sizeBytes = File(filePath).length())
    }

    if (fullScreen && bmp != null) {
        Dialog(
            onDismissRequest = { fullScreen = false },
            properties = DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black),
            ) {
                Image(
                    bitmap = bmp.asImageBitmap(),
                    contentDescription = fileName,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(12.dp),
                )
                IconButton(
                    onClick = { fullScreen = false },
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .statusBarsPadding()
                        .padding(12.dp)
                        .clip(CircleShape)
                        .background(tokens.background.copy(alpha = 0.78f)),
                ) {
                    Icon(
                        imageVector = LucideIcons.X,
                        contentDescription = "Kapat",
                        tint = tokens.textPrimary,
                    )
                }
            }
        }
    }
}

@Composable
fun FileAttachmentRow(
    fileName: String,
    sizeBytes: Long,
) {
    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(tokens.surfaceVariant.copy(alpha = 0.75f))
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(34.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(tokens.accent.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = LucideIcons.FileText,
                contentDescription = null,
                tint = tokens.accent,
                modifier = Modifier.size(18.dp),
            )
        }
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = fileName,
                color = tokens.textPrimary,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "${formatFileSize(sizeBytes)} · PQ-E2EE",
                color = tokens.textSecondary,
                fontSize = 10.sp,
            )
        }
    }
}

private fun decodeSampledBitmapFromBytes(bytes: ByteArray, maxDim: Int): Bitmap? = runCatching {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    while (bounds.outWidth / sample > maxDim || bounds.outHeight / sample > maxDim) {
        sample *= 2
    }
    val opts = BitmapFactory.Options().apply { inSampleSize = sample }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
}.getOrNull()
