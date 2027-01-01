package com.lucide.ui.screens

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.data.Chat
import com.lucide.data.ChatKind
import com.lucide.ui.components.QrCodeDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideAvatar
import com.lucide.ui.theme.LucideCategoryIcon
import com.lucide.ui.theme.LucideGroupedCard
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucideSearchPill
import com.lucide.ui.theme.LucideSectionDivider
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideBouncyClick
import com.lucide.ui.theme.lucideInteractiveScale
import com.lucide.viewmodel.AppUiState
import com.lucide.viewmodel.CoreStatus
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

/**
 * Nagram X referansindaki Kisiler sekmesi:
 * Ust baslik + siralama dugmesi, kapsul arama, ust aksiyon karti
 * ("Arkadaşlarını Davet Et", "Yeni Grup veya Kanal") ve gruplanmis kisi listesi + yuzen mavi FAB.
 */
@Composable
fun ContactsScreen(
    state: AppUiState,
    onOpenChat: (String) -> Unit,
    onOpenCreate: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val clipboard = LocalClipboardManager.current
    var searchQuery by remember { mutableStateOf("") }
    var sortByLastSeen by remember { mutableStateOf(true) }
    var inviteQrVisible by remember { mutableStateOf(false) }

    val ownAccountId = (state.core as? CoreStatus.Ready)?.accountId
    val contacts = remember(state.chats, searchQuery, sortByLastSeen, state.onlinePeers, state.lastSeenPeers) {
        val q = searchQuery.trim().lowercase()
        val raw = state.chats.filter { chat ->
            chat.kind == ChatKind.CONTACT && (
                q.isEmpty() ||
                    chat.title.lowercase().contains(q) ||
                    chat.accountId?.lowercase()?.contains(q) == true
                )
        }
        if (sortByLastSeen) {
            raw.sortedWith(
                compareByDescending<Chat> { chat ->
                    chat.accountId?.lowercase()?.let { it in state.onlinePeers } == true
                }.thenByDescending { chat ->
                    val peerKey = chat.accountId?.lowercase()
                    peerKey?.let { state.lastSeenPeers[it] } ?: chat.lastMessageAt ?: chat.createdAt
                },
            )
        } else {
            raw.sortedBy { it.title.lowercase() }
        }
    }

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
            val sortRotation by animateFloatAsState(
                targetValue = if (sortByLastSeen) 0f else 180f,
                animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
                label = "contactsSortRotation",
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 20.dp, end = 10.dp, top = 12.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Kişiler",
                    color = tokens.textPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = { sortByLastSeen = !sortByLastSeen }) {
                    Icon(
                        imageVector = LucideIcons.SortLines,
                        contentDescription = "Sıralamayı değiştir",
                        tint = if (sortByLastSeen) tokens.textPrimary else tokens.accent,
                        modifier = Modifier
                            .size(22.dp)
                            .graphicsLayer { rotationZ = sortRotation },
                    )
                }
            }

            LucideSearchPill(
                query = searchQuery,
                placeholder = "Kişileri Ara",
                onQueryChange = { searchQuery = it },
                modifier = Modifier.padding(horizontal = 16.dp),
            )

            Spacer(Modifier.height(14.dp))

            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 124.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                item(key = "contact_actions") {
                    LucideGroupedCard {
                        ContactQuickActionRow(
                            icon = LucideIcons.UserPlus,
                            iconBg = Color(0xFF2FA0F6),
                            title = "Arkadaşlarını Davet Et",
                            onClick = {
                                if (!ownAccountId.isNullOrBlank()) {
                                    inviteQrVisible = true
                                } else {
                                    onOpenCreate()
                                }
                            },
                        )
                        LucideSectionDivider(startIndent = 66.dp)
                        ContactQuickActionRow(
                            icon = LucideIcons.Users,
                            iconBg = Color(0xFF34C759),
                            title = "Yeni Grup veya Kanal",
                            onClick = onOpenCreate,
                        )
                    }
                }

                item(key = "contacts_group") {
                    LucideGroupedCard {
                        Text(
                            text = if (sortByLastSeen) {
                                "Son görülme zamanına göre sıralandı"
                            } else {
                                "Alfabetik sıraya göre sıralandı"
                            },
                            color = tokens.accent,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 8.dp),
                        )

                        if (contacts.isEmpty()) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 20.dp, vertical = 28.dp),
                                horizontalAlignment = Alignment.CenterHorizontally,
                            ) {
                                Text(
                                    text = if (searchQuery.isBlank()) "Henüz kişi eklenmedi" else "Eşleşen kişi bulunamadı",
                                    color = tokens.textPrimary,
                                    fontSize = 15.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(4.dp))
                                Text(
                                    text = "Account ID, @kullanıcıadı veya QR kod ile P2P kişi ekleyebilirsiniz.",
                                    color = tokens.textSecondary,
                                    fontSize = 13.sp,
                                )
                            }
                        } else {
                            contacts.forEachIndexed { idx, chat ->
                                val peerKey = chat.accountId?.lowercase()
                                val isOnline = peerKey != null && peerKey in state.onlinePeers
                                val lastSeenMs = peerKey?.let { state.lastSeenPeers[it] } ?: chat.lastMessageAt
                                ContactListRow(
                                    chat = chat,
                                    isOnline = isOnline,
                                    lastSeenMs = lastSeenMs,
                                    onClick = { onOpenChat(chat.id) },
                                )
                                if (idx < contacts.lastIndex) {
                                    LucideSectionDivider(startIndent = 72.dp)
                                }
                            }
                            Spacer(Modifier.height(6.dp))
                        }
                    }
                }
            }
        }

        val fabInteraction = remember { MutableInteractionSource() }
        FloatingActionButton(
            onClick = onOpenCreate,
            interactionSource = fabInteraction,
            shape = CircleShape,
            containerColor = tokens.accent,
            contentColor = Color.White,
            elevation = FloatingActionButtonDefaults.elevation(defaultElevation = 4.dp),
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .navigationBarsPadding()
                .padding(end = 20.dp, bottom = 92.dp)
                .size(56.dp)
                .lucideInteractiveScale(fabInteraction, pressedScale = 0.88f),
        ) {
            Icon(
                imageVector = LucideIcons.UserPlus,
                contentDescription = "Yeni Kişi Ekle",
                modifier = Modifier.size(24.dp),
            )
        }
    }

    if (inviteQrVisible && !ownAccountId.isNullOrBlank()) {
        QrCodeDialog(
            title = "Arkadaşlarını Davet Et",
            subtitle = "Account ID QR kodunu okutarak telefon numarasız P2P sohbet başlatın.",
            payload = ownAccountId,
            onCopy = { clipboard.setText(AnnotatedString(ownAccountId)) },
            onDismiss = { inviteQrVisible = false },
        )
    }
}

