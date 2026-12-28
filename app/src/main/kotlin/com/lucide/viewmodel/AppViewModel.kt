package com.lucide.viewmodel

import android.app.Application
import android.content.Context
import android.net.Uri
import androidx.lifecycle.ViewModel
import com.lucide.bridge.AppLockStore
import com.lucide.bridge.HardwareKeyStore
import com.lucide.bridge.MessageNotifier
import com.lucide.bridge.P2PForegroundService
import com.lucide.bridge.PinVerifyResult
import com.lucide.data.Chat
import com.lucide.data.ChatFolder
import com.lucide.data.ChatKind
import com.lucide.data.LocalChatStore
import com.lucide.data.LocalMessage
import com.lucide.data.LocalState
import com.lucide.data.MessageStatus
import com.lucide.ui.theme.LucideExpressiveAccent
import com.lucide.ui.theme.LucideUiStyle
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.lucide_core.ChatEvent
import uniffi.lucide_core.ChatEventListener
import uniffi.lucide_core.LucideNode
import uniffi.lucide_core.NodeConfig
import uniffi.lucide_core.TopicInvite
import uniffi.lucide_core.TransportMode
import uniffi.lucide_core.generateMnemonic
import uniffi.lucide_core.validateMnemonic
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** Rust cekirdeginin gercek durumu. */
sealed interface CoreStatus {
    data object Loading : CoreStatus
    data class Ready(
        val accountId: String,
        val health: String,
        val p2pStatus: String,
        val transportMode: TransportMode,
    ) : CoreStatus
    data class Error(val message: String) : CoreStatus
}

/** Kisi eklerken 64 hex Account ID icin canli P2P profil onizleme durumu. */
sealed interface PeerLookupState {
    data object Idle : PeerLookupState
    data class Loading(val accountId: String) : PeerLookupState
    data class Found(val accountId: String, val displayName: String?) : PeerLookupState
    data class Offline(val accountId: String) : PeerLookupState
}

/** Faz 4.2: 1-1 sohbette PQ-Hibrit E2EE Guvenlik Numarasi (SAS) dogrulama durumu. */
sealed interface SafetyNumberState {
    data object Idle : SafetyNumberState
    data class Loading(val peerId: String) : SafetyNumberState
    data class Ready(val peerId: String, val safetyNumber: String, val e2eeStatus: String) : SafetyNumberState
    data class Error(val peerId: String, val message: String, val e2eeStatus: String) : SafetyNumberState
}

/** Faz 5.2c: Grup E2EE (Sender Keys) durum ve anahtar yenileme arayuzu. */
sealed interface GroupE2eeState {
    data object Idle : GroupE2eeState
    data class Loading(val topicId: String) : GroupE2eeState
    data class Ready(
        val topicId: String,
        val keyId: Long,
        val peerKeysCount: Int,
        val rotating: Boolean = false,
        val notice: String? = null,
    ) : GroupE2eeState
    data class Error(val topicId: String, val message: String) : GroupE2eeState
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
    val secureScreenEnabled: Boolean = true,
    val presenceEnabled: Boolean = true,
    val uiStyle: LucideUiStyle = LucideUiStyle.LIQUID_GLASS,
    val expressiveAccent: LucideExpressiveAccent = LucideExpressiveAccent.EMERALD,
    val notificationsEnabled: Boolean = true,
    val notificationPreviewEnabled: Boolean = false,
    val appLockEnabled: Boolean = false,
    val appLocked: Boolean = false,
    val onlinePeers: Set<String> = emptySet(),
    val lastSeenPeers: Map<String, Long> = emptyMap(),
    val typingPeers: Set<String> = emptySet(),
    val transportMode: TransportMode = TransportMode.DIRECT_P2P,
    val sendError: String? = null,
    val displayName: String = "",
    val peerNames: Map<String, String> = emptyMap(),
    val peerLookup: PeerLookupState = PeerLookupState.Idle,
    val safetyNumber: SafetyNumberState = SafetyNumberState.Idle,
    val groupE2ee: GroupE2eeState = GroupE2eeState.Idle,
    val serviceNodes: List<String> = emptyList(),
    val registeredUsername: String? = null,
    val usernameBusy: Boolean = false,
    val usernameMessage: String? = null,
    val mailboxSyncMessage: String? = null,
    val blockedPeers: Set<String> = emptySet(),
    val backupStatusMessage: String? = null,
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
    }.sortedWith(
        compareByDescending<Chat> { it.pinned }
            .thenByDescending { it.lastMessageAt ?: it.createdAt },
    )
}

