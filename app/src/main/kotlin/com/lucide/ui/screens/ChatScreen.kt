package com.lucide.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.data.Chat
import com.lucide.data.ChatKind
import com.lucide.data.LocalChatStore
import com.lucide.data.LocalMessage
import com.lucide.data.MessageStatus
import com.lucide.ui.components.FileAttachmentRow
import com.lucide.ui.components.ImageAttachmentCard
import com.lucide.ui.components.QrCodeDialog
import com.lucide.ui.components.VoiceNotePlayerRow
import com.lucide.ui.components.VoiceNoteRecorderBar
import com.lucide.ui.components.copyUriToMediaCache
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideAvatar
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideBouncyClick
import com.lucide.ui.theme.lucideGlassSurface
import com.lucide.ui.theme.lucideInteractiveScale
import com.lucide.viewmodel.GroupE2eeState
import com.lucide.viewmodel.SafetyNumberState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private val QuickReactions = listOf("👍", "❤️", "😂", "😮", "😢", "🔥")
private val SenderColors = listOf(
    Color(0xFF31F196),
    Color(0xFF5BC0FF),
    Color(0xFFFFB84D),
    Color(0xFFE07BFF),
    Color(0xFFFF7A90),
    Color(0xFF7BE8D8),
)

/**
 * Faz 2.2 gercek sohbet ekrani: kalici mesajlar, yanit, sabitlenmis mesaj bandi,
 * emoji tepkileri, TTL secici ve mesaj aksiyon menusu. Sahte mesaj gostermez.
 */
