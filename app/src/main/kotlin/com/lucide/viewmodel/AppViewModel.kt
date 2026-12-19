package com.lucide.viewmodel

import android.app.Application
import androidx.lifecycle.ViewModel
import com.lucide.bridge.HardwareKeyStore
import com.lucide.data.Chat
import com.lucide.data.ChatFolder
import com.lucide.data.ChatKind
import com.lucide.data.LocalChatStore
import com.lucide.data.LocalMessage
import com.lucide.data.LocalState
import com.lucide.data.MessageStatus
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.lucide_core.LucideNode
import uniffi.lucide_core.NodeConfig
import uniffi.lucide_core.generateMnemonic
import uniffi.lucide_core.validateMnemonic
import java.util.UUID

/** Rust cekirdeginin gercek durumu. */
sealed interface CoreStatus {
    data object Loading : CoreStatus
    data class Ready(val accountId: String, val health: String) : CoreStatus
    data class Error(val message: String) : CoreStatus
}

data class AppUiState(
    val initialized: Boolean = false,
    val core: CoreStatus = CoreStatus.Loading,
    val onboardingSeen: Boolean = false,
    val onboardingVisible: Boolean = false,
    val settingsVisible: Boolean = false,
    val chats: List<Chat> = emptyList(),
    val messages: List<LocalMessage> = emptyList(),
    val activeChatId: String? = null,
    val query: String = "",
    val folder: ChatFolder = ChatFolder.ALL,
    val createDialogVisible: Boolean = false,
    val createError: String? = null,
    val seedPhrase: String? = null,
    val restoreInProgress: Boolean = false,
    val restoreError: String? = null,
    val restoreSuccess: Boolean = false,
)

/** Aktif klasor + arama sorgusuna gore sohbetleri suzer. */
fun AppUiState.visibleChats(): List<Chat> {
    val normalized = query.trim().lowercase()
    return chats.filter { chat ->
        val inFolder = when (folder) {
            ChatFolder.ALL -> true
            ChatFolder.CONTACTS -> chat.kind == ChatKind.SAVED || chat.kind == ChatKind.CONTACT
            ChatFolder.GROUPS -> chat.kind == ChatKind.GROUP
            ChatFolder.CHANNELS -> chat.kind == ChatKind.CHANNEL
        }
        if (!inFolder) return@filter false
        if (normalized.isEmpty()) return@filter true
        chat.title.lowercase().contains(normalized) ||
            chat.accountId?.lowercase()?.contains(normalized) == true ||
            chat.lastMessage?.lowercase()?.contains(normalized) == true
    }
}

class AppViewModel(application: Application) : ViewModel() {
    private val keyStore = HardwareKeyStore(application)
    private val store = LocalChatStore(application.filesDir)
    private val dataDir: String = application.filesDir.absolutePath
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val nodeLock = Any()

    @Volatile
    private var node: LucideNode? = null

    @Volatile
    private var currentMnemonic: String? = null

    @Volatile
    private var closed: Boolean = false

    private val _uiState = MutableStateFlow(AppUiState())
    val uiState: StateFlow<AppUiState> = _uiState.asStateFlow()

    init {
        scope.launch {
            val loaded = withContext(Dispatchers.IO) { store.load() }
            val now = System.currentTimeMillis()
            val cleanedMessages = LocalChatStore.purgeExpiredMessages(loaded.messages, now)
            val refreshedChats = LocalChatStore.refreshChatPreviews(loaded.chats, cleanedMessages)
            val changed = cleanedMessages.size != loaded.messages.size || refreshedChats != loaded.chats
            if (changed) {
                val snapshot = LocalState(
                    onboardingSeen = loaded.onboardingSeen,
                    chats = refreshedChats,
                    messages = cleanedMessages,
                )
                withContext(Dispatchers.IO) {
                    runCatching { store.save(snapshot) }
                }
            }
            _uiState.update { state ->
                state.copy(
                    chats = refreshedChats,
                    messages = cleanedMessages,
                    onboardingSeen = loaded.onboardingSeen,
                )
            }
            val mnemonic = prepareIdentity()
            startCore(mnemonic)
        }
    }

    /**
     * Mevcut Keystore seed'ini döndürür; yoksa veya bozuksa gerçek 12 kelimelik
     * BIP-39 ifadesi üretip şifreli kaydeder. Seed düz metni asla kalıcı değildir.
     */
    private suspend fun prepareIdentity(): String = withContext(Dispatchers.IO) {
        val existing = runCatching { keyStore.loadEncryptedSeed() }.getOrNull()
        if (existing != null && runCatching { validateMnemonic(existing) }.getOrDefault(false)) {
            existing
        } else {
            val fresh = generateMnemonic()
            runCatching { keyStore.saveEncryptedSeed(fresh) }
            fresh
        }
    }