class AppViewModel(private val application: Application) : ViewModel() {
    private val keyStore = HardwareKeyStore(application)
    private val store = LocalChatStore(application.filesDir)
    private val dataDir: String = application.filesDir.absolutePath
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val nodeLock = Any()
    private val persistExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "lucide-persist").apply { isDaemon = true }
    }

    @Volatile
    private var node: LucideNode? = null

    @Volatile
    private var closed: Boolean = false

    @Volatile
    private var currentAccountScope: String? = null

    /** Rust tarafindaki hex msg_id -> yerel UUID mesaj id eslemesi (ACK icin). */
    private val remoteMsgIds = java.util.concurrent.ConcurrentHashMap<String, String>()
    /** Yerel UUID mesaj id -> Rust hex msg_id eslemesi (reply_to icin). */
    private val localToRemoteMsgIds = java.util.concurrent.ConcurrentHashMap<String, String>()
    /** Su anda ag uzerinden gonderilen mesaj kimlikleri (cift gonderimi onler). */
    private val inFlightMessageIds = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    /** Okundu bilgisi (ReadReceipt) gonderilen gelen remoteMsgId'ler. */
    private val sentReadReceipts = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    private var peerLookupJob: Job? = null
    private var safetyNumberJob: Job? = null
    private val remoteTypingJobs = mutableMapOf<String, Job>()
    private var outboundTypingStopJob: Job? = null
    private var outboundTypingPeer: String? = null
    private var lastTypingSentMs: Long = 0L
    @Volatile
    private var appInForeground: Boolean = true
    @Volatile
    private var pendingNotificationChatId: String? = null

    private val settingsPrefs =
        application.getSharedPreferences(SETTINGS_PREFS, Context.MODE_PRIVATE)

    private val _uiState = MutableStateFlow(
        AppUiState(
            secureScreenEnabled = settingsPrefs.getBoolean(KEY_SECURE_SCREEN, true),
            presenceEnabled = settingsPrefs.getBoolean(KEY_PRESENCE_ENABLED, true),
            uiStyle = settingsPrefs.getString(KEY_UI_STYLE, null)
                ?.let { runCatching { LucideUiStyle.valueOf(it) }.getOrNull() }
                ?: LucideUiStyle.LIQUID_GLASS,
            expressiveAccent = settingsPrefs.getString(KEY_EXPRESSIVE_ACCENT, null)
                ?.let { runCatching { LucideExpressiveAccent.valueOf(it) }.getOrNull() }
                ?: LucideExpressiveAccent.EMERALD,
            notificationsEnabled = settingsPrefs.getBoolean(KEY_NOTIFICATIONS_ENABLED, true),
            notificationPreviewEnabled = settingsPrefs.getBoolean(KEY_NOTIFICATION_PREVIEW, false),
            appLockEnabled = AppLockStore.isPinConfigured(application),
            appLocked = AppLockStore.isPinConfigured(application),
            transportMode = settingsPrefs.getString(KEY_TRANSPORT_MODE, null)
                ?.let { runCatching { TransportMode.valueOf(it) }.getOrNull() }
                ?: TransportMode.DIRECT_P2P,
            serviceNodes = settingsPrefs.getString(KEY_SERVICE_NODES, "")
                .orEmpty()
                .split(',')
                .map { it.trim().lowercase() }
                .filter { ACCOUNT_ID_REGEX.matches(it) }
                .distinct(),
            registeredUsername = settingsPrefs.getString(KEY_REGISTERED_USERNAME, null)
                ?.trim()
                ?.takeIf { it.isNotEmpty() },
        ),
    )
    val uiState: StateFlow<AppUiState> = _uiState.asStateFlow()

    /**
     * Rust'tan gelen canli P2P olaylarini ana is parcacigina tasiyip isler.
     * UniFFI callback'i core worker thread'lerinde cagrilir; asla bloklamaz.
     */
    private val chatListener = object : ChatEventListener {
        override fun onEvent(event: ChatEvent) {
            scope.launch { handleCoreEvent(event) }
        }
    }

    init {
        scope.launch {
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

    private suspend fun startCore(mnemonic: String, mode: TransportMode? = null) {
        val transportMode = mode ?: _uiState.value.transportMode
        _uiState.update { it.copy(core = CoreStatus.Loading) }
        val result: CoreStatus = withContext(Dispatchers.IO) {
            runCatching {
                closeNode()
                val started = LucideNode.start(
                    NodeConfig(
                        dataDir = dataDir,
                        mnemonic = mnemonic,
                        transportMode = transportMode,
                        customRelays = emptyList(),
                    )
                )
                val ready = CoreStatus.Ready(
                    accountId = started.accountId(),
                    health = started.healthCheck(),
                    p2pStatus = started.p2pStatus(),
                    transportMode = started.transportMode(),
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
                    // Canli P2P olaylarini dinlemeye basla ve ag izleme servisini ac.
                    runCatching { started.attachListener(chatListener) }
                    P2PForegroundService.setNetworkChangeListener {
                        val active = synchronized(nodeLock) { node }
                        runCatching { active?.onNetworkChanged() }
                    }
                    runCatching { P2PForegroundService.start(application) }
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
            val accountScope = result.accountId.take(16)
            currentAccountScope = accountScope
            val (loaded, expiredAtBoot) = withContext(Dispatchers.IO) {
                val raw = runCatching {
                    store.load(
                        decrypt = { ciphertext -> decryptLocalData(ciphertext) },
                        encrypt = { plaintext -> encryptLocalData(plaintext) },
                        accountScope = accountScope,
                    )
                }.getOrElse { LocalState() }
                val now = System.currentTimeMillis()
                val (expiredMessages, cleanedMessages) = raw.messages.partition { it.isExpired(now) }
                val mergedChats = LocalChatStore.ensureSavedChat(raw.chats, result.accountId)
                val refreshedChats = LocalChatStore.refreshChatPreviews(mergedChats, cleanedMessages)
                val snapshot = LocalState(
                    onboardingSeen = raw.onboardingSeen,
                    chats = refreshedChats,
                    messages = cleanedMessages,
                    displayName = raw.displayName,
                    peerNames = raw.peerNames,
                    blockedPeers = raw.blockedPeers,
                )
                if (snapshot != raw) {
                    runCatching {
                        store.save(snapshot, { plaintext -> encryptLocalData(plaintext) }, accountScope)
                    }
                }
                snapshot to expiredMessages
            }
            if (expiredAtBoot.isNotEmpty()) {
                cleanupAttachmentFiles(expiredAtBoot, loaded.messages)
            }
            pruneStaleBlobs()
            _uiState.update { state ->
                val firstBoot = !state.initialized
                val onboardingSeen = loaded.onboardingSeen || state.onboardingSeen
                state.copy(
                    initialized = true,
                    core = result,
                    onboardingSeen = onboardingSeen,
                    chats = loaded.chats,
                    messages = loaded.messages,
                    displayName = loaded.displayName.orEmpty(),
                    peerNames = loaded.peerNames,
                    blockedPeers = loaded.blockedPeers,
                    onboardingVisible = if (firstBoot) !onboardingSeen else state.onboardingVisible,
                )
            }
            // Kayitli gorunen adi Rust tasima katmanina ilet (imzali zarflarda tasinir).
            if (!loaded.displayName.isNullOrBlank()) {
                scope.launch(Dispatchers.IO) {
                    val active = synchronized(nodeLock) { node } ?: return@launch
                    runCatching { active.setDisplayName(loaded.displayName) }
                }
            }
            // Kayitli remoteMsgId eslemelerini bellege geri yukle (okundu / yanit icin).
            loaded.messages.forEach { msg ->
                val remote = msg.remoteMsgId
                if (remote != null) {
                    remoteMsgIds[remote] = msg.id
                    localToRemoteMsgIds[msg.id] = remote
                }
            }
            // Faz 5.1: kayitli Grup/Kanal topic'lerine yeniden katil.
            rejoinTopics(loaded.chats)
            // Faz 6.2: kayitli topluluk servis dugumlerini uygula ve cevrimdisi posta kutusunu cek.
            val configuredNodes = _uiState.value.serviceNodes
            if (configuredNodes.isNotEmpty()) {
                scope.launch(Dispatchers.IO) {
                    val active = synchronized(nodeLock) { node } ?: return@launch
                    runCatching { active.setServiceNodes(configuredNodes) }
                    runCatching { active.syncMailbox() }
                }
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

    /** Rust'tan gelen canli P2P olaylarini ana is parcaciginda uygular. */
    private suspend fun handleCoreEvent(event: ChatEvent) {
        when (event) {
            is ChatEvent.MessageReceived -> {
                val senderKey = event.senderId.lowercase()
                if (senderKey in _uiState.value.blockedPeers) return
                handleRemoteTyping(event.senderId, false)
                _uiState.update { it.copy(onlinePeers = it.onlinePeers + senderKey) }
                if (remoteMsgIds.containsKey(event.msgId)) return
                val current = _uiState.value
                val existing = current.chats.firstOrNull {
                    it.kind == ChatKind.CONTACT && it.accountId == event.senderId
                }
                val chat = existing ?: buildChat(ChatKind.CONTACT, event.senderId)
                val chats = if (existing != null) {
                    current.chats
                } else {
                    val saved = current.chats.firstOrNull { it.kind == ChatKind.SAVED }
                    listOfNotNull(saved, chat) + current.chats.filter { it.kind != ChatKind.SAVED }
                }
                val ttlSec = event.ttlSec.toInt()
                val localId = UUID.randomUUID().toString()
                val resolvedReplyTo = event.replyTo?.let { remoteMsgIds[it] ?: it }
                val message = LocalMessage(
                    id = localId,
                    chatId = chat.id,
                    senderId = event.senderId,
                    body = event.text,
                    timestampMs = event.timestampMs.toLong(),
                    replyToId = resolvedReplyTo,
                    ttlSec = ttlSec,
                    expiresAtMs = if (ttlSec > 0) event.timestampMs.toLong() + ttlSec * 1000L else null,
                    status = MessageStatus.DELIVERED,
                    remoteMsgId = event.msgId,
                )
                remoteMsgIds[event.msgId] = localId
                localToRemoteMsgIds[localId] = event.msgId
                val messages = LocalChatStore.purgeExpiredMessages(
                    current.messages + message, System.currentTimeMillis(),
                )
                val updatedPeerNames = mergePeerName(current.peerNames, event.senderId, event.senderName)
                val relabeled = relabelContactChats(chats, updatedPeerNames, current.displayName)
                val refreshed = LocalChatStore.refreshChatPreviews(relabeled, messages)
                _uiState.update {
                    it.copy(chats = refreshed, messages = messages, peerNames = updatedPeerNames)
                }
                persistCurrent()
                // Kullanici bu sohbeti su an goruntuluyorsa aninda ReadReceipt gonder.
                if (_uiState.value.activeChatId == chat.id && appInForeground) {
                    sendReadReceiptAsync(event.senderId, event.msgId)
                } else {
                    incrementUnread(chat.id)
                    val notifTitle = refreshed.firstOrNull { it.id == chat.id }?.title ?: chat.title
                    maybeNotifyIncoming(chat.id, notifTitle, event.text)
                }
                // Es canli mesaj gonderdigine gore cevrimici; bekleyen kuyrugu hemen dene.
                retryQueuedForChat(chat.id)
            }
            is ChatEvent.BlobMessageReceived -> {
                val senderKey = event.senderId.lowercase()
                if (senderKey in _uiState.value.blockedPeers) return
                handleRemoteTyping(event.senderId, false)
                _uiState.update { it.copy(onlinePeers = it.onlinePeers + senderKey) }
                if (remoteMsgIds.containsKey(event.msgId)) return
                val current = _uiState.value
                val existing = current.chats.firstOrNull {
                    it.kind == ChatKind.CONTACT && it.accountId == event.senderId
                }
                val chat = existing ?: buildChat(ChatKind.CONTACT, event.senderId)
                val chats = if (existing != null) {
                    current.chats
                } else {
                    current.chats + chat
                }
                val localId = UUID.randomUUID().toString()
                remoteMsgIds[event.msgId] = localId
                localToRemoteMsgIds[localId] = event.msgId
                val replyToLocal = event.replyTo?.let { remoteMsgIds[it] }
                val ttlSec = event.ttlSec.toInt().coerceAtLeast(0)
                val ts = event.timestampMs.toLong().takeIf { it > 0L } ?: System.currentTimeMillis()
                val waveform = event.waveform.map { (it.toInt() and 0xFF).coerceIn(0, 100) }
                val incoming = LocalMessage(
                    id = localId,
                    chatId = chat.id,
                    senderId = event.senderId,
                    body = event.caption,
                    timestampMs = ts,
                    replyToId = replyToLocal,
                    ttlSec = ttlSec,
                    expiresAtMs = if (ttlSec > 0) ts + ttlSec * 1000L else null,
                    status = MessageStatus.DELIVERED,
                    remoteMsgId = event.msgId,
                    attachmentPath = event.filePath,
                    attachmentName = event.fileName,
                    attachmentMime = event.mime,
                    attachmentSize = event.sizeBytes.toLong().coerceAtLeast(0L),
                    voiceDurationMs = event.durationMs.toInt().coerceAtLeast(0),
                    voiceWaveform = waveform,
                )
                val updatedPeerNames = mergePeerName(current.peerNames, event.senderId, event.senderName)
                val relabeledChats = relabelContactChats(chats, updatedPeerNames, current.displayName)
                val messages = LocalChatStore.purgeExpiredMessages(
                    current.messages + incoming, System.currentTimeMillis(),
                )
                val refreshed = LocalChatStore.refreshChatPreviews(relabeledChats, messages)
                _uiState.update {
                    it.copy(
                        chats = refreshed,
                        messages = messages,
                        peerNames = updatedPeerNames,
                    )
                }
                persistCurrent()
                if (_uiState.value.activeChatId == chat.id && appInForeground) {
                    sendReadReceiptAsync(event.senderId, event.msgId)
                } else {
                    incrementUnread(chat.id)
                    val notifTitle = refreshed.firstOrNull { it.id == chat.id }?.title ?: chat.title
                    val preview = when {
                        event.durationMs > 0u -> "Sesli mesaj"
                        event.mime.startsWith("image/") -> "Fotoğraf"
                        event.caption.isNotBlank() -> event.caption
                        else -> "Dosya: ${event.fileName}"
                    }
                    maybeNotifyIncoming(chat.id, notifTitle, preview)
                }
                retryQueuedForChat(chat.id)
            }
            is ChatEvent.TopicMessageReceived -> {
                if (remoteMsgIds.containsKey(event.msgId)) return
                val current = _uiState.value
                val chat = current.chats.firstOrNull { it.topicId == event.topicId }
                if (chat == null || chat.topicId == null) return
                val ttlSec = event.ttlSec.toInt()
                val localId = UUID.randomUUID().toString()
                val resolvedReplyTo = event.replyTo?.let { remoteMsgIds[it] ?: it }
                val message = LocalMessage(
                    id = localId,
                    chatId = chat.id,
                    senderId = event.senderId,
                    body = event.body,
                    timestampMs = event.timestampMs.toLong(),
                    replyToId = resolvedReplyTo,
                    ttlSec = ttlSec,
                    expiresAtMs = if (ttlSec > 0) event.timestampMs.toLong() + ttlSec * 1000L else null,
                    status = MessageStatus.DELIVERED,
                    remoteMsgId = event.msgId,
                )
                remoteMsgIds[event.msgId] = localId
                localToRemoteMsgIds[localId] = event.msgId
                val messages = LocalChatStore.purgeExpiredMessages(
                    current.messages + message, System.currentTimeMillis(),
                )
                val updatedPeerNames = mergePeerName(current.peerNames, event.senderId, event.senderName)
                val relabeled = relabelContactChats(current.chats, updatedPeerNames, current.displayName)
                val refreshed = LocalChatStore.refreshChatPreviews(relabeled, messages)
                _uiState.update {
                    it.copy(messages = messages, chats = refreshed, peerNames = updatedPeerNames)
                }
                persistCurrent()
                if (!event.senderId.equals(currentSenderId(), ignoreCase = true)) {
                    if (!(_uiState.value.activeChatId == chat.id && appInForeground)) {
                        incrementUnread(chat.id)
                    }
                    val senderLabel = LocalChatStore.resolvePeerLabel(
                        accountId = event.senderId,
                        peerNames = updatedPeerNames,
                        ownAccountId = currentSenderId(),
                        ownDisplayName = current.displayName.ifBlank { null },
                    )
                    maybeNotifyIncoming(chat.id, chat.title, "$senderLabel: ${event.body}")
                }
            }
            is ChatEvent.AckReceived -> {
                if (!event.delivered) return
                val localId = remoteMsgIds[event.msgId] ?: return
                markMessageDelivered(localId, event.msgId)
            }
            is ChatEvent.ReadReceived -> {
                markMessageRead(event.msgId)
            }
            is ChatEvent.ReactionReceived -> {
                applyRemoteReaction(
                    topicId = event.topicId,
                    senderId = event.senderId,
                    targetRemoteMsgId = event.targetMsgId,
                    emoji = event.emoji,
                    remove = event.remove,
                )
            }
            is ChatEvent.MessageEdited -> {
                applyRemoteEdit(
                    topicId = event.topicId,
                    senderId = event.senderId,
                    targetRemoteMsgId = event.targetMsgId,
                    newBody = event.newBody,
                    editedAtMs = event.editedAtMs.toLong(),
                )
            }
            is ChatEvent.MessageDeleted -> {
                applyRemoteDelete(
                    topicId = event.topicId,
                    senderId = event.senderId,
                    targetRemoteMsgId = event.targetMsgId,
                )
            }
            is ChatEvent.TypingReceived -> {
                if (event.senderId.lowercase() in _uiState.value.blockedPeers) return
                handleRemoteTyping(event.senderId, event.active)
            }
            is ChatEvent.PeerStatusChanged -> {
                val ownId = (_uiState.value.core as? CoreStatus.Ready)?.accountId
                if (ownId != null && event.peerId.equals(ownId, ignoreCase = true)) {
                    refreshP2pStatus()
                    if (event.online) {
                        _uiState.value.activeChatId?.let { retryQueuedForChat(it) }
                    }
                } else {
                    val peerKey = event.peerId.lowercase()
                    _uiState.update { state ->
                        if (event.online) {
                            state.copy(onlinePeers = state.onlinePeers + peerKey)
                        } else {
                            remoteTypingJobs.remove(peerKey)?.cancel()
                            state.copy(
                                onlinePeers = state.onlinePeers - peerKey,
                                typingPeers = state.typingPeers - peerKey,
                                lastSeenPeers = state.lastSeenPeers + (peerKey to System.currentTimeMillis()),
                            )
                        }
                    }
                    if (event.online) {
                        val active = _uiState.value.chats.firstOrNull { it.id == _uiState.value.activeChatId }
                        if (active?.accountId.equals(peerKey, ignoreCase = true)) {
                            retryQueuedForChat(active!!.id)
                        }
                    }
                }
            }
            is ChatEvent.Error -> {
                if (_uiState.value.activeChatId != null) {
                    _uiState.update { it.copy(sendError = event.message) }
                }
            }
        }
    }

    /** Ayarlar'daki "Yenile": iroh'a ağ değişimini bildirir ve güncel tanıyı UI'a yansıtır. */
    fun refreshNetwork() {
        scope.launch {
            val status = withContext(Dispatchers.IO) {
                val active = synchronized(nodeLock) { node } ?: return@withContext null
                runCatching { active.onNetworkChanged() }
                if (_uiState.value.serviceNodes.isNotEmpty()) {
                    runCatching { active.syncMailbox() }
                }
                runCatching { active.p2pStatus() }.getOrNull()
            }
            if (status != null) {
                _uiState.update { state ->
                    val ready = state.core as? CoreStatus.Ready ?: return@update state
                    state.copy(core = ready.copy(p2pStatus = status))
                }
            }
        }
    }

    /** Relay durumu değişince (watcher olayı) p2pStatus metnini günceller. */
    private suspend fun refreshP2pStatus() {
        val status = withContext(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@withContext null
            runCatching { active.p2pStatus() }.getOrNull()
        }
        if (status != null) {
            _uiState.update { state ->
                val ready = state.core as? CoreStatus.Ready ?: return@update state
                state.copy(core = ready.copy(p2pStatus = status))
            }
        }
    }

    /** Aktif Rust cekirdeginin db_key'i ile yerel veriyi ChaCha20-Poly1305 ile sifreler. */
    private fun encryptLocalData(plaintext: ByteArray): ByteArray {
        val active = synchronized(nodeLock) { node }
            ?: throw IllegalStateException("Core hazır değil")
        return active.encryptLocalData(plaintext)
    }

    /** Aktif Rust cekirdeginin db_key'i ile sifreli yerel veriyi cozer. */
    private fun decryptLocalData(ciphertext: ByteArray): ByteArray {
        val active = synchronized(nodeLock) { node }
            ?: throw IllegalStateException("Core hazır değil")
        return active.decryptLocalData(ciphertext)
    }

    /** Sunucusuz gorunen adi gunceller; Rust cekirdegine ve sifreli yerel depoya yazar. */
    fun updateDisplayName(rawName: String) {
        val cleaned = rawName.trim().removePrefix("@").trim().take(24)
        val current = _uiState.value
        val relabeled = relabelContactChats(current.chats, current.peerNames, cleaned)
        _uiState.update { it.copy(displayName = cleaned, chats = relabeled) }
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching { active.setDisplayName(cleaned.ifEmpty { null }) }
        }
        persistCurrent()
    }

    private fun mergePeerName(
        existing: Map<String, String>,
        senderId: String,
        senderName: String?,
    ): Map<String, String> {
        val cleaned = senderName?.trim()?.removePrefix("@")?.trim()?.take(24)
        if (cleaned.isNullOrEmpty() || existing[senderId] == cleaned) return existing
        return existing + (senderId to cleaned)
    }

    private fun relabelContactChats(
        chats: List<Chat>,
        peerNames: Map<String, String>,
        ownDisplayName: String,
    ): List<Chat> {
        val ownId = currentSenderId()
        return chats.map { chat ->
            val accountId = chat.accountId
            if (chat.kind == ChatKind.CONTACT && accountId != null && peerNames.containsKey(accountId)) {
                chat.copy(
                    title = LocalChatStore.resolvePeerLabel(
                        accountId = accountId,
                        peerNames = peerNames,
                        ownAccountId = ownId,
                        ownDisplayName = ownDisplayName.ifBlank { null },
                    ),
                )
            } else {
                chat
            }
        }
    }

    fun setSecureScreenEnabled(enabled: Boolean) {
        if (_uiState.value.secureScreenEnabled == enabled) return
        settingsPrefs.edit().putBoolean(KEY_SECURE_SCREEN, enabled).apply()
        _uiState.update { it.copy(secureScreenEnabled = enabled) }
    }

    /** Faz 7.2: Yazıyor göstergesi ve canlı çevrimiçi durum paylaşımını açar/kapatır. */
    fun setPresenceEnabled(enabled: Boolean) {
        if (_uiState.value.presenceEnabled == enabled) return
        settingsPrefs.edit().putBoolean(KEY_PRESENCE_ENABLED, enabled).apply()
        if (!enabled) {
            stopOutboundTyping()
        }
        _uiState.update { it.copy(presenceEnabled = enabled) }
    }

    /** UpChord esinli arayuz tasarim stilini canli olarak degistirir. */
    fun setUiStyle(style: LucideUiStyle) {
        if (_uiState.value.uiStyle == style) return
        settingsPrefs.edit().putString(KEY_UI_STYLE, style.name).apply()
        _uiState.update { it.copy(uiStyle = style) }
    }

    /** Liquid Glass / Material 3 Expressive(+) vurgu rengini canli olarak degistirir. */
    fun setExpressiveAccent(accent: LucideExpressiveAccent) {
        if (_uiState.value.expressiveAccent == accent) return
        settingsPrefs.edit().putString(KEY_EXPRESSIVE_ACCENT, accent.name).apply()
        _uiState.update { it.copy(expressiveAccent = accent) }
    }

    /** Faz 7.3: Yerel P2P mesaj bildirimlerini açar/kapatır. */
    fun setNotificationsEnabled(enabled: Boolean) {
        if (_uiState.value.notificationsEnabled == enabled) return
        settingsPrefs.edit().putBoolean(KEY_NOTIFICATIONS_ENABLED, enabled).apply()
        _uiState.update { it.copy(notificationsEnabled = enabled) }
    }

    /** Faz 7.3: Bildirimlerde düz metin mesaj önizlemesini açar/kapatır (kilit ekranı her zaman gizli). */
    fun setNotificationPreviewEnabled(enabled: Boolean) {
        if (_uiState.value.notificationPreviewEnabled == enabled) return
        settingsPrefs.edit().putBoolean(KEY_NOTIFICATION_PREVIEW, enabled).apply()
        _uiState.update { it.copy(notificationPreviewEnabled = enabled) }
    }

    fun setAppInForeground(foreground: Boolean) {
        appInForeground = foreground
        if (!foreground) {
            if (_uiState.value.appLockEnabled) {
                _uiState.update { it.copy(appLocked = true) }
            }
            return
        }
        _uiState.value.activeChatId?.let { activeId ->
            MessageNotifier.cancelForChat(application, activeId)
            markChatRead(activeId)
            sendReadReceiptsForChat(activeId)
        }
        pendingNotificationChatId?.let { target ->
            if (_uiState.value.initialized) {
                pendingNotificationChatId = null
                openChatFromNotification(target)
            }
        }
    }

    /** Faz 9: Kalan PIN kaba kuvvet bekleme suresini milisaniye olarak dondurur. */
    fun pinLockoutRemainingMs(): Long = AppLockStore.getLockoutRemainingMs(application)

    /** Faz 9: 6 haneli gizlilik PIN'ini arka planda (PBKDF2) dogrular ve kilidi acar. */
    suspend fun unlockWithPinAsync(pin: String): PinVerifyResult {
        val result = withContext(Dispatchers.Default) {
            AppLockStore.verifyPinWithLockout(application, pin)
        }
        if (result.success) {
            _uiState.update { it.copy(appLocked = false) }
        }
        return result
    }

    /** Faz 8.1: 6 haneli gizlilik PIN'ini dogrular ve kilidi acar (gecis yardimcisi). */
    fun unlockWithPin(pin: String): Boolean {
        val ok = AppLockStore.verifyPin(application, pin)
        if (ok) {
            _uiState.update { it.copy(appLocked = false) }
        }
        return ok
    }

    /** Faz 8.1 / 9: 6 haneli gizlilik PIN'ini arka planda kaydeder ve kilit korumasini acar. */
    fun enableAppLock(pin: String) {
        if (pin.length != 6 || !pin.all { it.isDigit() }) return
        scope.launch {
            withContext(Dispatchers.Default) {
                AppLockStore.setPin(application, pin)
            }
            _uiState.update { it.copy(appLockEnabled = true, appLocked = false) }
        }
    }

    /** Faz 9: Mevcut PIN dogrulandiktan sonra gizlilik kilidini arka planda kaldirir. */
    suspend fun disableAppLockWithPin(currentPin: String): PinVerifyResult {
        val result = withContext(Dispatchers.Default) {
            val verified = AppLockStore.verifyPinWithLockout(application, currentPin)
            if (verified.success) {
                AppLockStore.clearPin(application)
            }
            verified
        }
        if (result.success) {
            _uiState.update { it.copy(appLockEnabled = false, appLocked = false) }
        }
        return result
    }

    /** Faz 8.1: Gizlilik PIN kilidini kaldirir (gecis yardimcisi). */
    fun disableAppLock() {
        AppLockStore.clearPin(application)
        _uiState.update { it.copy(appLockEnabled = false, appLocked = false) }
    }

    /** Faz 8.1: Sohbeti listenin ustune sabitler/kaldirir. */
    fun toggleChatPin(chatId: String) {
        _uiState.update { state ->
            state.copy(
                chats = state.chats.map { if (it.id == chatId) it.copy(pinned = !it.pinned) else it },
            )
        }
        persistCurrent()
    }

    /** Faz 8.1: Sohbet bildirimlerini sessize alir/acar. */
    fun toggleChatMute(chatId: String) {
        _uiState.update { state ->
            state.copy(
                chats = state.chats.map { if (it.id == chatId) it.copy(muted = !it.muted) else it },
            )
        }
        persistCurrent()
    }

    /** Faz 8.1: Sohbetin okunmamis sayacini sifirlar. */
    fun markChatRead(chatId: String) {
        val chat = _uiState.value.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.unreadCount == 0) return
        MessageNotifier.cancelForChat(application, chatId)
        _uiState.update { state ->
            state.copy(
                chats = state.chats.map { if (it.id == chatId) it.copy(unreadCount = 0) else it },
            )
        }
        persistCurrent()
    }

    private fun incrementUnread(chatId: String) {
        _uiState.update { state ->
            state.copy(
                chats = state.chats.map {
                    if (it.id == chatId) it.copy(unreadCount = it.unreadCount + 1) else it
                },
            )
        }
        persistCurrent()
    }

    /** Faz 8.1: Secili metin mesajini baska bir sohbete iletir. */
    fun forwardMessage(sourceMessageId: String, targetChatId: String) {
        val source = _uiState.value.messages.firstOrNull { it.id == sourceMessageId } ?: return
        val text = source.body.trim()
        if (text.isEmpty()) return
        sendMessage(targetChatId, "↪ $text", null)
    }

    /** Faz 8.2: Kisi Account ID'sini engeller; gelen DM/medya/yaziyor sinyalleri sessizce dusurulur. */
    fun blockPeer(accountId: String) {
        val key = accountId.trim().lowercase()
        if (key.isEmpty()) return
        _uiState.update { state ->
            state.copy(
                blockedPeers = state.blockedPeers + key,
                typingPeers = state.typingPeers - key,
            )
        }
        persistCurrent()
    }

    /** Faz 8.2: Engellenen kisinin engelini kaldirir. */
    fun unblockPeer(accountId: String) {
        val key = accountId.trim().lowercase()
        if (key.isEmpty()) return
        _uiState.update { state ->
            state.copy(blockedPeers = state.blockedPeers - key)
        }
        persistCurrent()
    }

    /** Faz 8.2: Bir sohbetteki tum yerel mesaj gecmisini temizler. */
    fun clearChatHistory(chatId: String) {
        val current = _uiState.value
        val (removed, remaining) = current.messages.partition { it.chatId == chatId }
        val refreshed = LocalChatStore.refreshChatPreviews(current.chats, remaining).map {
            if (it.id == chatId) it.copy(unreadCount = 0) else it
        }
        MessageNotifier.cancelForChat(application, chatId)
        _uiState.update { it.copy(messages = remaining, chats = refreshed) }
        persistCurrent()
        cleanupAttachmentFiles(removed, remaining)
    }

    /** Faz 8.2: Kayitli Mesajlar disindaki bir sohbeti ve yerel gecmisini siler. */
    fun deleteChat(chatId: String) {
        if (chatId == LocalChatStore.SAVED_CHAT_ID) return
        val current = _uiState.value
        val (removed, remainingMessages) = current.messages.partition { it.chatId == chatId }
        val remainingChats = current.chats.filterNot { it.id == chatId }
        MessageNotifier.cancelForChat(application, chatId)
        _uiState.update {
            it.copy(
                chats = remainingChats,
                messages = remainingMessages,
                activeChatId = if (it.activeChatId == chatId) null else it.activeChatId,
            )
        }
        persistCurrent()
        cleanupAttachmentFiles(removed, remainingMessages)
    }

    /** Faz 8.2: Mevcut sohbet/mesaj/engelli verisini db_key ile sifrelenmis .lucidebackup olarak disa aktarir. */
    fun exportEncryptedBackup(uri: Uri) {
        val current = _uiState.value
        val snapshot = LocalState(
            onboardingSeen = current.onboardingSeen,
            chats = current.chats,
            messages = current.messages,
            displayName = current.displayName.ifBlank { null },
            peerNames = current.peerNames,
            blockedPeers = current.blockedPeers,
        )
        scope.launch(Dispatchers.IO) {
            val msg = runCatching {
                val encrypted = store.exportEncryptedBackup(snapshot) { plain -> encryptLocalData(plain) }
                val out = application.contentResolver.openOutputStream(uri)
                    ?: error("Dosya yazılamadı")
                out.use { it.write(encrypted) }
                "Şifreli yedek kaydedildi (${snapshot.chats.size} sohbet, ${snapshot.messages.size} mesaj)"
            }.getOrElse { err ->
                "Yedekleme hatası: ${err.message ?: "bilinmeyen hata"}"
            }
            _uiState.update { it.copy(backupStatusMessage = msg) }
        }
    }

    /** Faz 8.2: .lucidebackup dosyasini ayni 12-kelime hesap anahtariyla cozer ve mevcut durumla birlestirir. */
    fun importEncryptedBackup(uri: Uri) {
        scope.launch(Dispatchers.IO) {
            val outcome = runCatching {
                val bytes = application.contentResolver.openInputStream(uri)?.use { it.readBytes() }
                    ?: error("Yedek dosyası okunamadı")
                val imported = store.importEncryptedBackup(bytes) { cipher -> decryptLocalData(cipher) }
                    ?: error("Yedek çözülemedi — dosya bozuk veya farklı bir 12-kelime hesaba ait")
                imported
            }
            val imported = outcome.getOrNull()
            if (imported == null) {
                val err = outcome.exceptionOrNull()?.message ?: "Yedek geri yüklenemedi"
                _uiState.update { it.copy(backupStatusMessage = err) }
                return@launch
            }
            var addedChats = 0
            var addedMessages = 0
            _uiState.update { current ->
                val existingChatIds = current.chats.map { it.id }.toSet()
                val newChats = imported.chats.filter { it.id !in existingChatIds }
                addedChats = newChats.size
                val ownAccountId = (current.core as? CoreStatus.Ready)?.accountId
                    ?: LocalChatStore.LOCAL_SENDER_ID
                val mergedChats = LocalChatStore.ensureSavedChat(current.chats + newChats, ownAccountId)
                val existingMsgIds = current.messages.map { it.id }.toSet()
                val newMsgs = imported.messages.filter { it.id !in existingMsgIds }
                addedMessages = newMsgs.size
                val mergedMsgs = (current.messages + newMsgs).sortedBy { it.timestampMs }
                val refreshed = LocalChatStore.refreshChatPreviews(mergedChats, mergedMsgs)
                current.copy(
                    chats = refreshed,
                    messages = mergedMsgs,
                    peerNames = current.peerNames + imported.peerNames,
                    blockedPeers = current.blockedPeers + imported.blockedPeers,
                    backupStatusMessage = "Yedek geri yüklendi (+$addedChats sohbet, +$addedMessages mesaj)",
                )
            }
            persistCurrent()
        }
    }

    fun openChatFromNotification(chatId: String) {
        val state = _uiState.value
        if (!state.initialized) {
            pendingNotificationChatId = chatId
            return
        }
        if (state.chats.none { it.id == chatId }) return
        _uiState.update { it.copy(settingsVisible = false, onboardingVisible = false) }
        openChat(chatId)
    }

    private fun maybeNotifyIncoming(chatId: String, title: String, preview: String) {
        val state = _uiState.value
        if (!state.notificationsEnabled) return
        if (state.chats.firstOrNull { it.id == chatId }?.muted == true) return
        if (appInForeground && state.activeChatId == chatId) return
        MessageNotifier.showIncomingMessage(
            context = application,
            chatId = chatId,
            title = title,
            preview = preview,
            showPreview = state.notificationPreviewEnabled,
        )
    }

    private fun handleRemoteTyping(senderId: String, active: Boolean) {
        val peerKey = senderId.lowercase()
        remoteTypingJobs.remove(peerKey)?.cancel()
        if (active) {
            _uiState.update {
                it.copy(
                    typingPeers = it.typingPeers + peerKey,
                    onlinePeers = it.onlinePeers + peerKey,
                )
            }
            remoteTypingJobs[peerKey] = scope.launch {
                delay(6_000L)
                remoteTypingJobs.remove(peerKey)
                _uiState.update { it.copy(typingPeers = it.typingPeers - peerKey) }
            }
        } else {
            _uiState.update { it.copy(typingPeers = it.typingPeers - peerKey) }
        }
    }

    /** Faz 7.2: 1-1 sohbet yazma kutusu değiştikçe kısıtlı (throttled) şifreli yazıyor sinyali yollar. */
    fun onComposerTextChanged(chatId: String, text: String) {
        if (!_uiState.value.presenceEnabled) return
        val chat = _uiState.value.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.kind != ChatKind.CONTACT) return
        val peerId = chat.accountId?.takeIf { it.isNotBlank() }?.lowercase() ?: return
        if (text.isBlank()) {
            stopOutboundTyping()
            return
        }
        val now = System.currentTimeMillis()
        if (outboundTypingPeer != peerId || now - lastTypingSentMs >= 3_500L) {
            outboundTypingPeer = peerId
            lastTypingSentMs = now
            scope.launch(Dispatchers.IO) {
                val active = synchronized(nodeLock) { node } ?: return@launch
                runCatching { active.sendTyping(peerId, true) }
            }
        }
        outboundTypingStopJob?.cancel()
        outboundTypingStopJob = scope.launch {
            delay(4_000L)
            stopOutboundTyping()
        }
    }

    private fun stopOutboundTyping() {
        outboundTypingStopJob?.cancel()
        outboundTypingStopJob = null
        val peerId = outboundTypingPeer ?: return
        outboundTypingPeer = null
        lastTypingSentMs = 0L
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching { active.sendTyping(peerId, false) }
        }
    }

    private fun probePresenceForChat(chatId: String) {
        if (!_uiState.value.presenceEnabled) return
        val chat = _uiState.value.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.kind != ChatKind.CONTACT) return
        val peerId = chat.accountId?.takeIf { it.isNotBlank() }?.lowercase() ?: return
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            val online = runCatching { active.probePeerPresence(peerId) }.getOrDefault(false)
            _uiState.update { state ->
                if (online) state.copy(onlinePeers = state.onlinePeers + peerId)
                else state.copy(onlinePeers = state.onlinePeers - peerId)
            }
        }
    }

    /** Tasima modunu degistirir: tercihi kaydedip core'u yeni modla yeniden baslatir. */
    fun setTransportMode(mode: TransportMode) {
        if (_uiState.value.transportMode == mode) return
        settingsPrefs.edit().putString(KEY_TRANSPORT_MODE, mode.name).apply()
        _uiState.update { it.copy(transportMode = mode) }
        scope.launch {
            val mnemonic = prepareIdentity()
            startCore(mnemonic, mode)
        }
    }

    fun retryCore() {
        if (_uiState.value.core is CoreStatus.Loading) return
        scope.launch {
            val mnemonic = prepareIdentity()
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
        scope.launch {
            val seed = withContext(Dispatchers.IO) {
                runCatching { keyStore.loadEncryptedSeed() }.getOrNull()
            }
            _uiState.update { it.copy(seedPhrase = seed) }
        }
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
        peerLookupJob?.cancel()
        _uiState.update {
            it.copy(
                createDialogVisible = true,
                createError = null,
                peerLookup = PeerLookupState.Idle,
            )
        }
    }

    fun dismissCreateDialog() {
        peerLookupJob?.cancel()
        _uiState.update {
            it.copy(
                createDialogVisible = false,
                createError = null,
                peerLookup = PeerLookupState.Idle,
            )
        }
    }

    /** Kisi ekleme ekraninda 64 hex Account ID veya `@kullaniciadi` girildiginde canli sorgular. */
    fun lookupPeerProfile(rawAccountId: String) {
        val trimmed = rawAccountId.trim()
        val ownId = (_uiState.value.core as? CoreStatus.Ready)?.accountId
        if (trimmed.startsWith("@")) {
            val handle = trimmed.removePrefix("@").lowercase()
            if (handle.length !in 3..24 || _uiState.value.serviceNodes.isEmpty()) {
                peerLookupJob?.cancel()
                if (_uiState.value.peerLookup != PeerLookupState.Idle) {
                    _uiState.update { it.copy(peerLookup = PeerLookupState.Idle) }
                }
                return
            }
            peerLookupJob?.cancel()
            _uiState.update { it.copy(peerLookup = PeerLookupState.Loading("@$handle")) }
            peerLookupJob = scope.launch {
                val outcome = withContext(Dispatchers.IO) {
                    runCatching {
                        val active = synchronized(nodeLock) { node }
                            ?: throw IllegalStateException("Core hazır değil")
                        active.resolveUsername(handle)
                    }
                }
                outcome.onSuccess { record ->
                    if (record != null && !record.ownerId.equals(ownId, ignoreCase = true)) {
                        _uiState.update { state ->
                            val updatedNames = state.peerNames + (record.ownerId to record.name)
                            state.copy(
                                peerNames = updatedNames,
                                peerLookup = PeerLookupState.Found(record.ownerId, "@${record.name}"),
                            )
                        }
                    } else {
                        _uiState.update { it.copy(peerLookup = PeerLookupState.Offline("@$handle")) }
                    }
                }.onFailure {
                    _uiState.update { it.copy(peerLookup = PeerLookupState.Offline("@$handle")) }
                }
            }
            return
        }
        val normalized = trimmed.lowercase()
        if (!ACCOUNT_ID_REGEX.matches(normalized) || normalized.equals(ownId, ignoreCase = true)) {
            peerLookupJob?.cancel()
            if (_uiState.value.peerLookup != PeerLookupState.Idle) {
                _uiState.update { it.copy(peerLookup = PeerLookupState.Idle) }
            }
            return
        }
        peerLookupJob?.cancel()
        _uiState.update { it.copy(peerLookup = PeerLookupState.Loading(normalized)) }
        peerLookupJob = scope.launch {
            val outcome = withContext(Dispatchers.IO) {
                runCatching {
                    val active = synchronized(nodeLock) { node }
                        ?: throw IllegalStateException("Core hazır değil")
                    active.lookupPeerName(normalized)
                }
            }
            outcome.onSuccess { remoteName ->
                val cleaned = remoteName?.trim()?.removePrefix("@")?.trim()?.take(24)?.ifEmpty { null }
                _uiState.update { state ->
                    val updatedNames = if (cleaned != null) {
                        state.peerNames + (normalized to cleaned)
                    } else {
                        state.peerNames
                    }
                    val resolved = if (cleaned != null) {
                        LocalChatStore.resolvePeerLabel(
                            accountId = normalized,
                            peerNames = updatedNames,
                            ownAccountId = ownId,
                            ownDisplayName = state.displayName.ifBlank { null },
                        )
                    } else {
                        null
                    }
                    state.copy(
                        peerNames = updatedNames,
                        peerLookup = PeerLookupState.Found(normalized, resolved),
                    )
                }
            }.onFailure {
                _uiState.update { state ->
                    state.copy(peerLookup = PeerLookupState.Offline(normalized))
                }
            }
        }
    }

    fun clearCreateError() {
        if (_uiState.value.createError != null) {
            _uiState.update { it.copy(createError = null) }
        }
    }

    fun createChat(kind: ChatKind, rawInput: String) {
        val current = _uiState.value
        val trimmed = rawInput.trim()
        if (kind == ChatKind.CONTACT && trimmed.startsWith("@")) {
            val found = current.peerLookup as? PeerLookupState.Found
            if (found != null && found.displayName?.equals(trimmed, ignoreCase = true) == true) {
                createChat(ChatKind.CONTACT, found.accountId)
                return
            }
            if (current.serviceNodes.isEmpty()) {
                _uiState.update { it.copy(createError = "@kullanıcıadı aramak için Ayarlar'dan bir Servis Düğümü ekleyin.") }
                return
            }
            scope.launch {
                val record = withContext(Dispatchers.IO) {
                    val active = synchronized(nodeLock) { node } ?: return@withContext null
                    runCatching { active.resolveUsername(trimmed) }.getOrNull()
                }
                if (record == null) {
                    _uiState.update { it.copy(createError = "$trimmed bulunamadı veya doğrulanamadı.") }
                } else {
                    _uiState.update { it.copy(peerNames = it.peerNames + (record.ownerId to record.name)) }
                    createChat(ChatKind.CONTACT, record.ownerId)
                }
            }
            return
        }
        val input = trimmed
        val validationError = validateNewChat(kind, input, current)
        if (validationError != null) {
            _uiState.update { it.copy(createError = validationError) }
            return
        }

        // Grup/Kanal (Faz 5.1): once gercek iroh-gossip topic'i olustur,
        // ardindan topicId + davet koduyla birlikte yerel sohbeti kaydet.
        if (kind == ChatKind.GROUP || kind == ChatKind.CHANNEL) {
            scope.launch {
                val invite = withContext(Dispatchers.IO) {
                    val active = synchronized(nodeLock) { node } ?: return@withContext null
                    runCatching { active.createTopic(input, kind == ChatKind.CHANNEL) }.getOrNull()
                }
                if (invite == null) {
                    _uiState.update { state ->
                        state.copy(
                            createError = "Topic oluşturulamadı. Ağ bağlantısını kontrol edip tekrar deneyin.",
                        )
                    }
                    return@launch
                }
                val chat = buildTopicChat(kind, input, invite)
                _uiState.update { state ->
                    state.copy(
                        chats = withSavedChatFirst(state, chat),
                        createDialogVisible = false,
                        createError = null,
                    )
                }
                persistCurrent()
            }
            return
        }

        val baseChat = buildChat(kind, input)
        val chat = if (kind == ChatKind.CONTACT && baseChat.accountId != null && current.peerNames.containsKey(baseChat.accountId)) {
            baseChat.copy(
                title = LocalChatStore.resolvePeerLabel(
                    accountId = baseChat.accountId,
                    peerNames = current.peerNames,
                    ownAccountId = currentSenderId(),
                    ownDisplayName = current.displayName.ifBlank { null },
                ),
            )
        } else {
            baseChat
        }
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
        val accountScope = currentAccountScope
        val snapshot = LocalState(
            onboardingSeen = _uiState.value.onboardingSeen,
            chats = updatedChats,
            messages = _uiState.value.messages,
            displayName = _uiState.value.displayName.ifBlank { null },
            peerNames = _uiState.value.peerNames,
            blockedPeers = _uiState.value.blockedPeers,
        )
        val saveOutcome = enqueuePersist(snapshot, accountScope)
        scope.launch {
            val savedOk = saveOutcome.await()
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
    }

    /** Faz 5.1: `lucide-topic://...` davet kodu ile Grup/Kanal'a katilir ve sohbeti acar. */
    fun joinByInvite(rawCode: String) {
        val code = rawCode.trim()
        if (code.isEmpty()) {
            _uiState.update { it.copy(createError = "Davet kodu boş olamaz.") }
            return
        }
        scope.launch {
            val active = synchronized(nodeLock) { node }
            if (active == null) {
                _uiState.update { it.copy(createError = "Core hazır değil. Tekrar deneyin.") }
                return@launch
            }
            val invite = withContext(Dispatchers.IO) {
                runCatching { active.parseTopicInvite(code) }.getOrNull()
            }
            if (invite == null) {
                _uiState.update { it.copy(createError = "Geçersiz davet kodu.") }
                return@launch
            }
            val joined = withContext(Dispatchers.IO) {
                runCatching {
                    active.joinTopic(
                        invite.topicId,
                        listOf(invite.ownerId),
                        invite.ownerId,
                        invite.isChannel,
                    )
                }.isSuccess
            }
            if (!joined) {
                _uiState.update { state ->
                    state.copy(createError = "Topic'e katılınamadı. Sahip çevrimdışı olabilir.")
                }
                return@launch
            }
            val current = _uiState.value
            val existing = current.chats.firstOrNull { it.topicId == invite.topicId }
            if (existing != null) {
                _uiState.update { state ->
                    state.copy(createDialogVisible = false, createError = null, activeChatId = existing.id)
                }
                return@launch
            }
            val kind = if (invite.isChannel) ChatKind.CHANNEL else ChatKind.GROUP
            val chat = buildTopicChat(kind, invite.name, invite)
            val updatedChats = withSavedChatFirst(current, chat)
            _uiState.update { state ->
                state.copy(
                    chats = updatedChats,
                    createDialogVisible = false,
                    createError = null,
                    activeChatId = chat.id,
                )
            }
            persistCurrent()
        }
    }

    /** Kayıtlı Grup/Kanal topic'lerine uygulama acilisinda yeniden katilir (idempotent). */
    private fun rejoinTopics(chats: List<Chat>) {
        val topics = chats.filter { it.topicId != null && it.ownerId != null }
        if (topics.isEmpty()) return
        scope.launch {
            withContext(Dispatchers.IO) {
                val active = synchronized(nodeLock) { node } ?: return@withContext
                topics.forEach { chat ->
                    runCatching {
                        active.joinTopic(
                            chat.topicId!!,
                            listOf(chat.ownerId!!),
                            chat.ownerId!!,
                            chat.kind == ChatKind.CHANNEL,
                        )
                    }
                }
            }
        }
    }

    /** Kayıtlı Mesajlar listenin basinda kalacak sekilde sohbeti ekler. */
    private fun withSavedChatFirst(current: AppUiState, chat: Chat): List<Chat> {
        val saved = current.chats.firstOrNull { it.kind == ChatKind.SAVED }
        val others = current.chats.filter { it.kind != ChatKind.SAVED }
        return listOfNotNull(saved, chat) + others
    }

    /** Faz 5.1: Rust topic kaydiyla yerel Grup/Kanal sohbetini kurar. */
    private fun buildTopicChat(kind: ChatKind, title: String, invite: TopicInvite): Chat =
        Chat(
            id = "${if (kind == ChatKind.GROUP) "group" else "channel"}:${UUID.randomUUID()}",
            title = title,
            kind = kind,
            createdAt = System.currentTimeMillis(),
            topicId = invite.topicId,
            inviteCode = invite.inviteCode,
            ownerId = invite.ownerId,
        )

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
        MessageNotifier.cancelForChat(application, chatId)
        markChatRead(chatId)
        purgeExpiredMessages()
        _uiState.update { it.copy(activeChatId = chatId, sendError = null) }
        sendReadReceiptsForChat(chatId)
        retryQueuedForChat(chatId)
        probePresenceForChat(chatId)
    }

    fun closeChat() {
        safetyNumberJob?.cancel()
        stopOutboundTyping()
        if (_uiState.value.activeChatId != null) {
            _uiState.update {
                it.copy(
                    activeChatId = null,
                    sendError = null,
                    safetyNumber = SafetyNumberState.Idle,
                    groupE2ee = GroupE2eeState.Idle,
                )
            }
        }
    }

    /** Faz 4.2: 1-1 sohbet esinin 60 haneli PQ-Hibrit SAS Guvenlik Numarasini getirir. */
    fun loadSafetyNumber(peerId: String) {
        val normalized = peerId.trim().lowercase()
        if (!ACCOUNT_ID_REGEX.matches(normalized)) return
        safetyNumberJob?.cancel()
        _uiState.update { it.copy(safetyNumber = SafetyNumberState.Loading(normalized)) }
        safetyNumberJob = scope.launch {
            val result = withContext(Dispatchers.IO) {
                val active = synchronized(nodeLock) { node }
                    ?: return@withContext Triple<String?, String?, String>(null, "Core hazır değil", "")
                val number = runCatching { active.safetyNumber(normalized) }
                val status = runCatching { active.e2eeStatus(normalized) }.getOrDefault("")
                if (number.isSuccess) {
                    Triple(number.getOrNull(), null, status)
                } else {
                    val rawErr = number.exceptionOrNull()?.message.orEmpty()
                    val friendly = if (rawErr.contains("timed out", ignoreCase = true) ||
                        rawErr.contains("unreachable", ignoreCase = true)
                    ) {
                        "Eş şu an çevrimdışı. Güvenlik numarası ilk çevrimiçi temasta otomatik oluşur."
                    } else {
                        rawErr.ifBlank { "Güvenlik numarası alınamadı." }
                    }
                    Triple(null, friendly, status)
                }
            }
            val (number, error, status) = result
            _uiState.update { state ->
                if (number != null) {
                    state.copy(
                        safetyNumber = SafetyNumberState.Ready(
                            peerId = normalized,
                            safetyNumber = number,
                            e2eeStatus = status,
                        ),
                    )
                } else {
                    state.copy(
                        safetyNumber = SafetyNumberState.Error(
                            peerId = normalized,
                            message = error ?: "Güvenlik numarası alınamadı.",
                            e2eeStatus = status,
                        ),
                    )
                }
            }
        }
    }

    fun clearSafetyNumber() {
        safetyNumberJob?.cancel()
        if (_uiState.value.safetyNumber != SafetyNumberState.Idle) {
            _uiState.update { it.copy(safetyNumber = SafetyNumberState.Idle) }
        }
    }

    /** Faz 5.2c: Grup Sender Keys E2EE durumunu getirir. */
    fun loadGroupE2ee(topicId: String) {
        val normalized = topicId.trim().lowercase()
        if (normalized.length != 64) return
        _uiState.update { it.copy(groupE2ee = GroupE2eeState.Loading(normalized)) }
        scope.launch {
            val outcome = withContext(Dispatchers.IO) {
                runCatching {
                    val active = synchronized(nodeLock) { node }
                        ?: throw IllegalStateException("Core hazır değil")
                    active.groupE2eeInfo(normalized)
                }
            }
            outcome.onSuccess { info ->
                _uiState.update {
                    it.copy(
                        groupE2ee = GroupE2eeState.Ready(
                            topicId = normalized,
                            keyId = info.keyId.toLong(),
                            peerKeysCount = info.peerKeysCount.toInt(),
                        ),
                    )
                }
            }.onFailure { err ->
                _uiState.update {
                    it.copy(
                        groupE2ee = GroupE2eeState.Error(
                            topicId = normalized,
                            message = err.message ?: "Grup E2EE bilgisi alınamadı.",
                        ),
                    )
                }
            }
        }
    }

    /** Faz 5.2c: Grup Sender Key'ini yeniler ve aktif üyelere 1-1 PQ-E2EE ile dağıtır. */
    fun rotateGroupKey(topicId: String) {
        val normalized = topicId.trim().lowercase()
        if (normalized.length != 64) return
        val current = _uiState.value.groupE2ee
        if (current is GroupE2eeState.Ready) {
            _uiState.update { it.copy(groupE2ee = current.copy(rotating = true, notice = null)) }
        } else {
            _uiState.update { it.copy(groupE2ee = GroupE2eeState.Loading(normalized)) }
        }
        scope.launch {
            val outcome = withContext(Dispatchers.IO) {
                runCatching {
                    val active = synchronized(nodeLock) { node }
                        ?: throw IllegalStateException("Core hazır değil")
                    val newKeyId = active.rotateGroupKey(normalized)
                    val info = active.groupE2eeInfo(normalized)
                    newKeyId to info
                }
            }
            outcome.onSuccess { (newKeyId, info) ->
                _uiState.update {
                    it.copy(
                        groupE2ee = GroupE2eeState.Ready(
                            topicId = normalized,
                            keyId = newKeyId.toLong(),
                            peerKeysCount = info.peerKeysCount.toInt(),
                            rotating = false,
                            notice = "Gönderici anahtarı yenilendi ve çevrimiçi üyelere PQ-E2EE ile dağıtıldı.",
                        ),
                    )
                }
            }.onFailure { err ->
                _uiState.update {
                    it.copy(
                        groupE2ee = GroupE2eeState.Error(
                            topicId = normalized,
                            message = err.message ?: "Anahtar yenilenemedi.",
                        ),
                    )
                }
            }
        }
    }

    fun clearGroupE2ee() {
        if (_uiState.value.groupE2ee != GroupE2eeState.Idle) {
            _uiState.update { it.copy(groupE2ee = GroupE2eeState.Idle) }
        }
    }

    /** Faz 6.2: Topluluk `lucide-node` servis dugumu ekler ve Rust katmanina aktarir. */
    fun addServiceNode(rawNodeId: String) {
        val normalized = rawNodeId.trim().lowercase()
        if (!ACCOUNT_ID_REGEX.matches(normalized)) {
            _uiState.update { it.copy(mailboxSyncMessage = "Geçersiz Servis Düğümü ID'si (64 hex olmalı).") }
            return
        }
        val updated = (_uiState.value.serviceNodes + normalized).distinct()
        settingsPrefs.edit().putString(KEY_SERVICE_NODES, updated.joinToString(",")).apply()
        _uiState.update { it.copy(serviceNodes = updated, mailboxSyncMessage = "Servis düğümü eklendi.") }
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching { active.setServiceNodes(updated) }
            runCatching { active.syncMailbox() }
        }
    }

    /** Faz 6.2: Kayitli bir servis dugumunu listeden kaldirir. */
    fun removeServiceNode(nodeId: String) {
        val updated = _uiState.value.serviceNodes.filterNot { it.equals(nodeId, ignoreCase = true) }
        settingsPrefs.edit().putString(KEY_SERVICE_NODES, updated.joinToString(",")).apply()
        _uiState.update { it.copy(serviceNodes = updated, mailboxSyncMessage = null) }
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching { active.setServiceNodes(updated) }
        }
    }

    /** Faz 6.2: Benzersiz `@kullaniciadi` kaydini BLAKE3 PoW + Ed25519 ile servis dugumlerine tescil eder. */
    fun registerUniqueUsername(rawName: String) {
        val cleaned = rawName.trim().removePrefix("@").lowercase()
        if (cleaned.length !in 3..24) {
            _uiState.update { it.copy(usernameMessage = "Kullanıcı adı 3–24 karakter olmalıdır.") }
            return
        }
        if (_uiState.value.serviceNodes.isEmpty()) {
            _uiState.update { it.copy(usernameMessage = "Önce aşağıdan en az bir lucide-node Servis Düğümü ekleyin.") }
            return
        }
        _uiState.update { it.copy(usernameBusy = true, usernameMessage = "PoW hesaplanıp tescil ediliyor…") }
        scope.launch {
            val outcome = withContext(Dispatchers.IO) {
                runCatching {
                    val active = synchronized(nodeLock) { node }
                        ?: throw IllegalStateException("Core hazır değil")
                    active.registerUsername(cleaned)
                }
            }
            outcome.onSuccess { record ->
                settingsPrefs.edit().putString(KEY_REGISTERED_USERNAME, record.name).apply()
                updateDisplayName(record.name)
                _uiState.update {
                    it.copy(
                        registeredUsername = record.name,
                        usernameBusy = false,
                        usernameMessage = "@${record.name} tescil edildi (PoW + Ed25519 · 1 yıl).",
                    )
                }
            }.onFailure { err ->
                _uiState.update {
                    it.copy(
                        usernameBusy = false,
                        usernameMessage = err.message ?: "Kullanıcı adı tescil edilemedi.",
                    )
                }
            }
        }
    }

    /** Faz 6.2: Cevrimdisi sifreli posta kutusundaki bekleyen mesajlari manuel ceker. */
    fun syncMailboxNow() {
        if (_uiState.value.serviceNodes.isEmpty()) {
            _uiState.update { it.copy(mailboxSyncMessage = "Önce en az bir lucide-node Servis Düğümü ekleyin.") }
            return
        }
        _uiState.update { it.copy(mailboxSyncMessage = "Posta kutusu kontrol ediliyor…") }
        scope.launch {
            val outcome = withContext(Dispatchers.IO) {
                runCatching {
                    val active = synchronized(nodeLock) { node }
                        ?: throw IllegalStateException("Core hazır değil")
                    active.syncMailbox()
                }
            }
            outcome.onSuccess { count ->
                val n = count.toInt()
                _uiState.update {
                    it.copy(
                        mailboxSyncMessage = if (n > 0) {
                            "$n çevrimdışı şifreli mesaj alındı."
                        } else {
                            "Bekleyen çevrimdışı mesaj yok."
                        },
                    )
                }
            }.onFailure { err ->
                _uiState.update {
                    it.copy(mailboxSyncMessage = err.message ?: "Posta kutusu senkronu başarısız.")
                }
            }
        }
    }

    fun clearSendError() {
        if (_uiState.value.sendError != null) {
            _uiState.update { it.copy(sendError = null) }
        }
    }

    fun sendMessage(chatId: String, rawBody: String, replyToId: String? = null) {
        val body = rawBody.trim()
        if (body.isEmpty()) return
        stopOutboundTyping()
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
        _uiState.update { it.copy(messages = messages, chats = chats, sendError = null) }
        persistCurrent()

        dispatchMessage(chat, message)
    }

    /** Faz 5.2b: Fotograf, dosya veya sesli notu yerel kaydedip `/lucide/blobs/1` ile gonderir. */
    fun sendAttachment(
        chatId: String,
        filePath: String,
        fileName: String,
        mime: String,
        sizeBytes: Long,
        durationMs: Int = 0,
        waveform: List<Int> = emptyList(),
        caption: String = "",
        replyToId: String? = null,
    ) {
        val current = _uiState.value
        val chat = current.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL) {
            _uiState.update {
                it.copy(sendError = "Medya ve sesli not aktarımı şu an 1-1 PQ-E2EE sohbetlerde desteklenir.")
            }
            return
        }
        val now = System.currentTimeMillis()
        val ttlSec = chat.ttlSec
        val validReplyToId = replyToId?.takeIf { targetId ->
            current.messages.any { it.id == targetId && it.chatId == chatId }
        }
        val message = LocalMessage(
            id = UUID.randomUUID().toString(),
            chatId = chatId,
            senderId = currentSenderId(),
            body = caption.trim(),
            timestampMs = now,
            replyToId = validReplyToId,
            ttlSec = ttlSec,
            expiresAtMs = if (ttlSec > 0) now + ttlSec * 1000L else null,
            status = if (chat.kind == ChatKind.SAVED) MessageStatus.LOCAL_SAVED else MessageStatus.QUEUED,
            attachmentPath = filePath,
            attachmentName = fileName,
            attachmentMime = mime,
            attachmentSize = sizeBytes,
            voiceDurationMs = durationMs,
            voiceWaveform = waveform,
        )
        val messages = current.messages + message
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats, sendError = null) }
        persistCurrent()
        dispatchMessage(chat, message)
    }

    /** Kuyrukta bekleyen tek bir giden mesaji yeniden gondermeyi dener. */
    fun retryMessage(messageId: String) {
        val current = _uiState.value
        val message = current.messages.firstOrNull { it.id == messageId } ?: return
        if (message.status != MessageStatus.QUEUED) return
        val chat = current.chats.firstOrNull { it.id == message.chatId } ?: return
        if (current.activeChatId == chat.id) {
            _uiState.update { it.copy(sendError = null) }
        }
        dispatchMessage(chat, message)
    }

    /** Belirli bir sohbette QUEUED durumda bekleyen tum mesajlari yeniden dener. */
    fun retryQueuedForChat(chatId: String) {
        val current = _uiState.value
        val chat = current.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.kind == ChatKind.SAVED) return
        val ownId = currentSenderId()
        val queued = current.messages
            .filter { it.chatId == chatId && it.senderId == ownId && it.status == MessageStatus.QUEUED }
            .sortedBy { it.timestampMs }
        if (queued.isEmpty()) return
        if (current.activeChatId == chatId) {
            _uiState.update { it.copy(sendError = null) }
        }
        queued.forEach { message -> dispatchMessage(chat, message) }
    }

    /** Kisi veya Grup/Kanal mesajini Rust P2P katmani uzerinden gonderir ve hata tanisini yansitir. */
    private fun dispatchMessage(chat: Chat, message: LocalMessage) {
        if (chat.kind == ChatKind.SAVED) return
        if (!inFlightMessageIds.add(message.id)) return

        val remoteReplyTo = message.replyToId?.let { localToRemoteMsgIds[it] }
        scope.launch {
            try {
                when (chat.kind) {
                    ChatKind.CONTACT -> {
                        val peerId = chat.accountId ?: return@launch
                        val outcome = withContext(Dispatchers.IO) {
                            runCatching {
                                val active = synchronized(nodeLock) { node }
                                    ?: throw IllegalStateException("Core hazır değil")
                                if (message.attachmentPath != null) {
                                    active.sendBlob(
                                        peerId = peerId,
                                        filePath = message.attachmentPath,
                                        fileName = message.attachmentName ?: "dosya.bin",
                                        mime = message.attachmentMime ?: "application/octet-stream",
                                        durationMs = message.voiceDurationMs.toUInt(),
                                        waveform = message.voiceWaveform.map { it.coerceIn(0, 100).toByte() }.toByteArray(),
                                        caption = message.body,
                                        replyTo = remoteReplyTo,
                                        ttlSec = message.ttlSec.toUInt(),
                                    )
                                } else {
                                    active.sendText(peerId, message.body, remoteReplyTo, message.ttlSec.toUInt())
                                }
                            }
                        }
                        outcome.onSuccess { remoteId ->
                            remoteMsgIds[remoteId] = message.id
                            localToRemoteMsgIds[message.id] = remoteId
                            markMessageDelivered(message.id, remoteId)
                            if (_uiState.value.activeChatId == chat.id) {
                                _uiState.update { it.copy(sendError = null) }
                            }
                        }.onFailure { error ->
                            if (_uiState.value.activeChatId == chat.id) {
                                _uiState.update { it.copy(sendError = formatSendError(error)) }
                            }
                        }
                    }
                    ChatKind.GROUP, ChatKind.CHANNEL -> {
                        val topicId = chat.topicId
                        if (topicId == null) {
                            if (_uiState.value.activeChatId == chat.id) {
                                _uiState.update {
                                    it.copy(
                                        sendError = "Bu sohbet eski sürümde oluşturulmuş (topic yok). Yeni grup/kanal oluşturun.",
                                    )
                                }
                            }
                            return@launch
                        }
                        val outcome = withContext(Dispatchers.IO) {
                            runCatching {
                                val active = synchronized(nodeLock) { node }
                                    ?: throw IllegalStateException("Core hazır değil")
                                active.sendTopicText(topicId, message.body, remoteReplyTo, message.ttlSec.toUInt())
                            }
                        }
                        outcome.onSuccess { remoteId ->
                            remoteMsgIds[remoteId] = message.id
                            localToRemoteMsgIds[message.id] = remoteId
                            markMessageDelivered(message.id, remoteId)
                            if (_uiState.value.activeChatId == chat.id) {
                                _uiState.update { it.copy(sendError = null) }
                            }
                        }.onFailure { error ->
                            if (_uiState.value.activeChatId == chat.id) {
                                _uiState.update { it.copy(sendError = formatSendError(error)) }
                            }
                        }
                    }
                    ChatKind.SAVED -> Unit
                }
            } finally {
                inFlightMessageIds.remove(message.id)
            }
        }
    }

    private fun formatSendError(error: Throwable): String {
        val raw = (error.message ?: error.javaClass.simpleName)
            .replace('\n', ' ')
            .trim()
        return when {
            raw.contains("timed out", ignoreCase = true) ->
                "İletim zaman aşımına uğradı — karşı cihaz çevrimdışı veya uygulama kapalı olabilir."
            raw.contains("only the channel owner", ignoreCase = true) ->
                "Yalnızca kanal sahibi yayın yapabilir."
            raw.length > 140 -> raw.take(140) + "…"
            else -> raw
        }
    }

    /** DeliveryAck sonrasi mesaji DELIVERED (tek tik) durumuna gecirir; READ'i geri almaz. */
    private fun markMessageDelivered(messageId: String, remoteId: String? = null) {
        val current = _uiState.value
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        if (target.status == MessageStatus.READ || (target.status == MessageStatus.DELIVERED && (remoteId == null || target.remoteMsgId == remoteId))) {
            return
        }
        val messages = current.messages.map { message ->
            if (message.id == messageId) {
                message.copy(
                    status = if (message.status == MessageStatus.READ) MessageStatus.READ else MessageStatus.DELIVERED,
                    remoteMsgId = remoteId ?: message.remoteMsgId,
                )
            } else {
                message
            }
        }
        _uiState.update { it.copy(messages = messages) }
        persistCurrent()
    }

    /** Alicidan gercek ReadReceipt gelince giden mesaji READ (cift tik) yapar. */
    private fun markMessageRead(remoteMsgId: String) {
        val current = _uiState.value
        val localId = remoteMsgIds[remoteMsgId]
        val target = current.messages.firstOrNull {
            (localId != null && it.id == localId) || it.remoteMsgId == remoteMsgId
        } ?: return
        if (target.status == MessageStatus.READ) return
        val messages = current.messages.map { message ->
            if (message.id == target.id) message.copy(status = MessageStatus.READ) else message
        }
        _uiState.update { it.copy(messages = messages) }
        persistCurrent()
    }

    /** Kisi sohbeti acildiginda karsidan gelen okunmamis mesajlar icin ReadReceipt yollar. */
    private fun sendReadReceiptsForChat(chatId: String) {
        val current = _uiState.value
        val chat = current.chats.firstOrNull { it.id == chatId } ?: return
        if (chat.kind != ChatKind.CONTACT) return
        val peerId = chat.accountId ?: return
        val ownId = currentSenderId()
        current.messages
            .filter { it.chatId == chatId && it.senderId != ownId && it.remoteMsgId != null }
            .forEach { message ->
                sendReadReceiptAsync(peerId, message.remoteMsgId!!)
            }
    }

    private fun sendReadReceiptAsync(peerId: String, remoteMsgId: String) {
        if (!sentReadReceipts.add(remoteMsgId)) return
        scope.launch(Dispatchers.IO) {
            val ok = runCatching {
                val active = synchronized(nodeLock) { node } ?: return@runCatching false
                active.sendReadReceipt(peerId, remoteMsgId)
                true
            }.getOrDefault(false)
            if (!ok) {
                sentReadReceipts.remove(remoteMsgId)
            }
        }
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

    private fun resolveWireTarget(chat: Chat?, message: LocalMessage): Triple<String, Boolean, String>? {
        if (chat == null) return null
        val remoteMsgId = message.remoteMsgId ?: localToRemoteMsgIds[message.id] ?: return null
        return when (chat.kind) {
            ChatKind.CONTACT -> {
                val peerId = chat.accountId?.takeIf { it.isNotBlank() } ?: return null
                Triple(peerId, false, remoteMsgId)
            }
            ChatKind.GROUP -> {
                val topicId = chat.topicId?.takeIf { it.isNotBlank() } ?: return null
                Triple(topicId, true, remoteMsgId)
            }
            else -> null
        }
    }

    private fun findTargetMessageIndex(
        state: AppUiState,
        topicId: String?,
        targetRemoteMsgId: String,
    ): Int {
        val mappedLocalId = remoteMsgIds[targetRemoteMsgId]
        val topicChatId = topicId?.let { tid ->
            state.chats.firstOrNull { it.topicId.equals(tid, ignoreCase = true) }?.id
        }
        return state.messages.indexOfFirst { msg ->
            val idMatches = (mappedLocalId != null && msg.id == mappedLocalId) ||
                msg.remoteMsgId.equals(targetRemoteMsgId, ignoreCase = true) ||
                msg.id.equals(targetRemoteMsgId, ignoreCase = true)
            idMatches && (topicChatId == null || msg.chatId == topicChatId)
        }
    }

    private fun applyRemoteReaction(
        topicId: String?,
        senderId: String,
        targetRemoteMsgId: String,
        emoji: String,
        remove: Boolean,
    ) {
        val cleanEmoji = emoji.trim()
        if (cleanEmoji.isEmpty()) return
        val current = _uiState.value
        val index = findTargetMessageIndex(current, topicId, targetRemoteMsgId)
        if (index < 0) return
        val target = current.messages[index]
        val existing = target.reactions[cleanEmoji].orEmpty()
        val updatedSenders = if (remove) {
            existing - senderId
        } else if (senderId in existing) {
            existing
        } else {
            existing + senderId
        }
        val updatedReactions = LinkedHashMap<String, List<String>>()
        target.reactions.forEach { (key, senders) ->
            if (key == cleanEmoji) {
                if (updatedSenders.isNotEmpty()) updatedReactions[key] = updatedSenders
            } else {
                updatedReactions[key] = senders
            }
        }
        if (cleanEmoji !in target.reactions && updatedSenders.isNotEmpty()) {
            updatedReactions[cleanEmoji] = updatedSenders
        }
        val messages = current.messages.toMutableList()
        messages[index] = target.copy(reactions = updatedReactions)
        _uiState.update { it.copy(messages = messages) }
        persistCurrent()
    }

    private fun applyRemoteEdit(
        topicId: String?,
        senderId: String,
        targetRemoteMsgId: String,
        newBody: String,
        editedAtMs: Long,
    ) {
        val cleaned = newBody.trim()
        if (cleaned.isEmpty()) return
        val current = _uiState.value
        val index = findTargetMessageIndex(current, topicId, targetRemoteMsgId)
        if (index < 0) return
        val target = current.messages[index]
        // Güvenlik kuralı: yalnızca mesajın gerçek Ed25519 göndericisi içeriği düzenleyebilir.
        if (!target.senderId.equals(senderId, ignoreCase = true)) return
        val messages = current.messages.toMutableList()
        messages[index] = target.copy(
            body = cleaned,
            editedAtMs = editedAtMs.takeIf { it > 0L } ?: System.currentTimeMillis(),
        )
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()
    }

    private fun applyRemoteDelete(
        topicId: String?,
        senderId: String,
        targetRemoteMsgId: String,
    ) {
        val current = _uiState.value
        val index = findTargetMessageIndex(current, topicId, targetRemoteMsgId)
        if (index < 0) return
        val target = current.messages[index]
        // Güvenlik kuralı: yalnızca mesajın gerçek Ed25519 göndericisi herkesten silebilir.
        if (!target.senderId.equals(senderId, ignoreCase = true)) return
        val messages = current.messages.filterNot { it.id == target.id }
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()
        cleanupAttachmentFiles(listOf(target), messages)
    }

    fun toggleReaction(messageId: String, rawEmoji: String) {
        val emoji = rawEmoji.trim()
        if (emoji.isEmpty()) return
        val current = _uiState.value
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        val senderId = currentSenderId()
        val existing = target.reactions[emoji].orEmpty()
        val removed = senderId in existing
        val updatedSenders = if (removed) existing - senderId else existing + senderId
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

        val chat = current.chats.firstOrNull { it.id == target.chatId }
        val wire = resolveWireTarget(chat, target) ?: return
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching {
                active.sendReaction(wire.first, wire.second, wire.third, emoji, removed)
            }
        }
    }

    fun editMessage(messageId: String, rawBody: String) {
        val newBody = rawBody.trim()
        if (newBody.isEmpty()) return
        val current = _uiState.value
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        val ownId = currentSenderId()
        if (target.senderId != ownId || target.attachmentPath != null) return
        if (target.body == newBody) return
        val editedAt = System.currentTimeMillis()
        val messages = current.messages.map { message ->
            if (message.id == messageId) message.copy(body = newBody, editedAtMs = editedAt) else message
        }
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()

        val chat = current.chats.firstOrNull { it.id == target.chatId }
        val wire = resolveWireTarget(chat, target) ?: return
        scope.launch(Dispatchers.IO) {
            val active = synchronized(nodeLock) { node } ?: return@launch
            runCatching {
                active.editMessage(wire.first, wire.second, wire.third, newBody)
            }
        }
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
        val target = current.messages.firstOrNull { it.id == messageId } ?: return
        val chat = current.chats.firstOrNull { it.id == target.chatId }
        val ownId = currentSenderId()
        val wire = if (target.senderId == ownId) resolveWireTarget(chat, target) else null
        val messages = current.messages.filterNot { it.id == messageId }
        val chats = LocalChatStore.refreshChatPreviews(current.chats, messages)
        _uiState.update { it.copy(messages = messages, chats = chats) }
        persistCurrent()
        cleanupAttachmentFiles(listOf(target), messages)

        if (wire != null) {
            scope.launch(Dispatchers.IO) {
                val active = synchronized(nodeLock) { node } ?: return@launch
                runCatching {
                    active.deleteMessageForEveryone(wire.first, wire.second, wire.third)
                }
            }
        }
    }

    fun purgeExpiredMessages() {
        val current = _uiState.value
        val now = System.currentTimeMillis()
        val (expired, cleaned) = current.messages.partition { it.isExpired(now) }
        if (expired.isEmpty()) return
        val chats = LocalChatStore.refreshChatPreviews(current.chats, cleaned)
        _uiState.update { it.copy(messages = cleaned, chats = chats) }
        persistCurrent()
        cleanupAttachmentFiles(expired, cleaned)
    }

    /** Silinen veya suresi dolan mesajlara ait `filesDir/media/` dosyalarini guvenlice temizler. */
    private fun cleanupAttachmentFiles(removed: List<LocalMessage>, remaining: List<LocalMessage>) {
        if (removed.isEmpty()) return
        val pathsToConsider = removed.mapNotNull { it.attachmentPath?.takeIf(String::isNotBlank) }.toSet()
        if (pathsToConsider.isEmpty()) return
        val stillReferenced = remaining.mapNotNull { it.attachmentPath?.takeIf(String::isNotBlank) }.toSet()
        val candidates = pathsToConsider - stillReferenced
        if (candidates.isEmpty()) return
        scope.launch(Dispatchers.IO) {
            val mediaRoot = runCatching { File(application.filesDir, "media").canonicalFile }.getOrNull()
                ?: return@launch
            val mediaPrefix = mediaRoot.path + File.separator
            candidates.forEach { rawPath ->
                runCatching {
                    val file = File(rawPath).canonicalFile
                    if (file.path.startsWith(mediaPrefix) && file.isFile) {
                        file.delete()
                    }
                }
            }
        }
    }

    /** 24 saatten eski sifreli `/lucide/blobs/1` onbellek dosyalarini temizler. */
    private fun pruneStaleBlobs() {
        scope.launch(Dispatchers.IO) {
            val blobsDir = File(application.filesDir, "blobs")
            if (!blobsDir.isDirectory) return@launch
            val cutoff = System.currentTimeMillis() - BLOB_CACHE_TTL_MS
            runCatching {
                blobsDir.listFiles()?.forEach { file ->
                    if (file.isFile && file.lastModified() < cutoff) {
                        file.delete()
                    }
                }
            }
        }
    }

    private fun currentSenderId(): String =
        (_uiState.value.core as? CoreStatus.Ready)?.accountId ?: LocalChatStore.LOCAL_SENDER_ID

    /** Sifreli durum yazimlarini tek is parcaciginda FIFO sirasina sokar (eski snapshot yeniyi ezemez). */
    private fun enqueuePersist(snapshot: LocalState, accountScope: String?): CompletableDeferred<Boolean> {
        val outcome = CompletableDeferred<Boolean>()
        if (closed || persistExecutor.isShutdown) {
            outcome.complete(false)
            return outcome
        }
        val submitted = runCatching {
            persistExecutor.execute {
                val ok = runCatching {
                    store.save(snapshot, { plaintext -> encryptLocalData(plaintext) }, accountScope)
                }.isSuccess
                outcome.complete(ok)
            }
        }.isSuccess
        if (!submitted) {
            outcome.complete(false)
        }
        return outcome
    }

    /** Mesaj islemlerinde arka planda sirali kalici yazma: UI thread bloklanmadan sifreli dosyaya islenir. */
    private fun persistCurrent() {
        val current = _uiState.value
        val accountScope = currentAccountScope
        val snapshot = LocalState(
            onboardingSeen = current.onboardingSeen,
            chats = current.chats,
            messages = current.messages,
            displayName = current.displayName.ifBlank { null },
            peerNames = current.peerNames,
            blockedPeers = current.blockedPeers,
        )
        enqueuePersist(snapshot, accountScope)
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
        persistExecutor.shutdown()
        runCatching { persistExecutor.awaitTermination(250, TimeUnit.MILLISECONDS) }
        P2PForegroundService.setNetworkChangeListener(null)
        closeNode()
        runCatching { P2PForegroundService.stop(application) }
        scope.cancel()
        super.onCleared()
    }

    companion object {
        private const val SETTINGS_PREFS = "lucide_prefs"
        private const val KEY_SECURE_SCREEN = "secure_screen_enabled"
        private const val KEY_PRESENCE_ENABLED = "presence_enabled"
        private const val KEY_UI_STYLE = "ui_style"
        private const val KEY_EXPRESSIVE_ACCENT = "expressive_accent"
        private const val KEY_NOTIFICATIONS_ENABLED = "notifications_enabled"
        private const val KEY_NOTIFICATION_PREVIEW = "notification_preview_enabled"
        private const val KEY_TRANSPORT_MODE = "transport_mode"
        private const val KEY_SERVICE_NODES = "service_nodes"
        private const val KEY_REGISTERED_USERNAME = "registered_username"
        private const val BLOB_CACHE_TTL_MS = 24L * 60L * 60L * 1000L
        private val ACCOUNT_ID_REGEX = Regex("^[0-9a-fA-F]{64}$")
    }
}
