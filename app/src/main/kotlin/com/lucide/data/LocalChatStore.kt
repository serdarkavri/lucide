package com.lucide.data

import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Yerel sohbet turleri. */
enum class ChatKind {
    SAVED,
    CONTACT,
    GROUP,
    CHANNEL,
}

/** Telegram tarzi sohbet klasorleri. */
enum class ChatFolder {
    ALL,
    CONTACTS,
    GROUPS,
    CHANNELS,
}

/** Faz 2.1 yerel sohbet kaydi (Faz 3'te Rust SQLCipher'a tasinacak). */
data class Chat(
    val id: String,
    val title: String,
    val kind: ChatKind,
    val accountId: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
    val lastMessage: String? = null,
)

data class LocalState(
    val onboardingSeen: Boolean = false,
    val chats: List<Chat> = emptyList(),
)

/**
 * Cihaz ici kalici JSON depolama: filesDir/lucide_local_state.json.
 * Sahte sohbet uretmez; yalnizca kullanici girdilerini ve Kayitli Mesajlar'i tutar.
 */
class LocalChatStore(filesDir: File) {
    private val stateFile = File(filesDir, STATE_FILE)
    private val tempFile = File(filesDir, "$STATE_FILE.tmp")

    @Synchronized
    fun load(): LocalState {
        if (!stateFile.exists()) return LocalState()
        return try {
            val root = JSONObject(stateFile.readText())
            val chatsJson = root.optJSONArray(KEY_CHATS) ?: JSONArray()
            val chats = buildList {
                for (index in 0 until chatsJson.length()) {
                    val item = chatsJson.optJSONObject(index) ?: continue
                    val id = item.optString("id").trim()
                    val title = item.optString("title").trim()
                    if (id.isEmpty() || title.isEmpty()) continue
                    val kind = runCatching {
                        ChatKind.valueOf(item.optString("kind"))
                    }.getOrNull() ?: continue
                    val accountId = item.optString("accountId").takeIf { it.isNotBlank() }
                    val lastMessage = item.optString("lastMessage").takeIf { it.isNotBlank() }
                    add(
                        Chat(
                            id = id,
                            title = title,
                            kind = kind,
                            accountId = accountId,
                            createdAt = item.optLong("createdAt", System.currentTimeMillis()),
                            lastMessage = lastMessage,
                        )
                    )
                }
            }
            LocalState(
                onboardingSeen = root.optBoolean(KEY_ONBOARDING_SEEN, false),
                chats = chats,
            )
        } catch (_: Exception) {
            LocalState()
        }
    }

    @Synchronized
    fun save(state: LocalState) {
        val root = JSONObject().apply {
            put(KEY_ONBOARDING_SEEN, state.onboardingSeen)
            put(
                KEY_CHATS,
                JSONArray().apply {
                    state.chats.forEach { chat ->
                        put(
                            JSONObject().apply {
                                put("id", chat.id)
                                put("title", chat.title)
                                put("kind", chat.kind.name)
                                chat.accountId?.let { put("accountId", it) }
                                chat.lastMessage?.let { put("lastMessage", it) }
                                put("createdAt", chat.createdAt)
                            }
                        )
                    }
                },
            )
        }
        stateFile.parentFile?.mkdirs()
        tempFile.writeText(root.toString(2))
        if (!tempFile.renameTo(stateFile)) {
            stateFile.writeText(tempFile.readText())
            tempFile.delete()
        }
    }

    companion object {
        const val SAVED_CHAT_ID = "saved-messages"
        const val SAVED_CHAT_TITLE = "Kayıtlı Mesajlar"
        private const val STATE_FILE = "lucide_local_state.json"
        private const val KEY_ONBOARDING_SEEN = "onboardingSeen"
        private const val KEY_CHATS = "chats"

        /**
         * Kullanicinin kendi accountId'sine bagli tek "Kayitli Mesajlar" sohbetini
         * listenin basina yerlestirir. Diger sohbetlerin sirasini korur.
         */
        fun ensureSavedChat(chats: List<Chat>, accountId: String): List<Chat> {
            val existing = chats.firstOrNull { it.kind == ChatKind.SAVED }
            val saved = Chat(
                id = SAVED_CHAT_ID,
                title = SAVED_CHAT_TITLE,
                kind = ChatKind.SAVED,
                accountId = accountId,
                createdAt = existing?.createdAt ?: System.currentTimeMillis(),
                lastMessage = existing?.lastMessage,
            )
            val others = chats
                .filter { it.kind != ChatKind.SAVED && it.id != SAVED_CHAT_ID }
                .distinctBy { it.id }
            return listOf(saved) + others
        }

        /** 64 karakterlik Account ID'yi baslikta okunur kisa forma cevirir. */
        fun shortAccountId(accountId: String): String =
            if (accountId.length <= 18) {
                accountId
            } else {
                "${accountId.take(8)}…${accountId.takeLast(6)}"
            }

        /** Account ID'yi 8'li gruplara bolerek kart/satirlarda sarilabilir yapar. */
        fun groupAccountId(accountId: String): String =
            accountId.chunked(8).joinToString(" ")
    }
}
