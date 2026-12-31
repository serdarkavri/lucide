package com.lucide.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class LocalChatStoreTest {
    @get:Rule
    val tempFolder = TemporaryFolder()

    private fun xorCipher(key: Byte): (ByteArray) -> ByteArray = { input ->
        ByteArray(input.size) { i -> (input[i].toInt() xor key.toInt()).toByte() }
    }

    @Test
    fun saveAndLoadRoundtripPreservesChatsMessagesAndBlockedPeers() {
        val dir = tempFolder.newFolder("lucide-store")
        val store = LocalChatStore(dir)
        val enc = xorCipher(0x5A)
        val dec = xorCipher(0x5A)
        val accountScope = "0123456789abcdef0123456789abcdef"

        val state = LocalState(
            onboardingSeen = true,
            displayName = "Serdar",
            peerNames = mapOf("a".repeat(64) to "Alice"),
            blockedPeers = setOf("b".repeat(64)),
            chats = listOf(
                Chat(
                    id = "c1",
                    title = "@Alice",
                    kind = ChatKind.CONTACT,
                    accountId = "a".repeat(64),
                    createdAt = 1_000L,
                    lastMessage = "selam",
                    lastMessageAt = 2_000L,
                    ttlSec = 300,
                    pinned = true,
                    muted = true,
                    unreadCount = 4,
                ),
            ),
            messages = listOf(
                LocalMessage(
                    id = "m1",
                    chatId = "c1",
                    senderId = "a".repeat(64),
                    body = "selam",
                    timestampMs = 2_000L,
                    pinned = true,
                    reactions = mapOf("🔥" to listOf("a".repeat(64))),
                    ttlSec = 300,
                    expiresAtMs = 9_999_999L,
                    status = MessageStatus.DELIVERED,
                    remoteMsgId = "00112233445566778899aabbccddeeff",
                ),
            ),
        )

        store.save(state, enc, accountScope)
        val loaded = store.load(dec, enc, accountScope)

        assertTrue(loaded.onboardingSeen)
        assertEquals("Serdar", loaded.displayName)
        assertEquals(mapOf("a".repeat(64) to "Alice"), loaded.peerNames)
        assertEquals(setOf("b".repeat(64)), loaded.blockedPeers)
        assertEquals(1, loaded.chats.size)
        assertEquals(true, loaded.chats.first().pinned)
        assertEquals(true, loaded.chats.first().muted)
        assertEquals(4, loaded.chats.first().unreadCount)
        assertEquals(1, loaded.messages.size)
        assertEquals(listOf("a".repeat(64)), loaded.messages.first().reactions["🔥"])
    }

    @Test
    fun encryptedBackupRoundtripAndWrongKeyRejection() {
        val dir = tempFolder.newFolder("lucide-backup")
        val store = LocalChatStore(dir)
        val state = LocalState(
            onboardingSeen = true,
            displayName = "Serdar",
            blockedPeers = setOf("c".repeat(64)),
            chats = listOf(Chat(id = "c2", title = "Grup", kind = ChatKind.GROUP)),
            messages = listOf(
                LocalMessage(
                    id = "m2",
                    chatId = "c2",
                    senderId = LocalChatStore.LOCAL_SENDER_ID,
                    body = "yedek mesaji",
                    timestampMs = 5_000L,
                ),
            ),
        )

        val backup = store.exportEncryptedBackup(state, xorCipher(0x33))
        val restored = store.importEncryptedBackup(backup, xorCipher(0x33))
        assertNotNull(restored)
        assertEquals("Serdar", restored?.displayName)
        assertEquals(setOf("c".repeat(64)), restored?.blockedPeers)
        assertEquals(1, restored?.messages?.size)

        // Bozuk magic basligi veya yanlis anahtar reddedilmeli
        val badMagic = backup.copyOf().apply { this[0] = 'X'.code.toByte() }
        assertNull(store.importEncryptedBackup(badMagic, xorCipher(0x33)))
        assertNull(store.importEncryptedBackup(backup) { throw IllegalStateException("bad key") })
    }

    @Test
    fun legacyPlaintextStateMigratesAndDeletesPlaintextFile() {
        val dir = tempFolder.newFolder("lucide-legacy")
        val legacy = File(dir, "lucide_local_state.json")
        legacy.writeText("""{"onboardingSeen":true,"displayName":"Eski","chats":[],"messages":[]}""")

        val store = LocalChatStore(dir)
        val loaded = store.load(xorCipher(0x11), xorCipher(0x11), "deadbeef12345678")

        assertTrue(loaded.onboardingSeen)
        assertEquals("Eski", loaded.displayName)
        assertFalse(legacy.exists())
        assertTrue(File(dir, "lucide_local_state_deadbeef12345678.enc").exists())
    }

    @Test
    fun ensureSavedChatAndPurgeExpiredAndPeerLabelDisambiguation() {
        val own = "a".repeat(64)
        val peer1 = "1111" + "0".repeat(60)
        val peer2 = "2222" + "0".repeat(60)

        val ensured = LocalChatStore.ensureSavedChat(
            listOf(Chat(id = "c1", title = "Kisi", kind = ChatKind.CONTACT, accountId = peer1)),
            own,
        )
        assertEquals(2, ensured.size)
        assertEquals(LocalChatStore.SAVED_CHAT_ID, ensured.first().id)

        val active = LocalMessage("m1", "c1", peer1, "kalici", 100L, expiresAtMs = 5_000L)
        val expired = LocalMessage("m2", "c1", peer1, "eski", 100L, expiresAtMs = 1_000L)
        val purged = LocalChatStore.purgeExpiredMessages(listOf(active, expired), nowMs = 2_000L)
        assertEquals(listOf("m1"), purged.map { it.id })

        val peerNames = mapOf(peer1 to "Ali", peer2 to "ali")
        assertEquals("@Ali#1111", LocalChatStore.resolvePeerLabel(peer1, peerNames))
        assertEquals("@ali#2222", LocalChatStore.resolvePeerLabel(peer2, peerNames))
        assertEquals("@Veli", LocalChatStore.resolvePeerLabel(peer1, mapOf(peer1 to "Veli")))
    }
}
