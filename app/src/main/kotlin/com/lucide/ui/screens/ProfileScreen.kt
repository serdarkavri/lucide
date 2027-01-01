package com.lucide.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.data.LocalChatStore
import com.lucide.ui.components.QrCodeDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideAvatar
import com.lucide.ui.theme.LucideGroupedCard
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucidePillTabStrip
import com.lucide.ui.theme.LucideSectionDivider
import com.lucide.ui.theme.PillTabItem
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideBouncyClick
import com.lucide.ui.theme.lucideGlassSurface
import com.lucide.viewmodel.AppUiState
import com.lucide.viewmodel.CoreStatus
import kotlinx.coroutines.delay
import uniffi.lucide_core.TransportMode

/**
 * Nagram X referansindaki Profil sekmesi:
 * Sol ust QR, sag ust ⋮ menu, buyuk merkezi avatar + ad + yildiz + cevrimici,
 * 3 aksiyon karti ("QR Paylaş", "Bilgiyi Düzenle", "Ayarlar"),
 * gruplanmis bilgi karti ve "Kayıtlı Notlar | Paylaşılan Medya" kapsul sekmeleri.
 */
@Composable
fun ProfileScreen(
    state: AppUiState,
    onSaveDisplayName: (String) -> Unit,
    onOpenSettings: () -> Unit,
    onOpenChat: (String) -> Unit,
    onShowOnboarding: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val clipboard = LocalClipboardManager.current
    val ready = state.core as? CoreStatus.Ready
    val accountId = ready?.accountId.orEmpty()
    val shownName = state.displayName.ifBlank {
        state.registeredUsername?.let { "@$it" } ?: "Lucide"
    }

    var qrVisible by remember { mutableStateOf(false) }
    var editNameVisible by remember { mutableStateOf(false) }
    var nameDraft by remember(state.displayName) { mutableStateOf(state.displayName) }
    var menuExpanded by remember { mutableStateOf(false) }
    var copiedNotice by remember { mutableStateOf(false) }
    var selectedSection by remember { mutableIntStateOf(0) }

    LaunchedEffect(copiedNotice) {
        if (copiedNotice) {
            delay(1800)
            copiedNotice = false
        }
    }

    val savedMessages = remember(state.messages) {
        state.messages
            .filter { it.chatId == LocalChatStore.SAVED_CHAT_ID }
            .sortedByDescending { it.timestampMs }
            .take(15)
    }
    val sharedMedia = remember(state.messages) {
        state.messages
            .filter { !it.attachmentPath.isNullOrBlank() }
            .sortedByDescending { it.timestampMs }
            .take(20)
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .lucideAmbientBackdrop(tokens)
            .statusBarsPadding(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 112.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        item(key = "profile_topbar") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(
                    onClick = { if (accountId.isNotBlank()) qrVisible = true },
                ) {
                    Icon(
                        imageVector = LucideIcons.QrCode,
                        contentDescription = "Account ID QR",
                        tint = tokens.textPrimary,
                        modifier = Modifier.size(24.dp),
                    )
                }
                Box {
                    IconButton(onClick = { menuExpanded = true }) {
                        Icon(
                            imageVector = LucideIcons.MoreVertical,
                            contentDescription = "Profil menüsü",
                            tint = tokens.textPrimary,
                            modifier = Modifier.size(22.dp),
                        )
                    }
                    DropdownMenu(
                        expanded = menuExpanded,
                        onDismissRequest = { menuExpanded = false },
                        modifier = Modifier.background(tokens.surfaceElevated),
                    ) {
                        DropdownMenuItem(
                            text = { Text("Account ID Kopyala", color = tokens.textPrimary) },
                            onClick = {
                                menuExpanded = false
                                if (accountId.isNotBlank()) {
                                    clipboard.setText(AnnotatedString(accountId))
                                    copiedNotice = true
                                }
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("Görünen Adı Düzenle", color = tokens.textPrimary) },
                            onClick = {
                                menuExpanded = false
                                editNameVisible = true
                            },
                        )
                        DropdownMenuItem(
                            text = { Text("12 Kelime / Kimlik Ekranı", color = tokens.textPrimary) },
                            onClick = {
                                menuExpanded = false
                                onShowOnboarding()
                            },
                        )
                    }
                }
            }
        }

        item(key = "profile_header") {
            LucideAvatar(
                name = shownName,
                seed = accountId.ifBlank { shownName },
                size = 96.dp,
                preferCoral = true,
                modifier = Modifier.clickable { editNameVisible = true },
            )
            Spacer(Modifier.height(14.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                Text(
                    text = shownName,
                    color = tokens.textPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.width(6.dp))
                Icon(
                    imageVector = LucideIcons.Star,
                    contentDescription = "PQ-E2EE",
                    tint = tokens.accent,
                    modifier = Modifier.size(18.dp),
                )
            }
            Spacer(Modifier.height(4.dp))
            Text(
                text = when {
                    copiedNotice -> "Account ID panoya kopyalandı"
                    ready != null -> "çevrimiçi"
                    state.core is CoreStatus.Loading -> "bağlanıyor…"
                    else -> "çevrimdışı"
                },
                color = if (copiedNotice) tokens.accent else tokens.textSecondary,
                fontSize = 14.sp,
            )
            Spacer(Modifier.height(18.dp))
        }

        item(key = "profile_action_cards") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                ProfileActionTile(
                    icon = LucideIcons.QrCode,
                    label = "QR Paylaş",
                    onClick = { if (accountId.isNotBlank()) qrVisible = true },
                    modifier = Modifier.weight(1f),
                )
                ProfileActionTile(
                    icon = LucideIcons.Pencil,
                    label = "Bilgiyi Düzenle",
                    onClick = { editNameVisible = true },
                    modifier = Modifier.weight(1f),
                )
                ProfileActionTile(
                    icon = LucideIcons.Settings,
                    label = "Ayarlar",
                    onClick = onOpenSettings,
                    modifier = Modifier.weight(1f),
                )
            }
            Spacer(Modifier.height(16.dp))
        }

        item(key = "profile_info_card") {
            LucideGroupedCard {
                ProfileInfoRow(
                    value = state.registeredUsername?.let { "@$it" } ?: "Tescil edilmedi",
                    label = "Kullanıcı Adı",
                    valueColor = if (state.registeredUsername != null) tokens.accent else tokens.textPrimary,
                    onClick = onOpenSettings,
                )
                LucideSectionDivider(startIndent = 18.dp)
                ProfileInfoRow(
                    value = "#Lucide · PQ-Hibrit E2EE",
                    label = "Hakkında",
                    valueColor = tokens.accent,
                    onClick = onOpenSettings,
                )
                LucideSectionDivider(startIndent = 18.dp)
                ProfileInfoRow(
                    value = if (accountId.isNotBlank()) LocalChatStore.shortAccountId(accountId) else "Hazırlanıyor…",
                    label = if (state.transportMode == TransportMode.RELAY_ONLY) {
                        "Account ID · RelayOnly (IP gizli)"
                    } else {
                        "Account ID · Doğrudan P2P (iroh)"
                    },
                    mono = true,
                    onClick = {
                        if (accountId.isNotBlank()) {
                            clipboard.setText(AnnotatedString(accountId))
                            copiedNotice = true
                        }
                    },
                )
            }
            Spacer(Modifier.height(18.dp))
        }

        item(key = "profile_tabs") {
            LucidePillTabStrip(
                items = listOf(
                    PillTabItem("Kayıtlı Notlar", savedMessages.size),
                    PillTabItem("Paylaşılan Medya", sharedMedia.size),
                ),
                selectedIndex = selectedSection,
                onSelect = { selectedSection = it },
                modifier = Modifier.fillMaxWidth(0.86f),
            )
            Spacer(Modifier.height(20.dp))
        }

        item(key = "profile_section_content") {
            AnimatedContent(
                targetState = selectedSection,
                transitionSpec = {
                    val forward = targetState >= initialState
                    (slideInHorizontally(
                        animationSpec = tween(220, easing = FastOutSlowInEasing),
                        initialOffsetX = { w -> if (forward) w / 7 else -w / 7 },
                    ) + fadeIn(tween(180))) togetherWith (slideOutHorizontally(
                        animationSpec = tween(190, easing = FastOutSlowInEasing),
                        targetOffsetX = { w -> if (forward) -w / 7 else w / 7 },
                    ) + fadeOut(tween(140)))
                },
                label = "profileSectionTransition",
            ) { sectionIdx ->
                Column(modifier = Modifier.fillMaxWidth()) {
                    if (sectionIdx == 0) {
                        if (savedMessages.isEmpty()) {
                            ProfileEmptySection(
                                title = "Henüz kayıtlı not yok…",
                                subtitle = "Cihaz içi şifreli Kayıtlı Mesajlar alanına notlarınızı ve dosyalarınızı ekleyin.",
                                ctaLabel = "Not ekle",
                                ctaIcon = LucideIcons.Bookmark,
                                onCta = { onOpenChat(LocalChatStore.SAVED_CHAT_ID) },
                            )
                        } else {
                            savedMessages.forEach { msg ->
                                LucideGroupedCard(
                                    modifier = Modifier
                                        .padding(bottom = 10.dp)
                                        .lucideBouncyClick(pressedScale = 0.98f) {
                                            onOpenChat(LocalChatStore.SAVED_CHAT_ID)
                                        },
                                ) {
                                    Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
                                        Text(
                                            text = msg.body.ifBlank { msg.attachmentName ?: "Ek dosya" },
                                            color = tokens.textPrimary,
                                            fontSize = 15.sp,
                                            maxLines = 2,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Spacer(Modifier.height(4.dp))
                                        Text(
                                            text = "Kayıtlı Mesajlar · Şifreli",
                                            color = tokens.textSecondary,
                                            fontSize = 12.sp,
                                        )
                                    }
                                }
                            }
                        }
                    } else {
                        if (sharedMedia.isEmpty()) {
                            ProfileEmptySection(
                                title = "Henüz medya yok…",
                                subtitle = "Sohbetlerde paylaştığınız şifreli fotoğraf, sesli not ve dosyalar burada görünür.",
                                ctaLabel = "Notlara git",
                                ctaIcon = LucideIcons.Camera,
                                onCta = { onOpenChat(LocalChatStore.SAVED_CHAT_ID) },
                            )
                        } else {
                            sharedMedia.forEach { msg ->
                                LucideGroupedCard(
                                    modifier = Modifier
                                        .padding(bottom = 10.dp)
                                        .lucideBouncyClick(pressedScale = 0.98f) { onOpenChat(msg.chatId) },
                                ) {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 16.dp, vertical = 12.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Icon(
                                            imageVector = if (msg.voiceDurationMs > 0) LucideIcons.Mic else LucideIcons.FileText,
                                            contentDescription = null,
                                            tint = tokens.accent,
                                            modifier = Modifier.size(20.dp),
                                        )
                                        Spacer(Modifier.width(12.dp))
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(
                                                text = msg.attachmentName ?: "Şifreli Medya",
                                                color = tokens.textPrimary,
                                                fontSize = 14.sp,
                                                fontWeight = FontWeight.Medium,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            Text(
                                                text = "Diskte şifreli · PQ-E2EE",
                                                color = tokens.textSecondary,
                                                fontSize = 12.sp,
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
    }

    if (qrVisible && accountId.isNotBlank()) {
        QrCodeDialog(
            title = "Lucide Account ID",
            subtitle = "Telefon numarası olmadan doğrudan P2P bağlantı için okutun.",
            payload = accountId,
            onCopy = {
                clipboard.setText(AnnotatedString(accountId))
                copiedNotice = true
            },
            onDismiss = { qrVisible = false },
        )
    }

    if (editNameVisible) {
        AlertDialog(
            onDismissRequest = { editNameVisible = false },
            containerColor = tokens.surface,
            titleContentColor = tokens.textPrimary,
            textContentColor = tokens.textSecondary,
            title = { Text("Bilgiyi Düzenle", fontWeight = FontWeight.Bold) },
            text = {
                Column {
                    Text(
                        text = "Görünen adınız merkezi sunucu olmadan imzalı P2P zarflarıyla eşlere iletilir.",
                        fontSize = 13.sp,
                        color = tokens.textSecondary,
                    )
                    Spacer(Modifier.height(12.dp))
                    OutlinedTextField(
                        value = nameDraft,
                        onValueChange = { if (it.length <= 24) nameDraft = it },
                        singleLine = true,
                        placeholder = { Text("Örn. Serdar", color = tokens.textSecondary) },
                        shape = RoundedCornerShape(14.dp),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedTextColor = tokens.textPrimary,
                            unfocusedTextColor = tokens.textPrimary,
                            focusedBorderColor = tokens.accent,
                            unfocusedBorderColor = tokens.outline,
                            cursorColor = tokens.accent,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onSaveDisplayName(nameDraft)
                        editNameVisible = false
                    },
                ) {
                    Text("Kaydet", color = tokens.accent, fontWeight = FontWeight.SemiBold)
                }
            },
            dismissButton = {
                TextButton(onClick = { editNameVisible = false }) {
                    Text("Vazgeç", color = tokens.textSecondary)
                }
            },
        )
    }
}

@Composable
private fun ProfileActionTile(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = modifier
            .lucideGlassSurface(shape = shape, tokens = tokens, elevated = false)
            .lucideBouncyClick(pressedScale = 0.93f, onClick = onClick)
            .padding(vertical = 13.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = label,
            tint = tokens.textPrimary,
            modifier = Modifier.size(22.dp),
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = label,
            color = tokens.textPrimary,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ProfileInfoRow(
    value: String,
    label: String,
    valueColor: Color = LocalLucideTokens.current.textPrimary,
    mono: Boolean = false,
    onClick: () -> Unit = {},
) {
    val tokens = LocalLucideTokens.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .lucideBouncyClick(pressedScale = 0.98f, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 13.dp),
    ) {
        Text(
            text = value,
            color = valueColor,
            fontSize = 16.sp,
            fontWeight = FontWeight.SemiBold,
            fontFamily = if (mono) FontFamily.Monospace else FontFamily.SansSerif,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(2.dp))
        Text(
            text = label,
            color = tokens.textSecondary,
            fontSize = 13.sp,
        )
    }
}

@Composable
private fun ProfileEmptySection(
    title: String,
    subtitle: String,
    ctaLabel: String,
    ctaIcon: ImageVector,
    onCta: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = title,
            color = tokens.textPrimary,
            fontSize = 19.sp,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = subtitle,
            color = tokens.textSecondary,
            fontSize = 14.sp,
            textAlign = TextAlign.Center,
            lineHeight = 20.sp,
        )
        Spacer(Modifier.height(18.dp))
        Button(
            onClick = onCta,
            shape = RoundedCornerShape(24.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = tokens.accent,
                contentColor = Color.White,
            ),
            contentPadding = PaddingValues(horizontal = 24.dp, vertical = 12.dp),
        ) {
            Icon(
                imageVector = ctaIcon,
                contentDescription = null,
                modifier = Modifier.size(18.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = ctaLabel,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}