    private suspend fun startCore(mnemonic: String) {
        currentMnemonic = mnemonic
        _uiState.update { it.copy(core = CoreStatus.Loading) }
        val result: CoreStatus = withContext(Dispatchers.IO) {
            runCatching {
                closeNode()
                val started = LucideNode.start(
                    NodeConfig(
                        dataDir = dataDir,
                        mnemonic = mnemonic,
                        customRelays = emptyList(),
                    )
                )
                val ready = CoreStatus.Ready(
                    accountId = started.accountId(),
                    health = started.healthCheck(),
                )
                val attached = synchronized(nodeLock) {
                    if (closed) {
                        false
                    } else {
                        node = started
                        true
                    }
                }
                if (attached) {
                    ready
                } else {
                    runCatching { started.close() }
                    CoreStatus.Error("Core kapatildi")
                }
            }.getOrElse { error ->
                CoreStatus.Error(error.message ?: error.javaClass.simpleName)
            }
        }

        if (result is CoreStatus.Ready) {
            val current = _uiState.value
            val merged = LocalChatStore.ensureSavedChat(current.chats, result.accountId)
            if (merged != current.chats) {
                val snapshot = LocalState(
                    onboardingSeen = current.onboardingSeen,
                    chats = merged,
                    messages = current.messages,
                )
                withContext(Dispatchers.IO) {
                    runCatching { store.save(snapshot) }
                }
            }
            _uiState.update { state ->
                val firstBoot = !state.initialized
                state.copy(
                    initialized = true,
                    core = result,
                    chats = merged,
                    onboardingVisible = if (firstBoot) !state.onboardingSeen else state.onboardingVisible,
                )
            }
        } else {
            _uiState.update { state ->
                val firstBoot = !state.initialized
                state.copy(
                    initialized = true,
                    core = result,
                    onboardingVisible = if (firstBoot) !state.onboardingSeen else state.onboardingVisible,
                )
            }
        }
    }

    fun retryCore() {
        if (_uiState.value.core is CoreStatus.Loading) return
        scope.launch {
            val mnemonic = currentMnemonic ?: prepareIdentity()
            startCore(mnemonic)
        }
    }

    /** Mevcut 12 kelime ile hesabı geri yükler: doğrula, şifreli kaydet, core'u yeniden başlat. */
    fun restoreAccount(rawPhrase: String) {
        if (_uiState.value.restoreInProgress) return
        val phrase = rawPhrase.trim().lowercase()
        if (phrase.isEmpty()) {
            _uiState.update { it.copy(restoreError = "Kurtarma ifadesi boş olamaz.") }
            return
        }
        scope.launch {
            _uiState.update {
                it.copy(restoreInProgress = true, restoreError = null, restoreSuccess = false)
            }
            val valid = withContext(Dispatchers.IO) {
                runCatching { validateMnemonic(phrase) }.getOrDefault(false)
            }
            if (!valid) {
                _uiState.update { state ->
                    state.copy(
                        restoreInProgress = false,
                        restoreError = "Geçersiz BIP-39 kurtarma ifadesi. 12 kelimeyi doğru yazdığınızdan emin olun.",
                    )
                }
                return@launch
            }
            val saved = withContext(Dispatchers.IO) {
                runCatching { keyStore.saveEncryptedSeed(phrase) }.isSuccess
            }
            if (!saved) {
                _uiState.update { state ->
                    state.copy(
                        restoreInProgress = false,
                        restoreError = "İfade cihaza kaydedilemedi. Tekrar deneyin.",
                    )
                }
                return@launch
            }
            startCore(phrase)
            _uiState.update { state ->
                state.copy(restoreInProgress = false, restoreSuccess = true, seedPhrase = null)
            }
        }
    }

    /** Keystore'daki kurtarma ifadesini UI'da gösterim için açar (ekranda görünene kadar deşifre edilmez). */
    fun revealSeed() {
        if (_uiState.value.seedPhrase != null) return
        val seed = runCatching { keyStore.loadEncryptedSeed() }.getOrNull()
        _uiState.update { it.copy(seedPhrase = seed) }
    }

    fun hideSeed() {
        _uiState.update { it.copy(seedPhrase = null) }
    }

    fun completeOnboarding() {
        _uiState.update { it.copy(onboardingSeen = true, onboardingVisible = false) }
        persistCurrent()
    }

    fun reopenOnboarding() {
        _uiState.update { it.copy(settingsVisible = false, onboardingVisible = true) }
    }

    fun openSettings() {
        _uiState.update { it.copy(settingsVisible = true) }
    }

