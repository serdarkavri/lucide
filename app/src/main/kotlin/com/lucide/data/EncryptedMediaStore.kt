package com.lucide.data

import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest

/**
 * Faz 10: `filesDir/media/` altindaki fotograf, sesli not ve dosya eklerini diskte
 * `db_key` (ChaCha20-Poly1305) ile sifreli (`LUCIDMD1` baslikli `.lmd`) saklar.
 * Eski duz metin dosyalar geriye donuk uyumlulukla okunabilir; oynatma/gonderim
 * sirasinda yalnizca gecici onbellek kullanilir ve oturum sonunda temizlenir.
 */
class EncryptedMediaStore(
    private val filesDir: File,
    private val cacheDir: File,
) {
    private val mediaDir: File = File(filesDir, "media")
    private val blobsDir: File = File(filesDir, "blobs")
    private val previewDir: File = File(cacheDir, "lucide_media_preview")

    fun isEncryptedFile(file: File): Boolean {
        if (!file.isFile || file.length() <= MAGIC.size) return false
        val header = ByteArray(MAGIC.size)
        val read = runCatching {
            FileInputStream(file).use { it.read(header) }
        }.getOrDefault(0)
        return read == MAGIC.size && header.contentEquals(MAGIC)
    }

    /**
     * `filesDir/media/` icindeki duz metin dosyayi atomik olarak `.lmd` sifreli dosyaya
     * cevirir ve orijinal duz metin dosyayi siler.
     */
    fun encryptInPlace(rawPath: String, encrypt: (ByteArray) -> ByteArray): String {
        val source = File(rawPath)
        if (!source.isFile || isEncryptedFile(source)) return rawPath
        if (!isInsideMediaDir(source)) return rawPath

        val target = if (source.name.endsWith(ENCRYPTED_EXT)) {
            source
        } else {
            File(source.parentFile ?: mediaDir, source.name + ENCRYPTED_EXT)
        }
        val tmp = File(target.parentFile ?: mediaDir, target.name + ".tmp")

        val plaintext = source.readBytes()
        val ciphertext = try {
            encrypt(plaintext)
        } finally {
            plaintext.fill(0)
        }
        tmp.parentFile?.mkdirs()
        tmp.outputStream().use { out ->
            out.write(MAGIC)
            out.write(ciphertext)
            out.fd.sync()
        }
        if (!tmp.renameTo(target)) {
            target.writeBytes(tmp.readBytes())
            tmp.delete()
        }
        if (target.canonicalFile != source.canonicalFile) {
            source.delete()
        }
        return target.absolutePath
    }

    /**
     * Medya dosyasinin duz metin baytlarini bellekte dondurur (or. BitmapFactory.decodeByteArray).
     */
    fun decryptBytes(rawPath: String, decrypt: (ByteArray) -> ByteArray): ByteArray? {
        val file = File(rawPath)
        if (!file.isFile) return null
        val bytes = runCatching { file.readBytes() }.getOrNull() ?: return null
        if (!hasMagicPrefix(bytes)) return bytes
        val payload = bytes.copyOfRange(MAGIC.size, bytes.size)
        return runCatching { decrypt(payload) }.getOrNull()
    }

    /**
     * MediaPlayer veya Rust `send_blob` icin dosya yolu gerekiyorsa sifreli `.lmd` dosyasini
     * `cacheDir/lucide_media_preview/` altinda gecici olarak acar.
     */
    fun decryptToTempFile(rawPath: String, decrypt: (ByteArray) -> ByteArray): File? {
        val file = File(rawPath)
        if (!file.isFile) return null
        if (!isEncryptedFile(file)) return file
        val plain = decryptBytes(rawPath, decrypt) ?: return null
        return try {
            previewDir.mkdirs()
            val cleanBase = file.name.removeSuffix(ENCRYPTED_EXT)
            val ext = cleanBase.substringAfterLast('.', "").take(8).filter { it.isLetterOrDigit() }
            val hash = sha256Hex(rawPath).take(16)
            val suffix = if (ext.isNotEmpty()) ".$ext" else ".bin"
            val cached = File(previewDir, "dec_$hash$suffix")
            cached.writeBytes(plain)
            cached
        } catch (_: Exception) {
            null
        } finally {
            plain.fill(0)
        }
    }

    /** Gecici medya cozumleme onbellegini temizler. */
    fun cleanupPreviewCache() {
        if (!previewDir.isDirectory) return
        runCatching {
            previewDir.listFiles()?.forEach { file ->
                if (file.isFile) file.delete()
            }
        }
    }

    /** Silinen veya suresi dolan mesajlara ait yalnizca `filesDir/media/` altindaki dosyalari siler. */
    fun deleteUnreferencedMedia(removedPaths: Set<String>, remainingPaths: Set<String>): Int {
        val candidates = removedPaths.filter { it.isNotBlank() }.toSet() -
            remainingPaths.filter { it.isNotBlank() }.toSet()
        if (candidates.isEmpty()) return 0
        var deleted = 0
        candidates.forEach { rawPath ->
            runCatching {
                val file = File(rawPath).canonicalFile
                if (isInsideMediaDir(file) && file.isFile && file.delete()) {
                    deleted += 1
                }
            }
        }
        return deleted
    }

    /** `ttlMs` suresinden eski `/lucide/blobs/1` sifreli onbellek dosyalarini budar. */
    fun pruneStaleBlobs(ttlMs: Long, nowMs: Long = System.currentTimeMillis()): Int {
        if (!blobsDir.isDirectory) return 0
        val cutoff = nowMs - ttlMs
        var deleted = 0
        runCatching {
            blobsDir.listFiles()?.forEach { file ->
                if (file.isFile && file.lastModified() < cutoff && file.delete()) {
                    deleted += 1
                }
            }
        }
        return deleted
    }

    private fun isInsideMediaDir(file: File): Boolean {
        val root = runCatching { mediaDir.canonicalFile }.getOrNull() ?: return false
        val target = runCatching { file.canonicalFile }.getOrNull() ?: return false
        return target.path.startsWith(root.path + File.separator)
    }

    private fun hasMagicPrefix(bytes: ByteArray): Boolean {
        if (bytes.size <= MAGIC.size) return false
        for (i in MAGIC.indices) {
            if (bytes[i] != MAGIC[i]) return false
        }
        return true
    }

    private fun sha256Hex(input: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(input.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    companion object {
        const val ENCRYPTED_EXT = ".lmd"
        private val MAGIC = "LUCIDMD1".toByteArray(Charsets.US_ASCII)
    }
}