@Composable
fun ChatScreen(
    chat: Chat,
    messages: List<LocalMessage>,
    ownSenderId: String,
    senderLabels: Map<String, String> = emptyMap(),
    sendError: String? = null,
    onDismissSendError: () -> Unit = {},
    onRetryMessage: (String) -> Unit = {},
    onRetryQueued: () -> Unit = {},
    onBack: () -> Unit,
    onSend: (String, String?) -> Unit,
    onSendAttachment: (
        filePath: String,
        fileName: String,
        mime: String,
        sizeBytes: Long,
        durationMs: Int,
        waveform: List<Int>,
        caption: String,
        replyToId: String?,
    ) -> Unit = { _, _, _, _, _, _, _, _ -> },
    onTogglePin: (String) -> Unit,
    onToggleReaction: (String, String) -> Unit,
    onEdit: (String, String) -> Unit = { _, _ -> },
    onSetTtl: (Int) -> Unit,
    onDelete: (String) -> Unit,
    onPurgeExpired: () -> Unit,
    safetyNumberState: SafetyNumberState = SafetyNumberState.Idle,
    onOpenSafetyNumber: (String) -> Unit = {},
    onDismissSafetyNumber: () -> Unit = {},
    groupE2eeState: GroupE2eeState = GroupE2eeState.Idle,
    onOpenGroupE2ee: (String) -> Unit = {},
    onRotateGroupKey: (String) -> Unit = {},
    onDismissGroupE2ee: () -> Unit = {},
    peerOnline: Boolean = false,
    peerLastSeenMs: Long? = null,
    peerTyping: Boolean = false,
    onTypingChanged: (String) -> Unit = {},
    forwardTargets: List<Chat> = emptyList(),
    onForwardMessage: (String, String) -> Unit = { _, _ -> },
) {
    BackHandler(onBack = onBack)
    val context = LocalContext.current
    val sorted = remember(messages) { messages.sortedBy { it.timestampMs } }
    val byId = remember(messages) { messages.associateBy { it.id } }
    val pinned = remember(sorted) { sorted.lastOrNull { it.pinned } }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    var input by remember(chat.id) { mutableStateOf("") }
    var replyTarget by remember(chat.id) { mutableStateOf<LocalMessage?>(null) }
    var editTarget by remember(chat.id) { mutableStateOf<LocalMessage?>(null) }
    var actionTarget by remember(chat.id) { mutableStateOf<LocalMessage?>(null) }
    var forwardTarget by remember(chat.id) { mutableStateOf<LocalMessage?>(null) }
    var searchOpen by remember(chat.id) { mutableStateOf(false) }
    var searchQuery by remember(chat.id) { mutableStateOf("") }
    var searchMatchCursor by remember(chat.id, searchQuery) { mutableStateOf(0) }
    var ttlMenuOpen by remember(chat.id) { mutableStateOf(false) }
    var inviteQrVisible by remember(chat.id) { mutableStateOf(false) }
    var voiceRecording by remember(chat.id) { mutableStateOf(false) }
    val mediaDir = remember(context) { File(context.filesDir, "media") }
    val canAttachMedia = chat.kind == ChatKind.CONTACT || chat.kind == ChatKind.SAVED

    val filePickerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val picked = withContext(Dispatchers.IO) {
                copyUriToMediaCache(context, uri, mediaDir)
            }
            if (picked == null) {
                Toast.makeText(context, "Dosya okunamadı veya 16 MB sınırını aşıyor", Toast.LENGTH_SHORT).show()
            } else {
                val replyToId = replyTarget?.id
                onSendAttachment(
                    picked.filePath,
                    picked.fileName,
                    picked.mime,
                    picked.sizeBytes,
                    0,
                    emptyList(),
                    input.trim(),
                    replyToId,
                )
                input = ""
                replyTarget = null
            }
        }
    }

    val micPermissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) {
            voiceRecording = true
        } else {
            Toast.makeText(context, "Sesli not için mikrofon izni gerekli", Toast.LENGTH_SHORT).show()
        }
    }

    // Suresi dolan mesajlari sohbet acikken de otomatik temizle (ViewModel yalniz degisince yazar).
    LaunchedEffect(chat.id) {
        while (true) {
            onPurgeExpired()
            delay(1000L)
        }
    }

    val searchMatchIndices = remember(sorted, searchOpen, searchQuery) {
        val q = searchQuery.trim()
        if (!searchOpen || q.isEmpty()) {
            emptyList()
        } else {
            sorted.mapIndexedNotNull { idx, msg ->
                val matchesBody = msg.body.contains(q, ignoreCase = true)
                val matchesFile = msg.attachmentName?.contains(q, ignoreCase = true) == true
                if (matchesBody || matchesFile) idx else null
            }.reversed()
        }
    }
    val activeMatchIndex = searchMatchIndices.getOrNull(searchMatchCursor)
    val activeMatchMessageId = activeMatchIndex?.let { sorted.getOrNull(it)?.id }

    LaunchedEffect(activeMatchIndex) {
        if (activeMatchIndex != null) {
            listState.animateScrollToItem(activeMatchIndex)
        }
    }

    val lastMessageId = sorted.lastOrNull()?.id
    LaunchedEffect(chat.id, lastMessageId) {
        if (sorted.isNotEmpty() && !searchOpen) {
            listState.animateScrollToItem(sorted.lastIndex)
        }
    }

    val tokens = LocalLucideTokens.current
    Box(
        modifier = Modifier
            .fillMaxSize()
            .lucideAmbientBackdrop(tokens),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(
                        horizontal = if (tokens.isClassic) 0.dp else 10.dp,
                        vertical = if (tokens.isClassic) 0.dp else 6.dp,
                    )
                    .then(
                        if (tokens.isClassic) Modifier
                        else Modifier.lucideGlassSurface(
                            shape = RoundedCornerShape(tokens.pillRadius),
                            tokens = tokens,
                            elevated = true,
                        ),
                    )
                    .padding(start = 4.dp, end = 10.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onBack) {
                    Icon(
                        imageVector = LucideIcons.ArrowLeft,
                        contentDescription = "Geri",
                        tint = tokens.textPrimary,
                    )
                }
                LucideAvatar(
                    name = chat.title,
                    seed = chat.accountId ?: chat.topicId ?: chat.id,
                    size = 38.dp,
                    iconOverlay = if (chat.kind == ChatKind.SAVED) LucideIcons.Bookmark else null,
                    onlineDot = chat.kind == ChatKind.CONTACT && peerOnline,
                )
                Spacer(Modifier.width(10.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = chat.title,
                        color = tokens.textPrimary,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (chat.kind == ChatKind.CONTACT && (peerTyping || peerOnline || peerLastSeenMs != null)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (peerOnline && !peerTyping) {
                                Box(
                                    modifier = Modifier
                                        .size(6.dp)
                                        .clip(CircleShape)
                                        .background(tokens.accent),
                                )
                                Spacer(Modifier.width(5.dp))
                            }
                            Text(
                                text = when {
                                    peerTyping -> "yazıyor…"
                                    peerOnline -> "çevrimiçi"
                                    else -> "son görülme ${formatMessageTime(peerLastSeenMs!!)}"
                                },
                                color = if (peerTyping || peerOnline) tokens.accent else tokens.textSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    } else {
                        Text(
                            text = chatKindLabel(chat.kind),
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                // Faz 7.3: Sohbet ici mesaj arama butonu.
                IconButton(
                    onClick = {
                        searchOpen = !searchOpen
                        if (!searchOpen) searchQuery = ""
                    },
                ) {
                    Icon(
                        imageVector = LucideIcons.Search,
                        contentDescription = "Sohbette Ara",
                        tint = if (searchOpen) tokens.accent else tokens.textSecondary,
                        modifier = Modifier.size(19.dp),
                    )
                }
                // Faz 4.2: 1-1 kisilerde PQ-Hibrit E2EE Guvenlik Numarasi dogrulama butonu.
                if (chat.kind == ChatKind.CONTACT && chat.accountId != null) {
                    IconButton(onClick = { onOpenSafetyNumber(chat.accountId) }) {
                        Icon(
                            imageVector = LucideIcons.Lock,
                            contentDescription = "Güvenlik Numarası",
                            tint = tokens.accent,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
                // Faz 5.2c: Gruplarda Sender Keys E2EE durumu ve anahtar yenileme butonu.
                if (chat.kind == ChatKind.GROUP && chat.topicId != null) {
                    IconButton(onClick = { onOpenGroupE2ee(chat.topicId) }) {
                        Icon(
                            imageVector = LucideIcons.Lock,
                            contentDescription = "Grup E2EE (Sender Keys)",
                            tint = tokens.accent,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
                // Faz 5.1 + 5.2a: Grup/Kanal davet kodunu QR goster veya panoya kopyala.
                if ((chat.kind == ChatKind.GROUP || chat.kind == ChatKind.CHANNEL) && chat.inviteCode != null) {
                    IconButton(onClick = { inviteQrVisible = true }) {
                        Icon(
                            imageVector = LucideIcons.QrCode,
                            contentDescription = "Davet QR Kodu",
                            tint = tokens.accent,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                    IconButton(
                        onClick = {
                            copyToClipboard(context, "Lucide davet kodu", chat.inviteCode!!)
                            Toast.makeText(context, "Davet kodu kopyalandı", Toast.LENGTH_SHORT).show()
                        },
                    ) {
                        Icon(
                            imageVector = LucideIcons.Copy,
                            contentDescription = "Daveti Kopyala",
                            tint = tokens.textSecondary,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
                Spacer(Modifier.width(8.dp))
                Box {
                    val ttlActive = chat.ttlSec > 0
                    Surface(
                        modifier = Modifier
                            .clip(RoundedCornerShape(50))
                            .clickable { ttlMenuOpen = true },
                        color = if (ttlActive) tokens.accent.copy(alpha = 0.16f) else tokens.surfaceVariant,
                        shape = RoundedCornerShape(50),
                        border = BorderStroke(1.dp, if (ttlActive) tokens.accent else tokens.outline),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Clock,
                                contentDescription = "Süreli mesaj",
                                tint = if (ttlActive) tokens.accent else tokens.textSecondary,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(Modifier.width(5.dp))
                            Text(
                                text = "TTL: ${ttlLabel(chat.ttlSec)}",
                                color = if (ttlActive) tokens.accent else tokens.textPrimary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.width(3.dp))
                            Icon(
                                imageVector = LucideIcons.ChevronDown,
                                contentDescription = null,
                                tint = if (ttlActive) tokens.accent else tokens.textSecondary,
                                modifier = Modifier.size(13.dp),
                            )
                        }
                    }
                    DropdownMenu(
                        expanded = ttlMenuOpen,
                        onDismissRequest = { ttlMenuOpen = false },
                    ) {
                        LocalChatStore.TTL_OPTIONS.forEach { (seconds, label) ->
                            val selected = chat.ttlSec == seconds
                            DropdownMenuItem(
                                text = {
                                    Text(
                                        text = "TTL: $label",
                                        color = if (selected) tokens.accent else tokens.textPrimary,
                                        fontSize = 13.sp,
                                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                    )
                                },
                                onClick = {
                                    onSetTtl(seconds)
                                    ttlMenuOpen = false
                                },
                            )
                        }
                    }
                }
            }

            if (sendError != null) {
                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 4.dp),
                    color = tokens.surfaceVariant,
                    shape = RoundedCornerShape(10.dp),
                    border = BorderStroke(1.dp, tokens.error.copy(alpha = 0.55f)),
                ) {
                    Row(
                        modifier = Modifier.padding(start = 10.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "İLETİM HATASI",
                                color = tokens.error,
                                fontSize = 9.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 0.8.sp,
                            )
                            Text(
                                text = sendError,
                                color = tokens.textPrimary,
                                fontSize = 11.sp,
                                lineHeight = 15.sp,
                                maxLines = 3,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        IconButton(onClick = onRetryQueued) {
                            Icon(
                                imageVector = LucideIcons.RefreshCw,
                                contentDescription = "Tekrar Dene",
                                tint = tokens.accent,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                        IconButton(onClick = onDismissSendError) {
                            Icon(
                                imageVector = LucideIcons.X,
                                contentDescription = "Kapat",
                                tint = tokens.textSecondary,
                                modifier = Modifier.size(15.dp),
                            )
                        }
                    }
                }
            }

            AnimatedVisibility(
                visible = searchOpen,
                enter = expandVertically(
                    animationSpec = spring(dampingRatio = 0.82f, stiffness = 460f),
                ) + fadeIn(tween(180)),
                exit = shrinkVertically(tween(160)) + fadeOut(tween(140)),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp, vertical = 4.dp)
                        .lucideGlassSurface(
                            shape = RoundedCornerShape(tokens.pillRadius),
                            tokens = tokens,
                            elevated = true,
                        ),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedTextField(
                            value = searchQuery,
                            onValueChange = { searchQuery = it },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            placeholder = {
                                Text(
                                    text = "Sohbette ara…",
                                    color = tokens.textSecondary,
                                    fontSize = 13.sp,
                                )
                            },
                            textStyle = TextStyle(
                                color = tokens.textPrimary,
                                fontSize = 13.sp,
                            ),
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedTextColor = tokens.textPrimary,
                                unfocusedTextColor = tokens.textPrimary,
                                cursorColor = tokens.accent,
                                focusedBorderColor = tokens.accent,
                                unfocusedBorderColor = Color.Transparent,
                                focusedContainerColor = tokens.background,
                                unfocusedContainerColor = tokens.background,
                            ),
                            shape = RoundedCornerShape(10.dp),
                        )
                        if (searchQuery.isNotBlank()) {
                            Spacer(Modifier.width(6.dp))
                            Text(
                                text = if (searchMatchIndices.isEmpty()) "0/0" else "${searchMatchCursor + 1}/${searchMatchIndices.size}",
                                color = tokens.textSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Medium,
                            )
                            IconButton(
                                onClick = {
                                    if (searchMatchIndices.isNotEmpty()) {
                                        searchMatchCursor = (searchMatchCursor + 1) % searchMatchIndices.size
                                    }
                                },
                                modifier = Modifier.size(32.dp),
                            ) {
                                Icon(
                                    imageVector = LucideIcons.ChevronUp,
                                    contentDescription = "Önceki eşleşme",
                                    tint = tokens.textPrimary,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                            IconButton(
                                onClick = {
                                    if (searchMatchIndices.isNotEmpty()) {
                                        searchMatchCursor = (searchMatchCursor - 1 + searchMatchIndices.size) % searchMatchIndices.size
                                    }
                                },
                                modifier = Modifier.size(32.dp),
                            ) {
                                Icon(
                                    imageVector = LucideIcons.ChevronDown,
                                    contentDescription = "Sonraki eşleşme",
                                    tint = tokens.textPrimary,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                        IconButton(
                            onClick = {
                                searchOpen = false
                                searchQuery = ""
                            },
                            modifier = Modifier.size(32.dp),
                        ) {
                            Icon(
                                imageVector = LucideIcons.X,
                                contentDescription = "Aramayı kapat",
                                tint = tokens.textSecondary,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }
            }

            AnimatedVisibility(
                visible = pinned != null,
                enter = expandVertically(
                    animationSpec = spring(dampingRatio = 0.82f, stiffness = 460f),
                ) + fadeIn(tween(180)),
                exit = shrinkVertically(tween(160)) + fadeOut(tween(140)),
            ) {
                pinned?.let { pinnedMsg ->
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 4.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .lucideBouncyClick(pressedScale = 0.98f) {
                                val index = sorted.indexOfFirst { it.id == pinnedMsg.id }
                                if (index >= 0) {
                                    scope.launch { listState.animateScrollToItem(index) }
                                }
                            },
                        color = tokens.surfaceVariant,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, tokens.outline),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Pin,
                                contentDescription = "Sabitlenmiş mesaj",
                                tint = tokens.accent,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(Modifier.width(9.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "SABİTLENMİŞ MESAJ",
                                    color = tokens.accent,
                                    fontSize = 9.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                )
                                Text(
                                    text = pinnedMsg.body,
                                    color = tokens.textPrimary,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                if (sorted.isEmpty()) {
                    EmptyChatState(
                        chat = chat,
                        modifier = Modifier.align(Alignment.Center),
                    )
                } else {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(sorted, key = { it.id }) { message ->
                            MessageBubble(
                                message = message,
                                repliedMessage = message.replyToId?.let { byId[it] },
                                ownSenderId = ownSenderId,
                                showSender = chat.kind == ChatKind.GROUP,
                                senderLabel = senderLabels[message.senderId]
                                    ?: LocalChatStore.shortAccountId(message.senderId),
                                highlighted = message.id == activeMatchMessageId,
                                modifier = Modifier.animateItem(),
                                onTapQueued = {
                                    Toast.makeText(context, "Tekrar gönderiliyor…", Toast.LENGTH_SHORT).show()
                                    onRetryMessage(message.id)
                                },
                                onLongPress = { actionTarget = message },
                                onToggleReaction = { emoji -> onToggleReaction(message.id, emoji) },
                            )
                        }
                    }
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(tokens.surface)
                    .navigationBarsPadding()
                    .imePadding(),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.dp)
                        .background(tokens.outline),
                )

                AnimatedVisibility(
                    visible = replyTarget != null,
                    enter = expandVertically(
                        animationSpec = spring(dampingRatio = 0.82f, stiffness = 460f),
                    ) + fadeIn(tween(160)),
                    exit = shrinkVertically(tween(140)) + fadeOut(tween(120)),
                ) {
                    replyTarget?.let { reply ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 12.dp, end = 12.dp, top = 8.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(tokens.surfaceVariant)
                                .padding(start = 10.dp, top = 8.dp, bottom = 8.dp, end = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Reply,
                                contentDescription = null,
                                tint = tokens.accent,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "YANIT",
                                    color = tokens.accent,
                                    fontSize = 9.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                )
                                Text(
                                    text = reply.body,
                                    color = tokens.textPrimary,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .size(26.dp)
                                    .clip(CircleShape)
                                    .lucideBouncyClick(pressedScale = 0.85f) { replyTarget = null },
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = LucideIcons.X,
                                    contentDescription = "Yanıtı iptal et",
                                    tint = tokens.textSecondary,
                                    modifier = Modifier.size(15.dp),
                                )
                            }
                        }
                    }
                }

                AnimatedVisibility(
                    visible = editTarget != null,
                    enter = expandVertically(
                        animationSpec = spring(dampingRatio = 0.82f, stiffness = 460f),
                    ) + fadeIn(tween(160)),
                    exit = shrinkVertically(tween(140)) + fadeOut(tween(120)),
                ) {
                    editTarget?.let { editing ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(tokens.surfaceVariant)
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(2.dp)
                                    .height(26.dp)
                                    .background(tokens.accent),
                            )
                            Spacer(Modifier.width(9.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "DÜZENLENİYOR",
                                    color = tokens.accent,
                                    fontSize = 9.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                )
                                Text(
                                    text = editing.body,
                                    color = tokens.textPrimary,
                                    fontSize = 12.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .size(26.dp)
                                    .clip(CircleShape)
                                    .lucideBouncyClick(pressedScale = 0.85f) {
                                        editTarget = null
                                        input = ""
                                    },
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = LucideIcons.X,
                                    contentDescription = "Düzenlemeyi iptal et",
                                    tint = tokens.textSecondary,
                                    modifier = Modifier.size(15.dp),
                                )
                            }
                        }
                    }
                }

                val channelReadOnly =
                    chat.kind == ChatKind.CHANNEL && chat.ownerId != null && chat.ownerId != ownSenderId

                if (channelReadOnly) {
                    // Faz 5.1: Kanalda yalnizca sahibi yayin yapabilir.
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            imageVector = LucideIcons.Megaphone,
                            contentDescription = null,
                            tint = tokens.textSecondary,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(Modifier.width(9.dp))
                        Text(
                            text = "Yalnızca kanal sahibi yayın yapabilir",
                            color = tokens.textSecondary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                } else if (voiceRecording && canAttachMedia) {
                    VoiceNoteRecorderBar(
                        context = context,
                        mediaDir = mediaDir,
                        onCancel = { voiceRecording = false },
                        onComplete = { path, durationMs, waveform ->
                            voiceRecording = false
                            val replyToId = replyTarget?.id
                            onSendAttachment(
                                path,
                                "sesli_not.m4a",
                                "audio/mp4",
                                File(path).length(),
                                durationMs,
                                waveform,
                                "",
                                replyToId,
                            )
                            replyTarget = null
                        },
                    )
                } else {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 10.dp, vertical = 8.dp)
                            .then(
                                if (tokens.isClassic) Modifier
                                else Modifier
                                    .lucideGlassSurface(
                                        shape = RoundedCornerShape(tokens.pillRadius),
                                        tokens = tokens,
                                        elevated = true,
                                    )
                                    .padding(horizontal = 6.dp, vertical = 5.dp),
                            ),
                        verticalAlignment = Alignment.Bottom,
                    ) {
                    if (canAttachMedia) {
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(CircleShape)
                                .lucideBouncyClick(pressedScale = 0.86f) {
                                    filePickerLauncher.launch(arrayOf("*/*"))
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Paperclip,
                                contentDescription = "Fotoğraf veya dosya ekle",
                                tint = tokens.textSecondary,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                    OutlinedTextField(
                        value = input,
                        onValueChange = {
                            input = it
                            if (editTarget == null) {
                                onTypingChanged(it)
                            }
                        },
                        modifier = Modifier.weight(1f),
                        placeholder = {
                            Text(
                                text = "Mesaj yaz…",
                                color = tokens.textSecondary,
                                fontSize = 14.sp,
                            )
                        },
                        maxLines = 4,
                        shape = RoundedCornerShape(22.dp),
                        textStyle = TextStyle(
                            color = tokens.textPrimary,
                            fontSize = 14.sp,
                        ),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedTextColor = tokens.textPrimary,
                            unfocusedTextColor = tokens.textPrimary,
                            cursorColor = tokens.accent,
                            focusedBorderColor = if (tokens.isClassic) tokens.accent else Color.Transparent,
                            unfocusedBorderColor = if (tokens.isClassic) tokens.outline else Color.Transparent,
                            focusedContainerColor = if (tokens.isClassic) tokens.background else Color.Transparent,
                            unfocusedContainerColor = if (tokens.isClassic) tokens.background else Color.Transparent,
                        ),
                    )
                    Spacer(Modifier.width(8.dp))
                    val canSend = input.isNotBlank()
                    val isEditing = editTarget != null
                    val showSendMode = canSend || !canAttachMedia || isEditing
                    val sendButtonBg by animateColorAsState(
                        targetValue = when {
                            showSendMode && canSend -> tokens.accent
                            else -> tokens.surfaceVariant
                        },
                        animationSpec = tween(durationMillis = 190),
                        label = "composerActionBg",
                    )
                    val sendIconTint by animateColorAsState(
                        targetValue = when {
                            showSendMode && canSend -> tokens.onAccent
                            showSendMode -> tokens.textSecondary
                            else -> tokens.accent
                        },
                        animationSpec = tween(durationMillis = 190),
                        label = "composerActionTint",
                    )
                    val actionKey = when {
                        isEditing -> 2
                        showSendMode -> 1
                        else -> 0
                    }
                    Box(
                        modifier = Modifier
                            .size(46.dp)
                            .clip(CircleShape)
                            .background(sendButtonBg)
                            .lucideBouncyClick(
                                enabled = !showSendMode || canSend,
                                pressedScale = 0.86f,
                            ) {
                                if (showSendMode) {
                                    val editing = editTarget
                                    if (editing != null) {
                                        onEdit(editing.id, input.trim())
                                        editTarget = null
                                        input = ""
                                    } else {
                                        val replyToId = replyTarget?.id
                                        onSend(input.trim(), replyToId)
                                        input = ""
                                        replyTarget = null
                                    }
                                } else {
                                    val granted = ContextCompat.checkSelfPermission(
                                        context,
                                        Manifest.permission.RECORD_AUDIO,
                                    ) == PackageManager.PERMISSION_GRANTED
                                    if (granted) {
                                        voiceRecording = true
                                    } else {
                                        micPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
                                    }
                                }
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        AnimatedContent(
                            targetState = actionKey,
                            transitionSpec = {
                                (scaleIn(
                                    initialScale = 0.65f,
                                    animationSpec = spring(dampingRatio = 0.60f, stiffness = 540f),
                                ) + fadeIn(tween(150))) togetherWith
                                    (scaleOut(
                                        targetScale = 0.65f,
                                        animationSpec = tween(110),
                                    ) + fadeOut(tween(110)))
                            },
                            label = "composerActionIcon",
                        ) { mode ->
                            Icon(
                                imageVector = when (mode) {
                                    2 -> LucideIcons.Check
                                    1 -> LucideIcons.Send
                                    else -> LucideIcons.Mic
                                },
                                contentDescription = when (mode) {
                                    2 -> "Kaydet"
                                    1 -> "Gönder"
                                    else -> "Sesli not kaydet"
                                },
                                tint = sendIconTint,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
                }
            }
        }
    }

    if (inviteQrVisible && chat.inviteCode != null) {
        QrCodeDialog(
            title = if (chat.kind == ChatKind.CHANNEL) "Kanal Davet QR Kodu" else "Grup Davet QR Kodu",
            subtitle = "${chat.title} için Lucide davet kodu (+ → Davet → QR Tara).",
            payload = chat.inviteCode,
            onCopy = {
                copyToClipboard(context, "Lucide davet kodu", chat.inviteCode)
                Toast.makeText(context, "Davet kodu kopyalandı", Toast.LENGTH_SHORT).show()
            },
            onDismiss = { inviteQrVisible = false },
        )
    }

    if (groupE2eeState !is GroupE2eeState.Idle) {
        GroupE2eeDialog(
            state = groupE2eeState,
            groupTitle = chat.title,
            onRotate = onRotateGroupKey,
            onDismiss = onDismissGroupE2ee,
        )
    }

    if (safetyNumberState !is SafetyNumberState.Idle) {
        SafetyNumberDialog(
            chatTitle = chat.title,
            state = safetyNumberState,
            onRefresh = { peerId -> onOpenSafetyNumber(peerId) },
            onCopy = { number ->
                copyToClipboard(context, "Lucide Güvenlik Numarası", number)
                Toast.makeText(context, "Güvenlik numarası kopyalandı (30 sn)", Toast.LENGTH_SHORT).show()
            },
            onDismiss = onDismissSafetyNumber,
        )
    }

    val target = actionTarget
    if (target != null) {
        AlertDialog(
            onDismissRequest = { actionTarget = null },
            containerColor = tokens.surface,
            titleContentColor = tokens.textPrimary,
            textContentColor = tokens.textPrimary,
            shape = RoundedCornerShape(20.dp),
            title = {
                Text(
                    text = "Mesaj",
                    color = tokens.textPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            },
            text = {
                Column(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = target.body,
                        color = tokens.textSecondary,
                        fontSize = 13.sp,
                        lineHeight = 18.sp,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(12.dp))
                    Text(
                        text = "TEPKİ EKLE",
                        color = tokens.textSecondary,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 1.sp,
                    )
                    Spacer(Modifier.height(6.dp))
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        QuickReactions.forEach { emoji ->
                            val mine = target.reactions[emoji]?.contains(ownSenderId) == true
                            Box(
                                modifier = Modifier
                                    .size(36.dp)
                                    .clip(CircleShape)
                                    .background(
                                        if (mine) tokens.accent.copy(alpha = 0.22f) else tokens.surfaceVariant,
                                    )
                                    .lucideBouncyClick(pressedScale = 0.84f) {
                                        onToggleReaction(target.id, emoji)
                                        actionTarget = null
                                    },
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(text = emoji, fontSize = 17.sp)
                            }
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    if (target.senderId == ownSenderId && target.status == MessageStatus.QUEUED) {
                        ActionDialogRow(
                            icon = LucideIcons.RefreshCw,
                            label = "Tekrar Gönder",
                            tint = tokens.accent,
                            onClick = {
                                Toast.makeText(context, "Tekrar gönderiliyor…", Toast.LENGTH_SHORT).show()
                                onRetryMessage(target.id)
                                actionTarget = null
                            },
                        )
                    }
                    ActionDialogRow(
                        icon = LucideIcons.Reply,
                        label = "Yanıtla",
                        onClick = {
                            editTarget = null
                            replyTarget = target
                            actionTarget = null
                        },
                    )
                    if (target.senderId == ownSenderId && target.attachmentPath == null) {
                        ActionDialogRow(
                            icon = LucideIcons.Pencil,
                            label = "Düzenle",
                            onClick = {
                                replyTarget = null
                                editTarget = target
                                input = target.body
                                actionTarget = null
                            },
                        )
                    }
                    ActionDialogRow(
                        icon = LucideIcons.Pin,
                        label = if (target.pinned) "Sabitlemeyi Kaldır" else "Sabitle",
                        onClick = {
                            onTogglePin(target.id)
                            actionTarget = null
                        },
                    )
                    if (target.body.isNotBlank() && forwardTargets.isNotEmpty()) {
                        ActionDialogRow(
                            icon = LucideIcons.Send,
                            label = "İlet",
                            onClick = {
                                forwardTarget = target
                                actionTarget = null
                            },
                        )
                    }
                    ActionDialogRow(
                        icon = LucideIcons.Copy,
                        label = "Kopyala",
                        onClick = {
                            copyToClipboard(context, "Lucide mesajı", target.body)
                            Toast.makeText(context, "Mesaj kopyalandı", Toast.LENGTH_SHORT).show()
                            actionTarget = null
                        },
                    )
                    val deleteForAll = target.senderId == ownSenderId &&
                        (chat.kind == ChatKind.CONTACT || chat.kind == ChatKind.GROUP)
                    ActionDialogRow(
                        icon = LucideIcons.Trash,
                        label = if (deleteForAll) "Herkesten Sil" else "Sil",
                        tint = tokens.error,
                        onClick = {
                            if (replyTarget?.id == target.id) replyTarget = null
                            if (editTarget?.id == target.id) {
                                editTarget = null
                                input = ""
                            }
                            onDelete(target.id)
                            actionTarget = null
                        },
                    )
                }
            },
            confirmButton = {},
            dismissButton = {
                TextButton(onClick = { actionTarget = null }) {
                    Text(text = "Vazgeç", color = tokens.textSecondary)
                }
            },
        )
    }

    forwardTarget?.let { target ->
        AlertDialog(
            onDismissRequest = { forwardTarget = null },
            containerColor = tokens.surface,
            title = {
                Text(
                    text = "Mesajı İlet",
                    color = tokens.textPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    forwardTargets.take(12).forEach { dest ->
                        TextButton(
                            onClick = {
                                onForwardMessage(target.id, dest.id)
                                Toast.makeText(context, "${dest.title} sohbetine iletildi", Toast.LENGTH_SHORT).show()
                                forwardTarget = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = dest.title,
                                color = tokens.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            },
            confirmButton = {},
            dismissButton = {
                TextButton(onClick = { forwardTarget = null }) {
                    Text(text = "Vazgeç", color = tokens.textSecondary)
                }
            },
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageBubble(
    message: LocalMessage,
    repliedMessage: LocalMessage?,
    ownSenderId: String,
    showSender: Boolean = false,
    senderLabel: String? = null,
    highlighted: Boolean = false,
    modifier: Modifier = Modifier,
    onTapQueued: () -> Unit,
    onLongPress: () -> Unit,
    onToggleReaction: (String) -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val outgoing = message.senderId == ownSenderId
    val bubbleAccent = if (outgoing) tokens.outgoingAccent else tokens.accent
    val bubbleMeta = if (outgoing) tokens.outgoingMeta else tokens.textSecondary
    val bubbleShape = RoundedCornerShape(
        topStart = tokens.bubbleRadius,
        topEnd = tokens.bubbleRadius,
        bottomStart = if (outgoing) tokens.bubbleRadius else 5.dp,
        bottomEnd = if (outgoing) 5.dp else tokens.bubbleRadius,
    )
    val bubbleInteraction = remember { MutableInteractionSource() }
    val borderWidth by animateDpAsState(
        targetValue = when {
            highlighted -> 1.8.dp
            tokens.isLiquidGlass -> 0.85.dp
            else -> 1.dp
        },
        animationSpec = tween(durationMillis = 180),
        label = "bubbleBorderWidth",
    )
    val borderColor by animateColorAsState(
        targetValue = when {
            highlighted -> tokens.accent
            outgoing -> tokens.outgoingBubbleBorder
            else -> tokens.incomingBubbleBorder
        },
        animationSpec = tween(durationMillis = 200),
        label = "bubbleBorderColor",
    )
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = if (outgoing) Arrangement.End else Arrangement.Start,
    ) {
        Column(
            modifier = Modifier.widthIn(max = 300.dp),
            horizontalAlignment = if (outgoing) Alignment.End else Alignment.Start,
        ) {
            Surface(
                modifier = Modifier
                    .lucideInteractiveScale(bubbleInteraction, pressedScale = 0.975f)
                    .clip(bubbleShape)
                    .combinedClickable(
                        interactionSource = bubbleInteraction,
                        indication = LocalIndication.current,
                        onClick = {
                            if (outgoing && message.status == MessageStatus.QUEUED) {
                                onTapQueued()
                            }
                        },
                        onLongClick = onLongPress,
                    ),
                color = if (outgoing) tokens.outgoingBubble else tokens.incomingBubble,
                shape = bubbleShape,
                border = BorderStroke(
                    width = borderWidth,
                    color = borderColor,
                ),
            ) {
                Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                    if (!outgoing && showSender && !senderLabel.isNullOrBlank()) {
                        Text(
                            text = senderLabel,
                            color = senderColorFor(message.senderId),
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(3.dp))
                    }
                    if (message.replyToId != null) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(9.dp))
                                .background(if (outgoing) tokens.outgoingQuote else tokens.surfaceVariant)
                                .padding(horizontal = 8.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(3.dp)
                                    .height(28.dp)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(bubbleAccent),
                            )
                            Spacer(Modifier.width(8.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "YANIT",
                                    color = bubbleAccent,
                                    fontSize = 9.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    letterSpacing = 0.8.sp,
                                )
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = repliedMessage?.body ?: "Silinmiş mesaj",
                                    color = if (repliedMessage != null) tokens.textPrimary else bubbleMeta,
                                    fontSize = 12.sp,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        Spacer(Modifier.height(6.dp))
                    }
                    val attPath = message.attachmentPath
                    if (attPath != null) {
                        val attMime = message.attachmentMime.orEmpty()
                        val attName = message.attachmentName ?: "dosya"
                        when {
                            attMime.startsWith("image/", ignoreCase = true) -> {
                                ImageAttachmentCard(filePath = attPath, fileName = attName)
                            }
                            attMime.startsWith("audio/", ignoreCase = true) -> {
                                VoiceNotePlayerRow(
                                    filePath = attPath,
                                    durationMs = message.voiceDurationMs,
                                    waveform = message.voiceWaveform,
                                    outgoing = outgoing,
                                )
                            }
                            else -> {
                                FileAttachmentRow(fileName = attName, sizeBytes = message.attachmentSize)
                            }
                        }
                        if (message.body.isNotBlank()) {
                            Spacer(Modifier.height(6.dp))
                        }
                    }
                    if (message.body.isNotBlank()) {
                        Text(
                            text = message.body,
                            color = tokens.textPrimary,
                            fontSize = 14.5.sp,
                            lineHeight = 20.sp,
                        )
                    }
                    Spacer(Modifier.height(4.dp))
                    Row(
                        modifier = Modifier.align(Alignment.End),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (message.pinned) {
                            Icon(
                                imageVector = LucideIcons.Pin,
                                contentDescription = "Sabitlendi",
                                tint = bubbleAccent,
                                modifier = Modifier.size(11.dp),
                            )
                            Spacer(Modifier.width(4.dp))
                        }
                        if (message.ttlSec > 0) {
                            Icon(
                                imageVector = LucideIcons.Clock,
                                contentDescription = "Süreli mesaj",
                                tint = bubbleAccent,
                                modifier = Modifier.size(11.dp),
                            )
                            Spacer(Modifier.width(2.dp))
                            Text(
                                text = ttlLabel(message.ttlSec),
                                color = bubbleAccent,
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.width(6.dp))
                        }
                        if (message.editedAtMs != null) {
                            Text(
                                text = "düzenlendi · ",
                                color = bubbleMeta,
                                fontSize = 10.sp,
                            )
                        }
                        Text(
                            text = formatMessageTime(message.timestampMs),
                            color = bubbleMeta,
                            fontSize = 10.sp,
                        )
                        if (outgoing) {
                            Spacer(Modifier.width(4.dp))
                            when (message.status) {
                                MessageStatus.LOCAL_SAVED -> Icon(
                                    imageVector = LucideIcons.Check,
                                    contentDescription = "Yerel kayıtlı",
                                    tint = bubbleAccent,
                                    modifier = Modifier.size(12.dp),
                                )
                                MessageStatus.DELIVERED -> Icon(
                                    imageVector = LucideIcons.Check,
                                    contentDescription = "İletildi",
                                    tint = bubbleMeta,
                                    modifier = Modifier.size(12.dp),
                                )
                                MessageStatus.READ -> Row(verticalAlignment = Alignment.CenterVertically) {
                                    Icon(
                                        imageVector = LucideIcons.Check,
                                        contentDescription = "Okundu",
                                        tint = bubbleAccent,
                                        modifier = Modifier.size(12.dp),
                                    )
                                    Icon(
                                        imageVector = LucideIcons.Check,
                                        contentDescription = null,
                                        tint = bubbleAccent,
                                        modifier = Modifier
                                            .size(12.dp)
                                            .offset(x = (-6).dp),
                                    )
                                }
                                MessageStatus.QUEUED -> Icon(
                                    imageVector = LucideIcons.Clock,
                                    contentDescription = "Kuyrukta",
                                    tint = bubbleMeta,
                                    modifier = Modifier.size(12.dp),
                                )
                            }
                        }
                    }
                }
            }

            if (message.reactions.isNotEmpty()) {
                Spacer(Modifier.height(4.dp))
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    message.reactions.forEach { (emoji, senders) ->
                        val mine = ownSenderId in senders
                        val chipBg by animateColorAsState(
                            targetValue = if (mine) tokens.accent.copy(alpha = 0.20f) else tokens.surfaceVariant,
                            animationSpec = tween(durationMillis = 180),
                            label = "reactionBg",
                        )
                        val chipBorder by animateColorAsState(
                            targetValue = if (mine) tokens.accent else tokens.outline,
                            animationSpec = tween(durationMillis = 180),
                            label = "reactionBorder",
                        )
                        Surface(
                            modifier = Modifier
                                .clip(RoundedCornerShape(50))
                                .lucideBouncyClick(pressedScale = 0.90f) { onToggleReaction(emoji) },
                            color = chipBg,
                            shape = RoundedCornerShape(50),
                            border = BorderStroke(1.dp, chipBorder),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(text = emoji, fontSize = 12.sp)
                                Spacer(Modifier.width(4.dp))
                                Text(
                                    text = senders.size.toString(),
                                    color = if (mine) tokens.accent else tokens.textSecondary,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ActionDialogRow(
    icon: ImageVector,
    label: String,
    tint: Color = LocalLucideTokens.current.textPrimary,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .lucideBouncyClick(pressedScale = 0.96f, onClick = onClick)
            .padding(horizontal = 6.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(10.dp))
        Text(
            text = label,
            color = tint,
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun EmptyChatState(chat: Chat, modifier: Modifier = Modifier) {
    val tokens = LocalLucideTokens.current
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(56.dp)
                .clip(CircleShape)
                .background(tokens.surface),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (chat.kind == ChatKind.SAVED) LucideIcons.Bookmark else LucideIcons.Lock,
                contentDescription = null,
                tint = tokens.textSecondary,
                modifier = Modifier.size(24.dp),
            )
        }
        Spacer(Modifier.height(12.dp))
        Text(
            text = if (chat.kind == ChatKind.SAVED) "Henüz kayıtlı mesaj yok" else "Henüz mesaj yok",
            color = tokens.textPrimary,
            fontSize = 15.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            text = if (chat.kind == ChatKind.SAVED) {
                "Kendinize not bırakmak için ilk mesajı yazın."
            } else {
                "İlk mesajı yazın; iletim kuyruğa alınır."
            },
            color = tokens.textSecondary,
            fontSize = 12.sp,
            lineHeight = 17.sp,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun SafetyNumberDialog(
    chatTitle: String,
    state: SafetyNumberState,
    onRefresh: (String) -> Unit,
    onCopy: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = tokens.surface,
        titleContentColor = tokens.textPrimary,
        textContentColor = tokens.textPrimary,
        shape = RoundedCornerShape(20.dp),
        title = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = LucideIcons.Lock,
                    contentDescription = null,
                    tint = tokens.accent,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = "Güvenlik Numarası",
                    color = tokens.textPrimary,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "$chatTitle ile uçtan uca şifreleme (ML-KEM-768 + X25519 + Double Ratchet).",
                    color = tokens.textSecondary,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
                when (state) {
                    is SafetyNumberState.Idle -> Unit
                    is SafetyNumberState.Loading -> {
                        Text(
                            text = "PQ açık anahtarı doğrulanıyor...",
                            color = tokens.textSecondary,
                            fontSize = 13.sp,
                        )
                    }
                    is SafetyNumberState.Ready -> {
                        if (state.e2eeStatus.isNotBlank()) {
                            Text(
                                text = "● ${state.e2eeStatus}",
                                color = tokens.accent,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }
                        Surface(
                            color = tokens.surfaceVariant,
                            shape = RoundedCornerShape(14.dp),
                            border = BorderStroke(1.dp, tokens.outline),
                        ) {
                            Text(
                                text = state.safetyNumber,
                                color = tokens.textPrimary,
                                fontSize = 15.sp,
                                fontWeight = FontWeight.Medium,
                                fontFamily = FontFamily.Monospace,
                                lineHeight = 24.sp,
                                textAlign = TextAlign.Center,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 12.dp, vertical = 14.dp),
                            )
                        }
                        Text(
                            text = "Bu 60 haneli numara karşı cihazdakiyle birebir aynıysa ortadaki adam (MITM) saldırısı yoktur.",
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                            lineHeight = 16.sp,
                        )
                    }
                    is SafetyNumberState.Error -> {
                        if (state.e2eeStatus.isNotBlank()) {
                            Text(
                                text = state.e2eeStatus,
                                color = tokens.textSecondary,
                                fontSize = 11.sp,
                            )
                        }
                        Text(
                            text = state.message,
                            color = tokens.error,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                }
            }
        },
        confirmButton = {
            when (state) {
                is SafetyNumberState.Ready -> {
                    TextButton(onClick = { onCopy(state.safetyNumber) }) {
                        Text("Kopyala", color = tokens.accent, fontWeight = FontWeight.SemiBold)
                    }
                }
                is SafetyNumberState.Error -> {
                    TextButton(onClick = { onRefresh(state.peerId) }) {
                        Text("Tekrar Dene", color = tokens.accent, fontWeight = FontWeight.SemiBold)
                    }
                }
                else -> Unit
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Kapat", color = tokens.textSecondary)
            }
        },
    )
}

private fun senderColorFor(senderId: String): Color {
    val index = (senderId.hashCode() and 0x7fffffff) % SenderColors.size
    return SenderColors[index]
}

private fun chatKindLabel(kind: ChatKind): String = when (kind) {
    ChatKind.SAVED -> "Kayıtlı Mesajlar"
    ChatKind.CONTACT -> "Kişi"
    ChatKind.GROUP -> "Grup · E2EE"
    ChatKind.CHANNEL -> "Kanal"
}

private fun ttlLabel(ttlSec: Int): String =
    LocalChatStore.TTL_OPTIONS.firstOrNull { it.first == ttlSec }?.second ?: "${ttlSec}sn"

private fun formatMessageTime(timestampMs: Long): String {
    val now = Calendar.getInstance()
    val then = Calendar.getInstance().apply { timeInMillis = timestampMs }
    val sameDay = now.get(Calendar.YEAR) == then.get(Calendar.YEAR) &&
        now.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)
    val pattern = if (sameDay) "HH:mm" else "dd.MM HH:mm"
    return SimpleDateFormat(pattern, Locale.getDefault()).format(Date(timestampMs))
}

@Composable
private fun GroupE2eeDialog(
    state: GroupE2eeState,
    groupTitle: String,
    onRotate: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val protocolLabel = when (state) {
        is GroupE2eeState.Ready -> state.protocol
        else -> "MLS (RFC 9420)"
    }
    val isMls = protocolLabel.startsWith("MLS", ignoreCase = true)
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = tokens.surface,
        title = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = LucideIcons.Lock,
                    contentDescription = null,
                    tint = tokens.accent,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = "Grup E2EE · $protocolLabel",
                    color = tokens.textPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = if (isMls) {
                        "$groupTitle grubundaki mesajlar RFC 9420 MLS TreeKEM (X25519 + ChaCha20-Poly1305 + Ed25519) ile ileri gizlilik ve ihlal sonrası güvenlik (PCS) sağlayarak şifrelenir; KeyPackage ve Welcome paketleri 1-1 PQ-Hibrit DM üzerinden taşınır."
                    } else {
                        "$groupTitle grubundaki mesajlar Sender Keys simetrik zinciri (ChaCha20-Poly1305) ile uçtan uca şifrelenir; anahtarlar üyelere 1-1 PQ-Hibrit DM üzerinden dağıtılır."
                    },
                    color = tokens.textSecondary,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
                when (state) {
                    is GroupE2eeState.Idle -> Unit
                    is GroupE2eeState.Loading -> {
                        Text(
                            text = "Grup anahtar durumu okunuyor...",
                            color = tokens.textSecondary,
                            fontSize = 12.sp,
                        )
                    }
                    is GroupE2eeState.Error -> {
                        Text(
                            text = state.message,
                            color = tokens.error,
                            fontSize = 12.sp,
                        )
                    }
                    is GroupE2eeState.Ready -> {
                        val keyDisplay = if (isMls) {
                            "MLS Epoch #${state.keyId}"
                        } else if (state.keyId == 0L) {
                            "Gönderici Anahtarı: İlk mesajda oluşur"
                        } else {
                            "Gönderici Anahtarı: #${state.keyId.toString(16).uppercase().padStart(8, '0')}"
                        }
                        Surface(
                            color = tokens.background,
                            shape = RoundedCornerShape(10.dp),
                            border = BorderStroke(1.dp, tokens.outline),
                        ) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Text(
                                    text = keyDisplay,
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontFamily = FontFamily.Monospace,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Text(
                                    text = if (isMls) {
                                        "Doğrulanmış diğer MLS üyesi: ${state.peerKeysCount}"
                                    } else {
                                        "Doğrulanmış üye anahtarı: ${state.peerKeysCount}"
                                    },
                                    color = tokens.textPrimary,
                                    fontSize = 12.sp,
                                )
                            }
                        }
                        if (state.notice != null) {
                            Text(
                                text = state.notice,
                                color = tokens.accent,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
            }
        },
        confirmButton = {
            if (state is GroupE2eeState.Ready) {
                TextButton(
                    onClick = { onRotate(state.topicId) },
                    enabled = !state.rotating,
                ) {
                    Text(
                        text = if (state.rotating) {
                            "Yenileniyor..."
                        } else if (isMls) {
                            "TreeKEM Epoch Yenile"
                        } else {
                            "Anahtarı Yenile"
                        },
                        color = tokens.accent,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Kapat", color = tokens.textSecondary)
            }
        },
    )
}