    fun closeSettings() {
        _uiState.update { it.copy(settingsVisible = false) }
    }

    fun onQueryChange(query: String) {
        _uiState.update { it.copy(query = query) }
    }

    fun onFolderSelect(folder: ChatFolder) {
        _uiState.update { it.copy(folder = folder) }
    }

    fun openCreateDialog() {
        _uiState.update { it.copy(createDialogVisible = true, createError = null) }
    }

    fun dismissCreateDialog() {
        _uiState.update { it.copy(createDialogVisible = false, createError = null) }
    }

    fun clearCreateError() {
        if (_uiState.value.createError != null) {
            _uiState.update { it.copy(createError = null) }
        }
    }

    fun createChat(kind: ChatKind, rawInput: String) {
        val current = _uiState.value
        val input = rawInput.trim()
        val validationError = validateNewChat(kind, input, current)
        if (validationError != null) {
            _uiState.update { it.copy(createError = validationError) }
            return
        }

        val chat = buildChat(kind, input)
        val saved = current.chats.firstOrNull { it.kind == ChatKind.SAVED }
        val others = current.chats.filter { it.kind != ChatKind.SAVED }
        val updatedChats = listOfNotNull(saved, chat) + others

        _uiState.update {
            it.copy(
                chats = updatedChats,
                createDialogVisible = false,
                createError = null,
            )
        }
        val snapshot = LocalState(
            onboardingSeen = _uiState.value.onboardingSeen,
            chats = updatedChats,
            messages = current.messages,
        )
        val savedOk = runCatching { store.save(snapshot) }.isSuccess
        if (!savedOk) {
            _uiState.update { state ->
                state.copy(
                    chats = state.chats.filterNot { it.id == chat.id },
                    createDialogVisible = true,
                    createError = "Sohbet kaydedilemedi. Tekrar deneyin.",
                )
            }
        }
    }

    private fun validateNewChat(kind: ChatKind, input: String, state: AppUiState): String? {
        if (input.isEmpty()) {
            return when (kind) {
                ChatKind.CONTACT -> "Account ID gerekli."
                ChatKind.GROUP -> "Grup adı gerekli."
                ChatKind.CHANNEL -> "Kanal adı gerekli."
                ChatKind.SAVED -> "Geçersiz sohbet türü."
            }
        }
        return when (kind) {
            ChatKind.CONTACT -> {
                if (!ACCOUNT_ID_REGEX.matches(input)) {
                    return "Account ID 64 karakter hexadecimal olmalı."
                }
                val normalized = input.lowercase()
                val ownId = (state.core as? CoreStatus.Ready)?.accountId
                if (ownId != null && normalized.equals(ownId, ignoreCase = true)) {
                    return "Bu sizin Account ID'niz. Kendi notlarınız için Kayıtlı Mesajlar kullanılır."
                }
                val duplicate = state.chats.any {
                    it.kind == ChatKind.CONTACT &&
                        it.accountId?.equals(normalized, ignoreCase = true) == true
                }
                if (duplicate) "Bu Account ID zaten kişilerde kayıtlı." else null
            }
            ChatKind.GROUP, ChatKind.CHANNEL -> {
                if (input.length > 64) return "Ad en fazla 64 karakter olabilir."
                val duplicate = state.chats.any {
                    it.kind == kind && it.title.equals(input, ignoreCase = true)
                }
                if (duplicate) {
                    if (kind == ChatKind.GROUP) "Bu isimde bir grup zaten var." else "Bu isimde bir kanal zaten var."
                } else {
                    null
                }
            }
            ChatKind.SAVED -> "Geçersiz sohbet türü."
        }
    }

    private fun buildChat(kind: ChatKind, input: String): Chat {
        val now = System.currentTimeMillis()
        val suffix = UUID.randomUUID().toString()
        return when (kind) {
            ChatKind.CONTACT -> {
                val accountId = input.lowercase()
                Chat(
                    id = "contact:$suffix",
                    title = LocalChatStore.shortAccountId(accountId),
                    kind = ChatKind.CONTACT,
                    accountId = accountId,
                    createdAt = now,
                )
            }
            ChatKind.GROUP -> Chat(
                id = "group:$suffix",
                title = input,
                kind = ChatKind.GROUP,
                createdAt = now,
            )
            ChatKind.CHANNEL -> Chat(
                id = "channel:$suffix",
                title = input,
                kind = ChatKind.CHANNEL,
                createdAt = now,
            )
            ChatKind.SAVED -> error("Kayıtlı Mesajlar otomatik oluşturulur")
        }
    }

    fun openChat(chatId: String) {
        if (_uiState.value.chats.none { it.id == chatId }) return
        purgeExpiredMessages()
        _uiState.update { it.copy(activeChatId = chatId) }
    }

