package com.lucide.bridge

import com.lucide.data.Chat
import com.lucide.data.ChatKind
import com.lucide.viewmodel.formatSendErrorMessage
import com.lucide.viewmodel.normalizeServiceNodeIds
import com.lucide.viewmodel.validateNewChatInput
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AppLockStoreTest {
    @Test
    fun pinValidationRequiresExactlySixDigits() {
        assertTrue(AppLockStore.isValidPin("012345"))
        assertFalse(AppLockStore.isValidPin("12345"))
        assertFalse(AppLockStore.isValidPin("1234567"))
        assertFalse(AppLockStore.isValidPin("12345a"))
        assertFalse(AppLockStore.isValidPin(""))
    }

    @Test
    fun exponentialLockoutScheduleCapsAtFifteenMinutes() {
        assertEquals(0L, AppLockStore.lockoutDurationMs(0))
        assertEquals(0L, AppLockStore.lockoutDurationMs(4))
        assertEquals(30_000L, AppLockStore.lockoutDurationMs(5))
        assertEquals(60_000L, AppLockStore.lockoutDurationMs(6))
        assertEquals(300_000L, AppLockStore.lockoutDurationMs(7))
        assertEquals(900_000L, AppLockStore.lockoutDurationMs(8))
        assertEquals(900_000L, AppLockStore.lockoutDurationMs(25))
    }

    @Test
    fun pbkdf2DerivationIsDeterministicAndSensitiveToPinAndSalt() {
        val saltA = ByteArray(16) { it.toByte() }
        val saltB = ByteArray(16) { (it + 1).toByte() }

        val k1 = AppLockStore.deriveKey("482910", saltA)
        val k2 = AppLockStore.deriveKey("482910", saltA)
        val kWrongPin = AppLockStore.deriveKey("482911", saltA)
        val kWrongSalt = AppLockStore.deriveKey("482910", saltB)

        assertEquals(32, k1.size)
        assertArrayEquals(k1, k2)
        assertFalse(k1.contentEquals(kWrongPin))
        assertFalse(k1.contentEquals(kWrongSalt))
    }

    @Test
    fun viewModelHelpersNormalizeServiceNodesAndValidateChats() {
        val validA = "A".repeat(64)
        val validB = "b".repeat(64)
        val normalized = normalizeServiceNodeIds(listOf("  $validA  ", "short", validA.lowercase(), validB))
        assertEquals(listOf(validA.lowercase(), validB), normalized)

        val ownId = validA.lowercase()
        assertNotNull(validateNewChatInput(ChatKind.CONTACT, "not-hex", emptyList(), ownId))
        assertNotNull(validateNewChatInput(ChatKind.CONTACT, ownId, emptyList(), ownId))
        assertNull(validateNewChatInput(ChatKind.CONTACT, validB, emptyList(), ownId))
        assertNotNull(
            validateNewChatInput(
                ChatKind.CONTACT,
                validB,
                listOf(Chat(id = "c1", title = "B", kind = ChatKind.CONTACT, accountId = validB)),
                ownId,
            ),
        )
        assertTrue(formatSendErrorMessage(IllegalStateException("request timed out")).contains("kuyruğa alındı"))
    }
}
