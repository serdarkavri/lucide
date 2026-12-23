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

/** Yerel mesajin iletim durumu (P2P ag katmani Faz 4.1'de baglandi). */
enum class MessageStatus {
    LOCAL_SAVED,
    QUEUED,
    DELIVERED,
    READ,
}

/** Faz 2.2 yerel mesaj kaydi (Faz 3'te Rust SQLCipher'a tasinacak). */
data class LocalMessage(
    val id: String,
    val chatId: String,
    val senderId: String,
    val body: String,
    val timestampMs: Long,
    val replyToId: String? = null,
    val pinned: Boolean = false,
    val reactions: Map<String, List<String>> = emptyMap(),
    val ttlSec: Int = 0,
    val expiresAtMs: Long? = null,
    val status: MessageStatus = MessageStatus.LOCAL_SAVED,
    val remoteMsgId: String? = null,
    val attachmentPath: String? = null,
    val attachmentName: String? = null,
    val attachmentMime: String? = null,
    val attachmentSize: Long = 0L,
    val voiceDurationMs: Int = 0,
    val voiceWaveform: List<Int> = emptyList(),
    val editedAtMs: Long? = null,
) {
    fun isExpired(nowMs: Long): Boolean = expiresAtMs != null && expiresAtMs <= nowMs
}

/** Faz 2.1 yerel sohbet kaydi (Faz 3'te Rust SQLCipher'a tasinacak). */
data class Chat(
    val id: String,
    val title: String,
    val kind: ChatKind,
    val accountId: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
    val lastMessage: String? = null,
    val lastMessageAt: Long? = null,
    val ttlSec: Int = 0,
    /** Faz 5.1: Grup/Kanal gossip topic kimligi (64 hex). */
    val topicId: String? = null,
    /** Faz 5.1: Paylasilabilir davet kodu (`lucide-topic://...`). */
    val inviteCode: String? = null,
    /** Faz 5.1: Topic olusturanin Account ID'si (kanalda tek yayinci). */
    val ownerId: String? = null,
    /** Faz 8.1: Sohbeti listenin ustune sabitler. */
    val pinned: Boolean = false,
    /** Faz 8.1: Bu sohbetten gelen yerel P2P bildirimlerini susturur. */
    val muted: Boolean = false,
    /** Faz 8.1: Okunmamis gelen mesaj sayaci. */
    val unreadCount: Int = 0,
)

data class LocalState(
    val onboardingSeen: Boolean = false,
    val chats: List<Chat> = emptyList(),
    val messages: List<LocalMessage> = emptyList(),
    val displayName: String? = null,
    val peerNames: Map<String, String> = emptyMap(),
    val blockedPeers: Set<String> = emptySet(),
)

/**
 * Cihaz ici sifreli kalici depolama: filesDir/lucide_local_state.enc.
 * JSON icerigi Rust cekirdekteki db_key ile ChaCha20-Poly1305 (12-bayt nonce || sifreli veri)
 * kullanilarak sifrelenir. Eski duz metin lucide_local_state.json varsa bir kez
 * sifreli dosyaya tasinir ve duz metin dosya silinir.
 * Sahte sohbet veya sahte mesaj uretmez; yalnizca kullanici girdilerini,
 * Kayitli Mesajlar'i ve sureli mesaj temizligini yonetir.
 */
class LocalChatStore(private val filesDir: File) {
    private val sharedEncFile = File(filesDir, STATE_FILE)
    private val legacyFile = File(filesDir, LEGACY_STATE_FILE)
    private val legacyTempFile = File(filesDir, "$LEGACY_STATE_FILE.tmp")

    private fun targetFiles(accountScope: String?): Pair<File, File> {
        val clean = accountScope?.trim()?.lowercase()?.take(16)?.filter { it in '0'..'9' || it in 'a'..'f' }
        val fileName = if (clean.isNullOrEmpty()) STATE_FILE else "lucide_local_state_$clean.enc"
        return File(filesDir, fileName) to File(filesDir, "$fileName.tmp")
    }