    fun closeChat() {
        if (_uiState.value.activeChatId != null) {
            _uiState.update { it.copy(activeChatId = null) }
        }
    }

    fun sendMessage(chatId: String, rawBody: String, replyToId: String? = null) {
        val body = rawBody.trim()
        if (body.isEmpty()) return
        val current = _uiState.value
        val chat = current.chats.firstOrNull { it.id == chatId } ?: return
        val now = System.currentTimeMillis()
        val validReplyToId = replyToId?.takeIf { id ->
            current.messages.any { it.id == id && it.chatId == chatId }
        }
        val ttlSec = chat.ttlSec.coerceAtLeast(0)
        val message = LocalMessage(
            id = UUID.randomUUID().toString(),
            chatId = chatId,
            senderId = currentSenderId(),
            body = body,
            timestampMs = now,
            replyToId = validReplyToId,
            ttlSec = ttlSec,
            expiresAtMs = if (ttlSec > 0) now + ttlSec * 1000L else null,
            status = if (chat.kind == ChatKind.SAVED) MessageStatus.LOCAL_SAVED else MessageStatus.QUEUED,
        )
        val messages = current.messages + message
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()
    }

    fun togglePin(messageId: String) {
        val current = _uiState.value
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        val pin = !target.pinned
        val messages = current.messages.map { message ->
            when {
                message.id == messageId -> message.copy(pinned = pin)
                pin && message.chatId == target.chatId && message.pinned -> message.copy(pinned = false)
                else -> message
            }
        }
        _uiState.update { it.copy(messages = messages) }
        persistCurrent()
    }

    fun toggleReaction(messageId: String, rawEmoji: String) {
        val emoji = rawEmoji.trim()
        if (emoji.isEmpty()) return
        val current = _uiState.value
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        val senderId = currentSenderId()
        val existing = target.reactions[emoji].orEmpty()
        val updatedSenders = if (senderId in existing) existing - senderId else existing + senderId
        val updatedReactions = LinkedHashMap<String, List<String>>()
        target.reactions.forEach { (key, senders) ->
            if (key == emoji) {
                if (updatedSenders.isNotEmpty()) updatedReactions[key] = updatedSenders
            } else {
                updatedReactions[key] = senders
            }
        }
        if (emoji !in target.reactions && updatedSenders.isNotEmpty()) {
            updatedReactions[emoji] = updatedSenders
        }
        val messages = current.messages.map { message ->
            if (message.id == messageId) message.copy(reactions = updatedReactions) else message
        }
        _uiState.update { it.copy(messages = messages) }
        persistCurrent()
    }

    fun setChatTtl(chatId: String, ttlSec: Int) {
        if (ttlSec < 0) return
        val current = _uiState.value
        if (current.chats.none { it.id == chatId }) return
        val chats = current.chats.map { chat ->
            if (chat.id == chatId) chat.copy(ttlSec = ttlSec) else chat
        }
        if (chats == current.chats) return
        _uiState.update { it.copy(chats = chats) }
        persistCurrent()
    }

    fun deleteMessage(messageId: String) {
        val current = _uiState.value
        if (current.messages.none { it.id == messageId }) return
        val messages = current.messages.filterNot { it.id == messageId }
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()
    }

    fun purgeExpiredMessages() {
        val current = _uiState.value
        val cleaned = LocalChatStore.purgeExpiredMessages(current.messages, System.currentTimeMillis())
        if (cleaned.size == current.messages.size) return
        val chats = LocalChatStore.refreshChatPreviews(current.chats, cleaned)
        _uiState.update { it.copy(messages = cleaned, chats = chats) }
        persistCurrent()
    }

    private fun currentSenderId(): String =
        (_uiState.value.core as? CoreStatus.Ready)?.accountId ?: LocalChatStore.LOCAL_SENDER_ID

    /** Mesaj islemlerinde aninda kalici yazma: her degisiklik JSON'a hemen islenir. */
    private fun persistCurrent() {
        val current = _uiState.value
        val snapshot = LocalState(
            onboardingSeen = current.onboardingSeen,
            chats = current.chats,
            messages = current.messages,
        )
        runCatching { store.save(snapshot) }
    }

    private fun closeNode() {
        val old = synchronized(nodeLock) {
            val current = node
            node = null
            current
        }
        if (old != null) {
            runCatching { old.close() }
        }
    }

    override fun onCleared() {
        closed = true
        closeNode()
        scope.cancel()
        super.onCleared()
    }

    companion object {
        private val ACCOUNT_ID_REGEX = Regex("^[0-9a-fA-F]{64}$")
    }
}
