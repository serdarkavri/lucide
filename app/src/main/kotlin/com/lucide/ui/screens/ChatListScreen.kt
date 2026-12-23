package com.lucide.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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
import androidx.compose.ui.graphics.vector.ImageVector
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
import com.lucide.ui.components.QrScannerDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucidePalette
import com.lucide.ui.theme.LucideSegmentedPillBar
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideGlassSurface
import com.lucide.ui.theme.lucidePressScale
import com.lucide.viewmodel.AppUiState
import com.lucide.viewmodel.CoreStatus
import com.lucide.viewmodel.PeerLookupState
import com.lucide.viewmodel.visibleChats
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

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
) {
    val filtered = remember(state.chats, state.query, state.folder) { state.visibleChats() }
    val tokens = LocalLucideTokens.current
    var menuChat by remember { mutableStateOf<Chat?>(null) }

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
                    .padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Lucide",
                    color = tokens.textPrimary,
                    fontSize = if (tokens.isClassic) 26.sp else 28.sp,
                    fontWeight = if (tokens.isClassic) FontWeight.Bold else FontWeight.ExtraBold,
                    letterSpacing = if (tokens.isClassic) 0.sp else (-0.5).sp,
                    modifier = Modifier.weight(1f),
                )
                CoreStatusPill(state.core)
                Spacer(Modifier.width(6.dp))
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .then(
                            if (tokens.isClassic) {
                                Modifier.clip(CircleShape)
                            } else {
                                Modifier.lucideGlassSurface(CircleShape, tokens, elevated = true)
                            },
                        )
                        .clickable(onClick = onOpenSettings),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = LucideIcons.Sliders,
                        contentDescription = "Ayarlar",
                        tint = if (tokens.isClassic) tokens.textSecondary else tokens.textPrimary,
                        modifier = Modifier.size(20.dp),
                    )
                }
                Spacer(Modifier.width(8.dp))
            }

            val searchShape = RoundedCornerShape(tokens.pillRadius)
            OutlinedTextField(
                value = state.query,
                onValueChange = onQueryChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .then(
                        if (tokens.isClassic) Modifier
                        else Modifier.lucideGlassSurface(searchShape, tokens, elevated = false),
                    ),
                placeholder = {
                    Text(
                        text = "Sohbet ara",
                        color = tokens.textSecondary,
                        fontSize = 14.sp,
                    )
                },
                leadingIcon = {
                    Icon(
                        imageVector = LucideIcons.Search,
                        contentDescription = null,
                        tint = tokens.textSecondary,
                        modifier = Modifier.size(20.dp),
                    )
                },
                trailingIcon = if (state.query.isNotEmpty()) {
                    {
                        IconButton(onClick = { onQueryChange("") }) {
                            Icon(
                                imageVector = LucideIcons.X,
                                contentDescription = "Aramayı temizle",
                                tint = tokens.textSecondary,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                } else {
                    null
                },
                singleLine = true,
                shape = searchShape,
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
                    focusedContainerColor = Color.Transparent,
                    unfocusedContainerColor = Color.Transparent,
                ),
            )

            Spacer(Modifier.height(10.dp))

            if (tokens.isClassic) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp),
                ) {
                    ChatFolder.entries.forEach { folder ->
                        FolderTab(
                            label = folderLabel(folder),
                            selected = state.folder == folder,
                            onClick = { onFolderSelect(folder) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            } else {
                val folders = ChatFolder.entries
                LucideSegmentedPillBar(
                    labels = folders.map { folderLabel(it) },
                    selectedIndex = folders.indexOf(state.folder).coerceAtLeast(0),
                    onSelect = { idx -> folders.getOrNull(idx)?.let(onFolderSelect) },
                    modifier = Modifier.padding(horizontal = 16.dp),
                )
            }

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .navigationBarsPadding(),
            ) {
                when (val core = state.core) {
                    CoreStatus.Loading -> Column(
                        modifier = Modifier.fillMaxSize(),
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(24.dp),
                            color = LucidePalette.Accent,
                            strokeWidth = 2.dp,
                        )
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = "Core başlatılıyor…",
                            color = LucidePalette.TextSecondary,
                            fontSize = 13.sp,
                        )
                    }
                    is CoreStatus.Error -> CoreErrorState(
                        message = core.message,
                        onRetry = onRetryCore,
                    )
                    is CoreStatus.Ready -> {
                        if (filtered.isEmpty()) {
                            EmptyState(folder = state.folder, query = state.query)
                        } else {
                            LazyColumn(
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = PaddingValues(
                                    start = 12.dp,
                                    end = 12.dp,
                                    top = 8.dp,
                                    bottom = 96.dp,
                                ),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                items(filtered, key = { it.id }) { chat ->
                                    ChatRow(
                                        chat = chat,
                                        onClick = { onOpenChat(chat.id) },
                                        onLongPress = { menuChat = chat },
                                    )
                                }
                            }
                        }
                    }
                }

                val fabShape = RoundedCornerShape(tokens.fabRadius)
                FloatingActionButton(
                    onClick = onOpenCreate,
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(20.dp)
                        .then(
                            if (tokens.useGlassChrome) {
                                Modifier.border(1.dp, Color.White.copy(alpha = 0.28f), fabShape)
                            } else {
                                Modifier
                            },
                        ),
                    containerColor = tokens.accent,
                    contentColor = tokens.onAccent,
                    shape = fabShape,
                ) {
                    Icon(
                        imageVector = LucideIcons.Plus,
                        contentDescription = "Yeni sohbet, grup veya kanal ekle",
                        modifier = Modifier.size(26.dp),
                    )
                }
            }
        }
    }

    menuChat?.let { target ->
        AlertDialog(
            onDismissRequest = { menuChat = null },
            containerColor = tokens.surface,
            title = {
                Text(
                    text = target.title,
                    color = tokens.textPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    TextButton(
                        onClick = {
                            onToggleChatPin(target.id)
                            menuChat = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = if (target.pinned) "Sabitlemeyi kaldır" else "Sohbeti başa sabitle",
                            color = tokens.textPrimary,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    TextButton(
                        onClick = {
                            onToggleChatMute(target.id)
                            menuChat = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = if (target.muted) "Bildirim sesini aç" else "Bildirimleri sessize al",
                            color = tokens.textPrimary,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (target.unreadCount > 0) {
                        TextButton(
                            onClick = {
                                onMarkChatRead(target.id)
                                menuChat = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = "Okundu olarak işaretle",
                                color = tokens.accent,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                    TextButton(
                        onClick = {
                            onClearChatHistory(target.id)
                            menuChat = null
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = "Mesaj geçmişini temizle",
                            color = tokens.textPrimary,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    val peerId = target.accountId
                    if (target.kind == ChatKind.CONTACT && !peerId.isNullOrBlank()) {
                        val isBlocked = peerId.lowercase() in state.blockedPeers
                        TextButton(
                            onClick = {
                                if (isBlocked) onUnblockPeer(peerId) else onBlockPeer(peerId)
                                menuChat = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = if (isBlocked) "Kişinin engelini kaldır" else "Kişiyi engelle",
                                color = if (isBlocked) tokens.accent else tokens.error,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                    if (target.kind != ChatKind.SAVED) {
                        TextButton(
                            onClick = {
                                onDeleteChat(target.id)
                                menuChat = null
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = "Sohbeti sil",
                                color = tokens.error,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }
            },
            confirmButton = {},
            dismissButton = {
                TextButton(onClick = { menuChat = null }) {
                    Text("Kapat", color = tokens.textSecondary)
                }
            },
        )
    }

    if (state.createDialogVisible) {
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
}

@Composable
private fun CoreStatusPill(core: CoreStatus) {
    val tokens = LocalLucideTokens.current
    val dotColor = when (core) {
        CoreStatus.Loading -> tokens.textSecondary
        is CoreStatus.Ready -> tokens.accent
        is CoreStatus.Error -> tokens.error
    }
    val label = when (core) {
        CoreStatus.Loading -> "…"
        is CoreStatus.Ready -> core.health
        is CoreStatus.Error -> "hata"
    }
    Row(
        modifier = Modifier
            .lucideGlassSurface(RoundedCornerShape(50), tokens, elevated = true)
            .padding(horizontal = 11.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Spacer(Modifier.width(6.dp))
        Text(
            text = label,
            color = if (core is CoreStatus.Error) tokens.error else tokens.textSecondary,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            fontFamily = if (core is CoreStatus.Ready) FontFamily.Monospace else FontFamily.SansSerif,
        )
    }
}

@Composable
private fun FolderTab(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .clickable(onClick = onClick)
            .padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = label,
            color = if (selected) LucidePalette.Accent else LucidePalette.TextSecondary,
            fontSize = 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
        )
        Spacer(Modifier.height(4.dp))
        Box(
            modifier = Modifier
                .width(22.dp)
                .height(2.dp)
                .clip(RoundedCornerShape(1.dp))
                .background(if (selected) LucidePalette.Accent else Color.Transparent),
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChatRow(
    chat: Chat,
    onClick: () -> Unit,
    onLongPress: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val cardShape = RoundedCornerShape(tokens.cardRadius)
    val avatarShape = if (tokens.isExpressive || tokens.isExpressivePlus) {
        RoundedCornerShape(16.dp)
    } else {
        CircleShape
    }
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .lucidePressScale(pressed, tokens.style)
            .lucideGlassSurface(shape = cardShape, tokens = tokens, elevated = false)
            .combinedClickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
                onLongClick = onLongPress,
            ),
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(avatarShape)
                    .background(if (tokens.isClassic) tokens.surfaceVariant else tokens.accentContainer)
                    .then(
                        if (tokens.useGlassChrome) {
                            Modifier.border(0.8.dp, tokens.accent.copy(alpha = 0.35f), avatarShape)
                        } else {
                            Modifier
                        },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = chatIcon(chat.kind),
                    contentDescription = null,
                    tint = tokens.accent,
                    modifier = Modifier.size(22.dp),
                )
            }
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = chat.title,
                        color = tokens.textPrimary,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    chat.lastMessageAt?.let { timestamp ->
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = formatChatTime(timestamp),
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                        )
                    }
                }
                Spacer(Modifier.height(3.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = chatSubtitle(chat),
                        color = tokens.textSecondary,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    if (chat.pinned) {
                        Spacer(Modifier.width(6.dp))
                        Icon(
                            imageVector = LucideIcons.Pin,
                            contentDescription = "Sabitli",
                            tint = tokens.accent,
                            modifier = Modifier.size(13.dp),
                        )
                    }
                    if (chat.muted) {
                        Spacer(Modifier.width(5.dp))
                        Text(
                            text = "sessiz",
                            color = tokens.textSecondary,
                            fontSize = 10.sp,
                        )
                    }
                }
            }
            if (chat.unreadCount > 0) {
                Spacer(Modifier.width(8.dp))
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(50))
                        .background(if (chat.muted) tokens.surfaceVariant else tokens.accent)
                        .padding(horizontal = 8.dp, vertical = 3.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = if (chat.unreadCount > 99) "99+" else chat.unreadCount.toString(),
                        color = if (chat.muted) tokens.textSecondary else tokens.onAccent,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            } else {
                Icon(
                    imageVector = LucideIcons.ChevronRight,
                    contentDescription = null,
                    tint = tokens.textSecondary,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
private fun EmptyState(folder: ChatFolder, query: String) {
    val (title, subtitle) = when {
        query.isNotBlank() -> "Sonuç bulunamadı" to "\"${query.trim()}\" ile eşleşen sohbet yok."
        folder == ChatFolder.GROUPS -> "Henüz grup yok" to "Sağ alttaki + butonuyla grup adı girip yeni bir grup oluşturun."
        folder == ChatFolder.CHANNELS -> "Henüz kanal yok" to "Sağ alttaki + butonuyla kanal adı girip yeni bir kanal oluşturun."
        folder == ChatFolder.CONTACTS -> "Henüz kişi yok" to "Sağ alttaki + butonuyla bir Account ID girerek kişi ekleyin."
        else -> "Henüz sohbet yok" to "Sağ alttaki + butonuyla yeni bir sohbet başlatın."
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(68.dp)
                .clip(CircleShape)
                .background(LucidePalette.Surface),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = when (folder) {
                    ChatFolder.CONTACTS -> LucideIcons.User
                    ChatFolder.GROUPS -> LucideIcons.Users
                    ChatFolder.CHANNELS -> LucideIcons.Megaphone
                    ChatFolder.ALL -> LucideIcons.Search
                },
                contentDescription = null,
                tint = LucidePalette.TextSecondary,
                modifier = Modifier.size(28.dp),
            )
        }
        Spacer(Modifier.height(16.dp))
        Text(
            text = title,
            color = LucidePalette.TextPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = subtitle,
            color = LucidePalette.TextSecondary,
            fontSize = 13.sp,
            lineHeight = 19.sp,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun CoreErrorState(message: String, onRetry: () -> Unit) {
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
            tint = LucidePalette.Error,
            modifier = Modifier.size(32.dp),
        )
        Spacer(Modifier.height(12.dp))
        Text(
            text = "Core başlatılamadı",
            color = LucidePalette.TextPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = message,
            color = LucidePalette.TextSecondary,
            fontSize = 13.sp,
            lineHeight = 19.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(14.dp))
        Button(onClick = onRetry, shape = RoundedCornerShape(12.dp)) {
            Text("Tekrar Dene", fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun CreateChatDialog(
    error: String?,
    peerLookup: PeerLookupState,
    onDismiss: () -> Unit,
    onClearError: () -> Unit,
    onLookupPeer: (String) -> Unit,
    onCreate: (ChatKind, String) -> Unit,
    onJoinInvite: (String) -> Unit,
) {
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
        containerColor = LucidePalette.Surface,
        titleContentColor = LucidePalette.TextPrimary,
        textContentColor = LucidePalette.TextSecondary,
        shape = RoundedCornerShape(20.dp),
        title = {
            Text(
                text = "Yeni Sohbet",
                color = LucidePalette.TextPrimary,
                fontSize = 18.sp,
                fontWeight = FontWeight.SemiBold,
            )
        },
        text = {
            Column(modifier = Modifier.fillMaxWidth()) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    options.forEach { (option, label) ->
                        val selected = !inviteMode && kind == option
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .clip(RoundedCornerShape(10.dp))
                                .background(if (selected) LucidePalette.Accent else LucidePalette.SurfaceVariant)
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
                                color = if (selected) LucidePalette.OnAccent else LucidePalette.TextSecondary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                    val inviteSelected = inviteMode
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (inviteSelected) LucidePalette.Accent else LucidePalette.SurfaceVariant)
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
                            color = if (inviteSelected) LucidePalette.OnAccent else LucidePalette.TextSecondary,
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
                        color = LucidePalette.TextSecondary,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    if (inviteMode || kind == ChatKind.CONTACT) {
                        Surface(
                            modifier = Modifier
                                .clip(RoundedCornerShape(50))
                                .clickable { qrScannerOpen = true },
                            color = LucidePalette.Accent.copy(alpha = 0.14f),
                            shape = RoundedCornerShape(50),
                            border = BorderStroke(1.dp, LucidePalette.Accent.copy(alpha = 0.5f)),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(
                                    imageVector = LucideIcons.QrCode,
                                    contentDescription = "QR Tara",
                                    tint = LucidePalette.Accent,
                                    modifier = Modifier.size(13.dp),
                                )
                                Spacer(Modifier.width(5.dp))
                                Text(
                                    text = "QR Tara",
                                    color = LucidePalette.Accent,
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
                            color = LucidePalette.TextSecondary,
                            fontSize = 13.sp,
                        )
                    },
                    singleLine = true,
                    isError = error != null,
                    shape = RoundedCornerShape(12.dp),
                    textStyle = TextStyle(
                        color = LucidePalette.TextPrimary,
                        fontSize = if (!inviteMode && kind == ChatKind.CONTACT) 13.sp else 15.sp,
                        fontFamily = if (!inviteMode && kind == ChatKind.CONTACT) FontFamily.Monospace else FontFamily.SansSerif,
                    ),
                )
                if (!inviteMode && kind == ChatKind.CONTACT && error == null) {
                    Spacer(Modifier.height(8.dp))
                    when (peerLookup) {
                        PeerLookupState.Idle -> Text(
                            text = "64 karakter Account ID veya tescilli @kullanıcıadı.",
                            color = LucidePalette.TextSecondary,
                            fontSize = 11.sp,
                        )
                        is PeerLookupState.Loading -> Text(
                            text = "Kullanıcı adı P2P üzerinden sorgulanıyor…",
                            color = LucidePalette.TextSecondary,
                            fontSize = 12.sp,
                        )
                        is PeerLookupState.Found -> Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(LucidePalette.Accent),
                            )
                            Spacer(Modifier.width(7.dp))
                            Text(
                                text = peerLookup.displayName?.let { "$it · çevrimiçi" }
                                    ?: "Çevrimiçi · kullanıcı adı ayarlanmamış",
                                color = LucidePalette.Accent,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        is PeerLookupState.Offline -> Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(LucidePalette.TextSecondary),
                            )
                            Spacer(Modifier.width(7.dp))
                            Text(
                                text = "Çevrimdışı — yine de ekleyebilirsiniz",
                                color = LucidePalette.TextSecondary,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
                if (inviteMode && error == null) {
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = "Grup veya kanal davet kodunu yapıştırın; katılınca sohbet otomatik açılır.",
                        color = LucidePalette.TextSecondary,
                        fontSize = 11.sp,
                    )
                }
                if (error != null) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = error,
                        color = LucidePalette.Error,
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
                Text(text = "İptal", color = LucidePalette.TextSecondary)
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

private fun folderLabel(folder: ChatFolder): String = when (folder) {
    ChatFolder.ALL -> "Tümü"
    ChatFolder.CONTACTS -> "Kişiler"
    ChatFolder.GROUPS -> "Gruplar"
    ChatFolder.CHANNELS -> "Kanallar"
}

private fun chatIcon(kind: ChatKind): ImageVector = when (kind) {
    ChatKind.SAVED -> LucideIcons.Bookmark
    ChatKind.CONTACT -> LucideIcons.User
    ChatKind.GROUP -> LucideIcons.Users
    ChatKind.CHANNEL -> LucideIcons.Megaphone
}

private fun chatSubtitle(chat: Chat): String {
    val last = chat.lastMessage
    if (!last.isNullOrBlank()) return last
    return when (chat.kind) {
        ChatKind.SAVED -> "Kendi Account ID'nize kayıtlı notlar"
        ChatKind.CONTACT -> "Kişi · Account ID ile eklendi"
        ChatKind.GROUP -> "Grup · henüz mesaj yok"
        ChatKind.CHANNEL -> "Kanal · henüz mesaj yok"
    }
}

private fun formatChatTime(timestampMs: Long): String {
    val now = Calendar.getInstance()
    val then = Calendar.getInstance().apply { timeInMillis = timestampMs }
    val sameDay = now.get(Calendar.YEAR) == then.get(Calendar.YEAR) &&
        now.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)
    val pattern = if (sameDay) "HH:mm" else "dd.MM.yy"
    return SimpleDateFormat(pattern, Locale.getDefault()).format(Date(timestampMs))
}