    @Synchronized
    fun load(
        decrypt: (ByteArray) -> ByteArray,
        encrypt: (ByteArray) -> ByteArray,
        accountScope: String? = null,
    ): LocalState {
        val (stateFile, _) = targetFiles(accountScope)
        if (stateFile.exists()) {
            return try {
                val plain = decrypt(stateFile.readBytes())
                val loaded = try {
                    parseState(String(plain, Charsets.UTF_8))
                } finally {
                    plain.fill(0)
                }
                if (legacyFile.exists() || legacyTempFile.exists()) {
                    legacyFile.delete()
                    legacyTempFile.delete()
                }
                loaded
            } catch (_: Exception) {
                LocalState()
            }
        }
        // Hesaba ozel dosya yoksa eski ortak sifreli dosyayi yalnizca bu anahtarla aciliyorsa tasi.
        if (stateFile != sharedEncFile && sharedEncFile.exists()) {
            val migrated = runCatching {
                val plain = decrypt(sharedEncFile.readBytes())
                try {
                    parseState(String(plain, Charsets.UTF_8))
                } finally {
                    plain.fill(0)
                }
            }.getOrNull()
            if (migrated != null) {
                runCatching { save(migrated, encrypt, accountScope) }
                return migrated
            }
            return LocalState()
        }
        if (!legacyFile.exists()) return LocalState()
        val legacy = try {
            parseState(legacyFile.readText(Charsets.UTF_8))
        } catch (_: Exception) {
            return LocalState()
        }
        runCatching {
            save(legacy, encrypt, accountScope)
            if (stateFile.exists()) {
                legacyFile.delete()
                legacyTempFile.delete()
            }
        }
        return legacy
    }

