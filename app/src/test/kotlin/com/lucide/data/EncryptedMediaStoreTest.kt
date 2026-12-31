package com.lucide.data

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class EncryptedMediaStoreTest {
    @get:Rule
    val tempFolder = TemporaryFolder()

    private fun xorCipher(key: Byte): (ByteArray) -> ByteArray = { input ->
        ByteArray(input.size) { i -> (input[i].toInt() xor key.toInt()).toByte() }
    }

    @Test
    fun encryptInPlaceReplacesPlaintextAndDecryptsCleanly() {
        val filesDir = tempFolder.newFolder("files")
        val cacheDir = tempFolder.newFolder("cache")
        val mediaDir = File(filesDir, "media").apply { mkdirs() }
        val plainFile = File(mediaDir, "photo.jpg")
        val originalBytes = "secret-jpeg-bytes-12345".toByteArray(Charsets.UTF_8)
        plainFile.writeBytes(originalBytes)

        val store = EncryptedMediaStore(filesDir, cacheDir)
        val encPath = store.encryptInPlace(plainFile.absolutePath, xorCipher(0x42))

        assertTrue(encPath.endsWith(EncryptedMediaStore.ENCRYPTED_EXT))
        assertFalse(plainFile.exists())
        val encFile = File(encPath)
        assertTrue(encFile.exists())
        assertTrue(store.isEncryptedFile(encFile))
        assertFalse(encFile.readBytes().contentEquals(originalBytes))

        val decrypted = store.decryptBytes(encPath, xorCipher(0x42))
        assertNotNull(decrypted)
        assertArrayEquals(originalBytes, decrypted)

        val tempPlayable = store.decryptToTempFile(encPath, xorCipher(0x42))
        assertNotNull(tempPlayable)
        assertArrayEquals(originalBytes, tempPlayable!!.readBytes())
        assertTrue(tempPlayable.name.endsWith(".jpg"))

        store.cleanupPreviewCache()
        assertFalse(tempPlayable.exists())
    }

    @Test
    fun deleteUnreferencedMediaBlocksTraversalOutsideMediaDir() {
        val filesDir = tempFolder.newFolder("files2")
        val cacheDir = tempFolder.newFolder("cache2")
        val mediaDir = File(filesDir, "media").apply { mkdirs() }
        val inside = File(mediaDir, "voice.m4a.lmd").apply { writeBytes(byteArrayOf(1, 2, 3)) }
        val kept = File(mediaDir, "kept.m4a.lmd").apply { writeBytes(byteArrayOf(4, 5, 6)) }
        val outside = File(filesDir, "lucide_local_state.enc").apply { writeBytes(byteArrayOf(9, 9)) }

        val store = EncryptedMediaStore(filesDir, cacheDir)
        val deleted = store.deleteUnreferencedMedia(
            removedPaths = setOf(inside.absolutePath, kept.absolutePath, outside.absolutePath),
            remainingPaths = setOf(kept.absolutePath),
        )

        assertEquals(1, deleted)
        assertFalse(inside.exists())
        assertTrue(kept.exists())
        assertTrue(outside.exists())
    }

    @Test
    fun pruneStaleBlobsRemovesOnlyExpiredFiles() {
        val filesDir = tempFolder.newFolder("files3")
        val cacheDir = tempFolder.newFolder("cache3")
        val blobsDir = File(filesDir, "blobs").apply { mkdirs() }
        val now = 10_000_000L
        val oldBlob = File(blobsDir, "old.bin").apply {
            writeBytes(byteArrayOf(1))
            setLastModified(now - 200_000L)
        }
        val freshBlob = File(blobsDir, "fresh.bin").apply {
            writeBytes(byteArrayOf(2))
            setLastModified(now - 10_000L)
        }

        val store = EncryptedMediaStore(filesDir, cacheDir)
        val deleted = store.pruneStaleBlobs(ttlMs = 100_000L, nowMs = now)

        assertEquals(1, deleted)
        assertFalse(oldBlob.exists())
        assertTrue(freshBlob.exists())
    }
}
