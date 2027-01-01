package com.lucide.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.data.Chat
import com.lucide.data.ChatFolder
import com.lucide.data.ChatKind
import com.lucide.data.LocalChatStore
import com.lucide.ui.components.QrScannerDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideAvatar
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucidePillTabStrip
import com.lucide.ui.theme.LucideSearchPill
import com.lucide.ui.theme.PillTabItem
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideInteractiveScale
import com.lucide.ui.theme.lucidePressScale
import com.lucide.viewmodel.AppUiState
import com.lucide.viewmodel.CoreStatus
import com.lucide.viewmodel.PeerLookupState
import com.lucide.viewmodel.visibleChats
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

/**
 * Nagram X referansindaki Sohbetler sekmesi:
 * Ustte "Lucide ★" + ⋮ menu, kapsul "Sohbetleri Ara", sayac rozetli klasor kapsul cubugu,
 * duz koyu arduvaz sohbet satirlari, sag altta kamera/QR + mavi mesaj FAB'lari.
 */
@Composable
fun ChatListScreen(
    state: AppUiState,
    onQueryChange: (String) -> Unit,
    onFolderSelect: (ChatFolder) -> Unit,
    onOpenCreate: () -> Unit,
    onDismissCreate: () -> Unit,
    onClearCreateError: () -> Unit,
    onCreateChat: (ChatKind, String) -> Unit,
    onJoinInvite: (String) -> Unit,
    onLookupPeer: (String) -> Unit = {},
    onOpenSettings: () -> Unit,
    onRetryCore: () -> Unit,
    onOpenChat: (String) -> Unit,
    onToggleChatPin: (String) -> Unit = {},
    onToggleChatMute: (String) -> Unit = {},
    onMarkChatRead: (String) -> Unit = {},
    onClearChatHistory: (String) -> Unit = {},
    onDeleteChat: (String) -> Unit = {},
    onBlockPeer: (String) -> Unit = {},
    onUnblockPeer: (String) -> Unit = {},
    renderCreateDialog: Boolean = true,
) {
    val totalUnread = remember(state.chats) { state.chats.sumOf { it.unreadCount } }
    val tokens = LocalLucideTokens.current
    var menuChat by remember { mutableStateOf<Chat?>(null) }
    var topMenuExpanded by remember { mutableStateOf(false) }
    var quickQrScannerOpen by remember { mutableStateOf(false) }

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
                    .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Lucide",
                    color = tokens.textPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.3).sp,
                )
                Spacer(Modifier.width(7.dp))
                Icon(
                    imageVector = LucideIcons.Star,
                    contentDescription = "Lucide P2P",
                    tint = tokens.accent,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.weight(1f))
                if (state.core is CoreStatus.Loading) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(16.dp),
                        color = tokens.accent,
                        strokeWidth = 2.dp,
                    )
                    Spacer(Modifier.width(6.dp))
                }
                Box {
                    IconButton(onClick = { topMenuExpanded = true }) {
                        Icon(
                            imageVector = LucideIcons.MoreVertical,
                            contentDescription = "Menü",
                            tint = tokens.textPrimary,
                            modifier = Modifier.size(22.dp),
                        )
                    }
                    DropdownMenu(
                        expanded = topMenuExpanded,
                        onDismissRequest = { topMenuExpanded = false },
                        modifier = Modifier.background(tokens.surfaceElevated),
                    ) {
                        DropdownMenuItem(
                            text = { Text("Yeni Sohbet / Grup / Kanal", color = tokens.textPrimary) },
                            onClick = {
                                topMenuExpanded = false
                                onOpenCreate()
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("QR Kod Tara", color = tokens.textPrimary) },
                            onClick = {
                                topMenuExpanded = false
                                quickQrScannerOpen = true
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Kayıtlı Mesajlar", color = tokens.textPrimary) },
                            onClick = {
                                topMenuExpanded = false
                                onOpenChat(LocalChatStore.SAVED_CHAT_ID)
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Ayarlar", color = tokens.textPrimary) },
                            onClick = {
                                topMenuExpanded = false
                                onOpenSettings()
                            },
                        )
                    }
                }
            }

            LucideSearchPill(
                query = state.query,
                placeholder = "Sohbetleri Ara",
                onQueryChange = onQueryChange,
                modifier = Modifier.padding(horizontal = 16.dp),
            )

            Spacer(Modifier.height(10.dp))

            val folders = ChatFolder.entries
            val folderItems = remember(totalUnread, state.chats) {
                listOf(
                    PillTabItem("Tümü", totalUnread),
                    PillTabItem("Kişiler", state.chats.filter { it.kind == ChatKind.CONTACT }.sumOf { it.unreadCount }),
                    PillTabItem("Gruplar", state.chats.filter { it.kind == ChatKind.GROUP }.sumOf { it.unreadCount }),
                    PillTabItem("Kanallar", state.chats.filter { it.kind == ChatKind.CHANNEL }.sumOf { it.unreadCount }),
                )
            }
            LucidePillTabStrip(
                items = folderItems,
                selectedIndex = folders.indexOf(state.folder).coerceAtLeast(0),
                onSelect = { idx -> folders.getOrNull(idx)?.let(onFolderSelect) },
                modifier = Modifier.padding(horizontal = 16.dp),
            )

            Spacer(Modifier.height(6.dp))

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                when (val core = state.core) {
                    CoreStatus.Loading -> Column(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(26.dp),
                            color = tokens.accent,
                            strokeWidth = 2.dp,
                        )
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = "P2P çekirdek başlatılıyor…",
                            color = tokens.textSecondary,
                            fontSize = 13.sp,
                        )
                    }
                    is CoreStatus.Error -> CoreErrorState(
                        message = core.message,
                        onRetry = onRetryCore,
                    )
                    is CoreStatus.Ready -> {
                        AnimatedContent(
                            targetState = state.folder,
                            transitionSpec = {
                                val forward = targetState.ordinal >= initialState.ordinal
                                (slideInHorizontally(
                                    animationSpec = tween(220, easing = FastOutSlowInEasing),
                                    initialOffsetX = { w -> if (forward) w / 8 else -w / 8 },
                                ) + fadeIn(tween(180))) togetherWith (slideOutHorizontally(
                                    animationSpec = tween(190, easing = FastOutSlowInEasing),
                                    targetOffsetX = { w -> if (forward) -w / 8 else w / 8 },
                                ) + fadeOut(tween(140)))
                            },
                            label = "chatFolderTransition",
                        ) { activeFolder ->
                            val folderChats = remember(state.chats, activeFolder, state.query) {
                                state.copy(folder = activeFolder).visibleChats()
                            }
                            if (folderChats.isEmpty()) {
                                EmptyState(folder = activeFolder, query = state.query)
                            } else {
                                LazyColumn(
                                    modifier = Modifier.fillMaxSize(),
                                    contentPadding = PaddingValues(top = 4.dp, bottom = 128.dp),
                                ) {
                                    items(folderChats, key = { it.id }) { chat ->
                                        val peerOnline = chat.accountId?.lowercase()?.let { it in state.onlinePeers } == true
                                        Box(modifier = Modifier.animateItem()) {
                                            ChatRowItem(
                                                chat = chat,
                                                isOnline = peerOnline,
                                                onClick = { onOpenChat(chat.id) },
                                                onLongClick = { menuChat = chat },
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        AnimatedVisibility(
            visible = state.core is CoreStatus.Ready,
            enter = scaleIn(
                initialScale = 0.72f,
                animationSpec = spring(dampingRatio = 0.62f, stiffness = 460f),
            ) + fadeIn(tween(180)),
            exit = scaleOut(targetScale = 0.72f, animationSpec = tween(140)) + fadeOut(tween(140)),
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .navigationBarsPadding()
                .padding(end = 20.dp, bottom = 92.dp),
        ) {
            val qrFabInteraction = remember { MutableInteractionSource() }
            val newChatFabInteraction = remember { MutableInteractionSource() }
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                SmallFloatingActionButton(
                    onClick = { quickQrScannerOpen = true },
                    interactionSource = qrFabInteraction,
                    shape = CircleShape,
                    containerColor = tokens.surfaceElevated,
                    contentColor = tokens.textPrimary,
                    elevation = FloatingActionButtonDefaults.elevation(defaultElevation = 3.dp),
                    modifier = Modifier
                        .size(44.dp)
                        .lucideInteractiveScale(qrFabInteraction, pressedScale = 0.86f),
                ) {
                    Icon(
                        imageVector = LucideIcons.Camera,
                        contentDescription = "QR Tara",
                        modifier = Modifier.size(20.dp),
                    )
                }
                FloatingActionButton(
                    onClick = onOpenCreate,
                    interactionSource = newChatFabInteraction,
                    shape = CircleShape,
                    containerColor = tokens.accent,
                    contentColor = Color.White,
                    elevation = FloatingActionButtonDefaults.elevation(defaultElevation = 4.dp),
                    modifier = Modifier
                        .size(56.dp)
                        .lucideInteractiveScale(newChatFabInteraction, pressedScale = 0.88f),
                ) {
                    Icon(
                        imageVector = LucideIcons.MessagePlus,
                        contentDescription = "Yeni Sohbet",
                        modifier = Modifier.size(24.dp),
                    )
                }
            }
        }
    }

    if (renderCreateDialog && state.createDialogVisible) {
        CreateChatDialog(
            error = state.createError,
            peerLookup = state.peerLookup,
            onDismiss = onDismissCreate,
            onClearError = onClearCreateError,
            onLookupPeer = onLookupPeer,
            onCreate = onCreateChat,
            onJoinInvite = onJoinInvite,
        )
    }

    if (quickQrScannerOpen) {
        QrScannerDialog(
            onScanned = { raw ->
                quickQrScannerOpen = false
                val trimmed = raw.trim()
                if (trimmed.startsWith("lucide-topic://", ignoreCase = true)) {
                    onJoinInvite(trimmed)
                } else {
                    val cleaned = trimmed.removePrefix("lucide://").trim().lowercase()
                    onCreateChat(ChatKind.CONTACT, cleaned)
                }
            },
            onDismiss = { quickQrScannerOpen = false },
        )
    }

    val selectedForMenu = menuChat
    if (selectedForMenu != null) {
        val peerId = selectedForMenu.accountId?.lowercase()
        val isBlocked = peerId != null && peerId in state.blockedPeers
        AlertDialog(
            onDismissRequest = { menuChat = null },
            containerColor = tokens.surface,
            titleContentColor = tokens.textPrimary,
            textContentColor = tokens.textSecondary,
            shape = RoundedCornerShape(tokens.cardRadius),
            title = {
                Text(
                    text = selectedForMenu.title,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    ChatMenuAction(
                        label = if (selectedForMenu.pinned) "Sabitlemeyi kaldır" else "Sohbeti başa sabitle",
                        onClick = {
                            onToggleChatPin(selectedForMenu.id)
                            menuChat = null
                        },
                    )
                    ChatMenuAction(
                        label = if (selectedForMenu.muted) "Bildirimleri aç" else "Bildirimleri sustur",
                        onClick = {
                            onToggleChatMute(selectedForMenu.id)
                            menuChat = null
                        },
                    )
                    if (selectedForMenu.unreadCount > 0) {
                        ChatMenuAction(
                            label = "Okundu olarak işaretle",
                            onClick = {
                                onMarkChatRead(selectedForMenu.id)
                                menuChat = null
                            },
                        )
                    }
                    ChatMenuAction(
                        label = "Mesaj geçmişini temizle",
                        onClick = {
                            onClearChatHistory(selectedForMenu.id)
                            menuChat = null
                        },
                    )
                    if (selectedForMenu.kind == ChatKind.CONTACT && peerId != null) {
                        ChatMenuAction(
                            label = if (isBlocked) "Kişinin engelini kaldır" else "Kişiyi engelle",
                            destructive = !isBlocked,
                            onClick = {
                                if (isBlocked) onUnblockPeer(peerId) else onBlockPeer(peerId)
                                menuChat = null
                            },
                        )
                    }
                    if (selectedForMenu.kind != ChatKind.SAVED) {
                        ChatMenuAction(
                            label = "Sohbeti sil",
                            destructive = true,
                            onClick = {
                                onDeleteChat(selectedForMenu.id)
                                menuChat = null
                            },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { menuChat = null }) {
                    Text("Kapat", color = tokens.textSecondary)
                }
            },
        )
    }
}

@Composable
private fun ChatMenuAction(
    label: String,
    destructive: Boolean = false,
    onClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 12.dp),
    ) {
        Text(
            text = label,
            color = if (destructive) tokens.error else tokens.textPrimary,
            fontSize = 15.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChatRowItem(
    chat: Chat,
    isOnline: Boolean,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val ttlBadge = remember(chat.ttlSec) {
        when {
            chat.ttlSec <= 0 -> null
            chat.ttlSec >= 86_400 -> "${chat.ttlSec / 86_400}g"
            chat.ttlSec >= 3_600 -> "${chat.ttlSec / 3_600}s"
            chat.ttlSec >= 60 -> "${chat.ttlSec / 60}d"
            else -> "${chat.ttlSec}sn"
        }
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .lucidePressScale(pressed, tokens.style, pressedScale = 0.985f)
            .combinedClickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
                onLongClick = onLongClick,
            )
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LucideAvatar(
            name = chat.title,
            seed = chat.accountId ?: chat.topicId ?: chat.id,
            size = 54.dp,
            iconOverlay = if (chat.kind == ChatKind.SAVED) LucideIcons.Bookmark else null,
            ttlBadge = ttlBadge,
            onlineDot = isOnline && ttlBadge == null,
        )
        Spacer(Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (chat.kind == ChatKind.GROUP) {
                    Icon(
                        imageVector = LucideIcons.Users,
                        contentDescription = null,
                        tint = tokens.textPrimary.copy(alpha = 0.8f),
                        modifier = Modifier.size(14.dp),
                    )
                    Spacer(Modifier.width(5.dp))
                } else if (chat.kind == ChatKind.CHANNEL) {
                    Icon(
                        imageVector = LucideIcons.Megaphone,
                        contentDescription = null,
                        tint = tokens.textPrimary.copy(alpha = 0.8f),
                        modifier = Modifier.size(14.dp),
                    )
                    Spacer(Modifier.width(5.dp))
                }
                Text(
                    text = chat.title,
                    color = tokens.textPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (chat.muted) {
                    Spacer(Modifier.width(5.dp))
                    Icon(
                        imageVector = LucideIcons.BellOff,
                        contentDescription = "Sessiz",
                        tint = tokens.textSecondary.copy(alpha = 0.7f),
                        modifier = Modifier.size(13.dp),
                    )
                }
                Spacer(Modifier.weight(1f))
                chat.lastMessageAt?.let { timestamp ->
                    Text(
                        text = formatChatTime(timestamp),
                        color = tokens.textSecondary,
                        fontSize = 12.sp,
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = chatSubtitle(chat),
                    color = if (chat.lastMessage.isNullOrBlank()) tokens.accent.copy(alpha = 0.85f) else tokens.textSecondary,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (chat.pinned && chat.unreadCount == 0) {
                    Spacer(Modifier.width(8.dp))
                    Icon(
                        imageVector = LucideIcons.Pin,
                        contentDescription = "Sabitli",
                        tint = tokens.textSecondary,
                        modifier = Modifier.size(15.dp),
                    )
                }
                if (chat.unreadCount > 0) {
                    Spacer(Modifier.width(8.dp))
                    Box(
                        modifier = Modifier
                            .widthIn(min = 24.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (chat.muted) Color(0xFF3A495A) else tokens.accent)
                            .padding(horizontal = 8.dp, vertical = 2.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = if (chat.unreadCount > 99999) "99k+" else chat.unreadCount.toString(),
                            color = Color.White,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun EmptyState(folder: ChatFolder, query: String) {
    val tokens = LocalLucideTokens.current
    val (title, subtitle) = when {
        query.isNotBlank() -> "Sonuç bulunamadı" to "\"${query.trim()}\" ile eşleşen sohbet yok."
        folder == ChatFolder.GROUPS -> "Henüz grup yok" to "Sağ alttaki mavi butonla yeni bir şifreli grup oluşturun."
        folder == ChatFolder.CHANNELS -> "Henüz kanal yok" to "Sağ alttaki mavi butonla imzalı bir kanal oluşturun."
        folder == ChatFolder.CONTACTS -> "Henüz kişi yok" to "Account ID, @kullanıcıadı veya QR kod ile kişi ekleyin."
        else -> "Henüz sohbet yok" to "Sağ alttaki mavi butonla ilk P2P sohbetinizi başlatın."
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 32.dp, vertical = 48.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(68.dp)
                .clip(CircleShape)
                .background(tokens.surface),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = when (folder) {
                    ChatFolder.CONTACTS -> LucideIcons.User
                    ChatFolder.GROUPS -> LucideIcons.Users
                    ChatFolder.CHANNELS -> LucideIcons.Megaphone
                    ChatFolder.ALL -> LucideIcons.MessageCircle
                },
                contentDescription = null,
                tint = tokens.accent,
                modifier = Modifier.size(28.dp),
            )
        }
        Spacer(Modifier.height(16.dp))
        Text(
            text = title,
            color = tokens.textPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = subtitle,
            color = tokens.textSecondary,
            fontSize = 13.sp,
            lineHeight = 19.sp,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun CoreErrorState(message: String, onRetry: () -> Unit) {
    val tokens = LocalLucideTokens.current
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(
            imageVector = LucideIcons.Lock,
            contentDescription = null,
            tint = tokens.error,
            modifier = Modifier.size(32.dp),
        )
        Spacer(Modifier.height(12.dp))
        Text(
            text = "Core başlatılamadı",
            color = tokens.textPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = message,
            color = tokens.textSecondary,
            fontSize = 13.sp,
            lineHeight = 19.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(14.dp))
        Button(
            onClick = onRetry,
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = tokens.accent,
                contentColor = Color.White,
            ),
        ) {
            Text("Tekrar Dene", fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
internal fun CreateChatDialog(
    error: String?,
    peerLookup: PeerLookupState,
    onDismiss: () -> Unit,
    onClearError: () -> Unit,
    onLookupPeer: (String) -> Unit,
    onCreate: (ChatKind, String) -> Unit,
    onJoinInvite: (String) -> Unit,
) {
    val tokens = LocalLucideTokens.current
    var kind by remember { mutableStateOf(ChatKind.CONTACT) }
    var inviteMode by remember { mutableStateOf(false) }
    var input by remember { mutableStateOf("") }
    var qrScannerOpen by remember { mutableStateOf(false) }
    val options = listOf(
        ChatKind.CONTACT to "Kişi",
        ChatKind.GROUP to "Grup",
        ChatKind.CHANNEL to "Kanal",
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.imePadding(),
        containerColor = tokens.surface,
        titleContentColor = tokens.textPrimary,
        textContentColor = tokens.textSecondary,
        shape = RoundedCornerShape(22.dp),
        title = {
            Text(
                text = "Yeni Sohbet",
                color = tokens.textPrimary,
                fontSize = 18.sp,
                fontWeight = FontWeight.SemiBold,
            )
        },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    options.forEach { (option, label) ->
                        val selected = !inviteMode && kind == option
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (selected) tokens.accent else tokens.surfaceElevated)
                                .clickable {
                                    kind = option
                                    inviteMode = false
                                    input = ""
                                    onClearError()
                                    onLookupPeer("")
                                }
                                .padding(vertical = 10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = label,
                                color = if (selected) tokens.onAccent else tokens.textSecondary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                    val inviteSelected = inviteMode
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (inviteSelected) tokens.accent else tokens.surfaceElevated)
                            .clickable {
                                inviteMode = true
                                input = ""
                                onClearError()
                                onLookupPeer("")
                            }
                            .padding(vertical = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "Davet",
                            color = if (inviteSelected) tokens.onAccent else tokens.textSecondary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = if (inviteMode) {
                            "Davet kodu"
                        } else {
                            when (kind) {
                                ChatKind.CONTACT -> "Account ID veya @kullanıcıadı"
                                ChatKind.GROUP -> "Grup adı"
                                ChatKind.CHANNEL -> "Kanal adı"
                                ChatKind.SAVED -> ""
                            }
                        },
                        color = tokens.textSecondary,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    if (inviteMode || kind == ChatKind.CONTACT) {
                        Surface(
                            modifier = Modifier
                                .clip(RoundedCornerShape(50))
                                .clickable { qrScannerOpen = true },
                            color = tokens.accent.copy(alpha = 0.14f),
                            shape = RoundedCornerShape(50),
                            border = BorderStroke(1.dp, tokens.accent.copy(alpha = 0.5f)),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(
                                    imageVector = LucideIcons.QrCode,
                                    contentDescription = "QR Tara",
                                    tint = tokens.accent,
                                    modifier = Modifier.size(13.dp),
                                )
                                Spacer(Modifier.width(5.dp))
                                Text(
                                    text = "QR Tara",
                                    color = tokens.accent,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(6.dp))
                OutlinedTextField(
                    value = input,
                    onValueChange = { value ->
                        input = value
                        onClearError()
                        if (!inviteMode && kind == ChatKind.CONTACT) {
                            onLookupPeer(value)
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                    placeholder = {
                        Text(
                            text = if (inviteMode) {
                                "lucide-topic://…"
                            } else {
                                when (kind) {
                                    ChatKind.CONTACT -> "64 hex Account ID veya @kullanıcıadı"
                                    ChatKind.GROUP -> "Örn. Aile"
                                    ChatKind.CHANNEL -> "Örn. Lucide Duyuru"
                                    ChatKind.SAVED -> ""
                                }
                            },
                            color = tokens.textSecondary,
                            fontSize = 13.sp,
                        )
                    },
                    singleLine = true,
                    isError = error != null,
                    shape = RoundedCornerShape(14.dp),
                    textStyle = TextStyle(
                        color = tokens.textPrimary,
                        fontSize = if (!inviteMode && kind == ChatKind.CONTACT) 13.sp else 15.sp,
                        fontFamily = if (!inviteMode && kind == ChatKind.CONTACT) FontFamily.Monospace else FontFamily.SansSerif,
                    ),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedTextColor = tokens.textPrimary,
                        unfocusedTextColor = tokens.textPrimary,
                        focusedBorderColor = tokens.accent,
                        unfocusedBorderColor = tokens.outline,
                        cursorColor = tokens.accent,
                    ),
                )
                if (!inviteMode && kind == ChatKind.CONTACT && error == null) {
                    Spacer(Modifier.height(8.dp))
                    when (peerLookup) {
                        PeerLookupState.Idle -> Text(
                            text = "64 karakter Account ID veya tescilli @kullanıcıadı.",
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                        )
                        is PeerLookupState.Loading -> Text(
                            text = "Kullanıcı adı P2P üzerinden sorgulanıyor…",
                            color = tokens.textSecondary,
                            fontSize = 12.sp,
                        )
                        is PeerLookupState.Found -> Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(tokens.accent),
                            )
                            Spacer(Modifier.width(7.dp))
                            Text(
                                text = peerLookup.displayName?.let { "$it · çevrimiçi" }
                                    ?: "Çevrimiçi · kullanıcı adı ayarlanmamış",
                                color = tokens.accent,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        is PeerLookupState.Offline -> Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(tokens.textSecondary),
                            )
                            Spacer(Modifier.width(7.dp))
                            Text(
                                text = "Çevrimdışı — yine de ekleyebilirsiniz",
                                color = tokens.textSecondary,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
                if (inviteMode && error == null) {
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = "Grup veya kanal davet kodunu yapıştırın; katılınca sohbet otomatik açılır.",
                        color = tokens.textSecondary,
                        fontSize = 11.sp,
                    )
                }
                if (error != null) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = error,
                        color = tokens.error,
                        fontSize = 12.sp,
                        lineHeight = 17.sp,
                    )
                }
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    if (inviteMode) onJoinInvite(input) else onCreate(kind, input)
                },
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = tokens.accent,
                    contentColor = Color.White,
                ),
            ) {
                Icon(
                    imageVector = if (inviteMode) LucideIcons.User else LucideIcons.Plus,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    text = if (inviteMode) "Katıl" else "Oluştur",
                    fontWeight = FontWeight.SemiBold,
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(text = "İptal", color = tokens.textSecondary)
            }
        },
    )

    if (qrScannerOpen) {
        QrScannerDialog(
            onScanned = { raw ->
                qrScannerOpen = false
                val trimmed = raw.trim()
                onClearError()
                if (trimmed.startsWith("lucide-topic://", ignoreCase = true)) {
                    inviteMode = true
                    input = trimmed
                    onLookupPeer("")
                } else {
                    val cleaned = trimmed.removePrefix("lucide://").trim().lowercase()
                    inviteMode = false
                    kind = ChatKind.CONTACT
                    input = cleaned
                    onLookupPeer(cleaned)
                }
            },
            onDismiss = { qrScannerOpen = false },
        )
    }
}

private fun chatSubtitle(chat: Chat): String {
    val last = chat.lastMessage
    if (!last.isNullOrBlank()) return last
    return when (chat.kind) {
        ChatKind.SAVED -> "Cihaz içi şifreli kişisel notlar"
        ChatKind.CONTACT -> "PQ-E2EE sohbet hazır"
        ChatKind.GROUP -> "Şifreli grup · mesaj bekleniyor"
        ChatKind.CHANNEL -> "İmzalı kanal · yayın bekleniyor"
    }
}

private fun formatChatTime(timestampMs: Long): String {
    val now = Calendar.getInstance()
    val then = Calendar.getInstance().apply { timeInMillis = timestampMs }
    val sameDay = now.get(Calendar.YEAR) == then.get(Calendar.YEAR) &&
        now.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)
    val pattern = if (sameDay) "HH:mm" else "dd.MM"
    return SimpleDateFormat(pattern, Locale.getDefault()).format(Date(timestampMs))
}