@Composable
private fun ContactQuickActionRow(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    iconBg: Color,
    title: String,
    onClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .lucideBouncyClick(pressedScale = 0.975f, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LucideCategoryIcon(icon = icon, containerColor = iconBg, size = 36.dp)
        Spacer(Modifier.width(14.dp))
        Text(
            text = title,
            color = tokens.textPrimary,
            fontSize = 16.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun ContactListRow(
    chat: Chat,
    isOnline: Boolean,
    lastSeenMs: Long?,
    onClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .lucideBouncyClick(pressedScale = 0.975f, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LucideAvatar(
            name = chat.title,
            seed = chat.accountId ?: chat.id,
            size = 46.dp,
            onlineDot = isOnline,
        )
        Spacer(Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = chat.title,
                color = tokens.textPrimary,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                text = when {
                    isOnline -> "çevrimiçi"
                    lastSeenMs != null -> formatContactLastSeen(lastSeenMs)
                    else -> "P2P kişi · PQ-E2EE"
                },
                color = if (isOnline) tokens.accent else tokens.textSecondary,
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Icon(
            imageVector = LucideIcons.ArrowLeftRight,
            contentDescription = "P2P Doğrudan Eş",
            tint = tokens.textSecondary.copy(alpha = 0.65f),
            modifier = Modifier.size(18.dp),
        )
    }
}

private fun formatContactLastSeen(timestampMs: Long): String {
    val now = Calendar.getInstance()
    val then = Calendar.getInstance().apply { timeInMillis = timestampMs }
    val sameDay = now.get(Calendar.YEAR) == then.get(Calendar.YEAR) &&
        now.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)
    val timeFmt = SimpleDateFormat("HH:mm", Locale("tr", "TR"))
    return if (sameDay) {
        "son görülme bugün ${timeFmt.format(Date(timestampMs))}"
    } else {
        val dateFmt = SimpleDateFormat("dd MMM", Locale("tr", "TR"))
        "son görülme ${dateFmt.format(Date(timestampMs))} saat ${timeFmt.format(Date(timestampMs))}"
    }
}