    private fun parseState(json: String): LocalState {
        return try {
            val root = JSONObject(json)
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
                    val lastMessageAt = item.optLong("lastMessageAt", 0L).takeIf { it > 0L }
                    val ttlSec = item.optInt("ttlSec", 0).coerceAtLeast(0)
                    val topicId = item.optString("topicId").takeIf { it.isNotBlank() }
                    val inviteCode = item.optString("inviteCode").takeIf { it.isNotBlank() }
                    val ownerId = item.optString("ownerId").takeIf { it.isNotBlank() }
                    add(
                        Chat(
                            id = id,
                            title = title,
                            kind = kind,
                            accountId = accountId,
                            createdAt = item.optLong("createdAt", System.currentTimeMillis()),
                            lastMessage = lastMessage,
                            lastMessageAt = lastMessageAt,
                            ttlSec = ttlSec,
                            topicId = topicId,
                            inviteCode = inviteCode,
                            ownerId = ownerId,
                            pinned = item.optBoolean("pinned", false),
                            muted = item.optBoolean("muted", false),
                            unreadCount = item.optInt("unreadCount", 0).coerceAtLeast(0),
                        )
                    )
                }
            }
            val messagesJson = root.optJSONArray(KEY_MESSAGES) ?: JSONArray()
            val messages = buildList {
                for (index in 0 until messagesJson.length()) {
                    val item = messagesJson.optJSONObject(index) ?: continue
                    val id = item.optString("id").trim()
                    val chatId = item.optString("chatId").trim()
                    val body = item.optString("body")
                    val attachmentPath = item.optString("attachmentPath").takeIf { it.isNotBlank() }
                    if (id.isEmpty() || chatId.isEmpty() || (body.isEmpty() && attachmentPath == null)) continue
                    val senderId = item.optString("senderId").trim().ifEmpty { LOCAL_SENDER_ID }
                    val status = runCatching {
                        MessageStatus.valueOf(item.optString("status"))
                    }.getOrNull() ?: MessageStatus.LOCAL_SAVED
                    val reactions = LinkedHashMap<String, List<String>>()
                    item.optJSONObject("reactions")?.let { reactionsObj ->
                        val keys = reactionsObj.keys()
                        while (keys.hasNext()) {
                            val emoji = keys.next()
                            val sendersJson = reactionsObj.optJSONArray(emoji) ?: continue
                            val senders = buildList {
                                for (i in 0 until sendersJson.length()) {
                                    val sender = sendersJson.optString(i)
                                    if (sender.isNotBlank()) add(sender)
                                }
                            }
                            if (senders.isNotEmpty()) reactions[emoji] = senders
                        }
                    }
                    val replyToId = item.optString("replyToId").takeIf { it.isNotBlank() }
                    val remoteMsgId = item.optString("remoteMsgId").takeIf { it.isNotBlank() }
                    val expiresAtMs = if (item.has("expiresAtMs") && !item.isNull("expiresAtMs")) {
                        item.optLong("expiresAtMs")
                    } else {
                        null
                    }
                    val editedAtMs = if (item.has("editedAtMs") && !item.isNull("editedAtMs")) {
                        item.optLong("editedAtMs").takeIf { it > 0L }
                    } else {
                        null
                    }
                    add(
                        LocalMessage(
                            id = id,
                            chatId = chatId,
                            senderId = senderId,
                            body = body,
                            timestampMs = item.optLong("timestampMs", 0L),
                            replyToId = replyToId,
                            pinned = item.optBoolean("pinned", false),
                            reactions = reactions,
                            ttlSec = item.optInt("ttlSec", 0).coerceAtLeast(0),
                            expiresAtMs = expiresAtMs,
                            status = status,
                            remoteMsgId = remoteMsgId,
                            attachmentPath = attachmentPath,
                            attachmentName = item.optString("attachmentName").takeIf { it.isNotBlank() },
                            attachmentMime = item.optString("attachmentMime").takeIf { it.isNotBlank() },
                            attachmentSize = item.optLong("attachmentSize", 0L).coerceAtLeast(0L),
                            voiceDurationMs = item.optInt("voiceDurationMs", 0).coerceAtLeast(0),
                            voiceWaveform = buildList {
                                item.optJSONArray("voiceWaveform")?.let { arr ->
                                    for (i in 0 until arr.length()) {
                                        add(arr.optInt(i, 25).coerceIn(0, 100))
                                    }
                                }
                            },
                            editedAtMs = editedAtMs,
                        )
                    )
                }
            }
            val displayName = root.optString(KEY_DISPLAY_NAME).trim().ifEmpty { null }
            val peerNames = LinkedHashMap<String, String>()
            root.optJSONObject(KEY_PEER_NAMES)?.let { peersObj ->
                val keys = peersObj.keys()
                while (keys.hasNext()) {
                    val peerId = keys.next()
                    val peerName = peersObj.optString(peerId).trim()
                    if (peerId.isNotBlank() && peerName.isNotBlank()) {
                        peerNames[peerId] = peerName
                    }
                }
            }
            val blockedPeers = LinkedHashSet<String>()
            root.optJSONArray(KEY_BLOCKED_PEERS)?.let { arr ->
                for (i in 0 until arr.length()) {
                    val id = arr.optString(i).trim().lowercase()
                    if (id.isNotEmpty()) blockedPeers.add(id)
                }
            }
            LocalState(
                onboardingSeen = root.optBoolean(KEY_ONBOARDING_SEEN, false),
                chats = chats,
                messages = messages,
                displayName = displayName,
                peerNames = peerNames,
                blockedPeers = blockedPeers,
            )
        } catch (_: Exception) {
            LocalState()
        }
    }

    /** Faz 8.2: Tum yerel sohbet/mesaj/engelli durumunu hesap db_key'i ile sifreli yedekler. */
    fun exportEncryptedBackup(state: LocalState, encrypt: (ByteArray) -> ByteArray): ByteArray {
        val plain = serializeState(state).toByteArray(Charsets.UTF_8)
        val ciphertext = try {
            encrypt(plain)
        } finally {
            plain.fill(0)
        }
        return BACKUP_MAGIC + ciphertext
    }

    /** Faz 8.2: .lucidebackup dosyasini yalnizca ayni 12-kelime hesap anahtariyla acar. */
    fun importEncryptedBackup(bytes: ByteArray, decrypt: (ByteArray) -> ByteArray): LocalState? {
        if (bytes.size <= BACKUP_MAGIC.size) return null
        for (i in BACKUP_MAGIC.indices) {
            if (bytes[i] != BACKUP_MAGIC[i]) return null
        }
        val payload = bytes.copyOfRange(BACKUP_MAGIC.size, bytes.size)
        return runCatching {
            val plain = decrypt(payload)
            try {
                parseState(String(plain, Charsets.UTF_8))
            } finally {
                plain.fill(0)
            }
        }.getOrNull()
    }

    private fun serializeState(state: LocalState): String {
        val root = JSONObject().apply {
            put(KEY_ONBOARDING_SEEN, state.onboardingSeen)
            state.displayName?.takeIf { it.isNotBlank() }?.let { put(KEY_DISPLAY_NAME, it) }
            if (state.peerNames.isNotEmpty()) {
                put(
                    KEY_PEER_NAMES,
                    JSONObject().apply {
                        state.peerNames.forEach { (peerId, peerName) -> put(peerId, peerName) }
                    },
                )
            }
            if (state.blockedPeers.isNotEmpty()) {
                put(
                    KEY_BLOCKED_PEERS,
                    JSONArray().apply { state.blockedPeers.forEach { put(it) } },
                )
            }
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
                                chat.lastMessageAt?.let { put("lastMessageAt", it) }
                                put("ttlSec", chat.ttlSec)
                                put("createdAt", chat.createdAt)
                                chat.topicId?.let { put("topicId", it) }
                                chat.inviteCode?.let { put("inviteCode", it) }
                                chat.ownerId?.let { put("ownerId", it) }
                                put("pinned", chat.pinned)
                                put("muted", chat.muted)
                                put("unreadCount", chat.unreadCount)
                            }
                        )
                    }
                },
            )
            put(
                KEY_MESSAGES,
                JSONArray().apply {
                    state.messages.forEach { message ->
                        put(
                            JSONObject().apply {
                                put("id", message.id)
                                put("chatId", message.chatId)
                                put("senderId", message.senderId)
                                put("body", message.body)
                                put("timestampMs", message.timestampMs)
                                message.replyToId?.let { put("replyToId", it) }
                                put("pinned", message.pinned)
                                put(
                                    "reactions",
                                    JSONObject().apply {
                                        message.reactions.forEach { (emoji, senders) ->
                                            put(emoji, JSONArray().apply { senders.forEach { put(it) } })
                                        }
                                    },
                                )
                                put("ttlSec", message.ttlSec)
                                message.expiresAtMs?.let { put("expiresAtMs", it) }
                                put("status", message.status.name)
                                message.remoteMsgId?.let { put("remoteMsgId", it) }
                                message.attachmentPath?.let { put("attachmentPath", it) }
                                message.attachmentName?.let { put("attachmentName", it) }
                                message.attachmentMime?.let { put("attachmentMime", it) }
                                if (message.attachmentSize > 0L) put("attachmentSize", message.attachmentSize)
                                if (message.voiceDurationMs > 0) put("voiceDurationMs", message.voiceDurationMs)
                                if (message.voiceWaveform.isNotEmpty()) {
                                    put("voiceWaveform", JSONArray().apply { message.voiceWaveform.forEach { put(it) } })
                                }
                                message.editedAtMs?.let { put("editedAtMs", it) }
                            }
                        )
                    }
                },
            )
        }
        return root.toString(2)
    }

    @Synchronized
    fun save(state: LocalState, encrypt: (ByteArray) -> ByteArray, accountScope: String? = null) {
        val (stateFile, tempFile) = targetFiles(accountScope)
        val plaintext = serializeState(state).toByteArray(Charsets.UTF_8)
        val encrypted = try {
            encrypt(plaintext)
        } finally {
            plaintext.fill(0)
        }
        stateFile.parentFile?.mkdirs()
        tempFile.writeBytes(encrypted)
        if (!tempFile.renameTo(stateFile)) {
            stateFile.writeBytes(tempFile.readBytes())
            tempFile.delete()
        }
    }

    companion object {
        const val SAVED_CHAT_ID = "saved-messages"
        const val SAVED_CHAT_TITLE = "Kayıtlı Mesajlar"
        const val LOCAL_SENDER_ID = "local"
        val TTL_OPTIONS: List<Pair<Int, String>> = listOf(
            0 to "Kapalı",
            30 to "30sn",
            300 to "5dk",
            86400 to "24s",
        )
        private const val STATE_FILE = "lucide_local_state.enc"
        private const val LEGACY_STATE_FILE = "lucide_local_state.json"
        private const val KEY_ONBOARDING_SEEN = "onboardingSeen"
        private const val KEY_CHATS = "chats"
        private const val KEY_MESSAGES = "messages"
        private const val KEY_DISPLAY_NAME = "displayName"
        private const val KEY_PEER_NAMES = "peerNames"
        private const val KEY_BLOCKED_PEERS = "blockedPeers"
        private val BACKUP_MAGIC = "LUCIDBK1".toByteArray(Charsets.US_ASCII)

        /**
         * Sunucusuz gorunen ad cozumleyici: tekilse `@ad`, baska bir Account ID
         * ayni adi kullaniyorsa `@ad#4hane` dondurur; ad yoksa kisa Account ID.
         */
        fun resolvePeerLabel(
            accountId: String,
            peerNames: Map<String, String>,
            ownAccountId: String? = null,
            ownDisplayName: String? = null,
        ): String {
            val allNames = LinkedHashMap<String, String>(peerNames)
            if (!ownAccountId.isNullOrBlank() && !ownDisplayName.isNullOrBlank()) {
                allNames[ownAccountId] = ownDisplayName
            }
            val rawName = allNames[accountId]?.trim()?.removePrefix("@")?.trim()
            if (rawName.isNullOrEmpty()) return shortAccountId(accountId)
            val hasConflict = allNames.any { (otherId, otherName) ->
                otherId != accountId &&
                    otherName.trim().removePrefix("@").trim().equals(rawName, ignoreCase = true)
            }
            return if (hasConflict) "@$rawName#${accountId.take(4)}" else "@$rawName"
        }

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
                lastMessageAt = existing?.lastMessageAt,
                ttlSec = existing?.ttlSec ?: 0,
            )
            val others = chats
                .filter { it.kind != ChatKind.SAVED && it.id != SAVED_CHAT_ID }
                .distinctBy { it.id }
            return listOf(saved) + others
        }

        /** Suresi dolmus (expiresAtMs <= now) mesajlari listeden cikarir. */
        fun purgeExpiredMessages(messages: List<LocalMessage>, nowMs: Long): List<LocalMessage> =
            messages.filterNot { it.isExpired(nowMs) }

        /** Her sohbetin son mesaj onizlemesini ve saatini mesaj listesinden yeniden hesaplar. */
        fun refreshChatPreviews(chats: List<Chat>, messages: List<LocalMessage>): List<Chat> {
            if (chats.isEmpty()) return chats
            val byChat = messages.groupBy { it.chatId }
            return chats.map { chat ->
                val last = byChat[chat.id]?.maxByOrNull { it.timestampMs }
                val preview = when {
                    last == null -> null
                    last.body.isNotBlank() -> last.body
                    last.attachmentMime?.startsWith("image/", ignoreCase = true) == true -> "📷 Fotoğraf"
                    last.attachmentMime?.startsWith("audio/", ignoreCase = true) == true -> "🎤 Sesli not"
                    last.attachmentPath != null -> "📎 ${last.attachmentName ?: "Dosya"}"
                    else -> null
                }
                chat.copy(
                    lastMessage = preview,
                    lastMessageAt = last?.timestampMs,
                )
            }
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
