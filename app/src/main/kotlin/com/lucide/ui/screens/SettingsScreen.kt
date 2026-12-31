package com.lucide.ui.screens

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.bridge.PinVerifyResult
import com.lucide.data.LocalChatStore
import com.lucide.ui.components.QrCodeDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideAvatar
import com.lucide.ui.theme.LucideCategoryIcon
import com.lucide.ui.theme.LucideExpressiveAccent
import com.lucide.ui.theme.LucideGroupedCard
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucideSearchPill
import com.lucide.ui.theme.LucideSectionDivider
import com.lucide.ui.theme.LucideUiStyle
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.viewmodel.CoreStatus
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.lucide_core.TransportMode

private enum class SettingsSection(val title: String) {
    ROOT("Ayarlar"),
    P2P_NODE("Lucide P2P Ayarları"),
    ACCOUNT("Hesap"),
    CHAT_APPEARANCE("Sohbet Ayarları"),
    PRIVACY("Gizlilik ve Güvenlik"),
    NOTIFICATIONS("Bildirimler"),
    STORAGE("Veri ve Depolama"),
}

/**
 * Nagram X referansindaki Ayarlar sekmesi:
 * Merkezi buyuk avatar + kullanici adi, ustte tekil "Lucide P2P Ayarları" karti,
 * altinda renkli kategori ikonlu gruplanmis ayar listesi ve temiz alt sayfalar.
 */
@Composable
fun SettingsScreen(
    core: CoreStatus,
    seedPhrase: String?,
    restoreInProgress: Boolean,
    restoreError: String?,
    restoreSuccess: Boolean,
    transportMode: TransportMode,
    p2pStatus: String?,
    onSelectTransportMode: (TransportMode) -> Unit,
    onRefreshNetwork: () -> Unit,
    onRevealSeed: () -> Unit,
    onHideSeed: () -> Unit,
    onRestore: (String) -> Unit,
    onBack: () -> Unit,
    onShowOnboarding: () -> Unit,
    onRetryCore: () -> Unit,
    secureScreenEnabled: Boolean,
    onToggleSecureScreen: (Boolean) -> Unit,
    incognitoKeyboardEnabled: Boolean = true,
    onToggleIncognitoKeyboard: (Boolean) -> Unit = {},
    presenceEnabled: Boolean = true,
    onTogglePresence: (Boolean) -> Unit = {},
    uiStyle: LucideUiStyle = LucideUiStyle.LIQUID_GLASS,
    expressiveAccent: LucideExpressiveAccent = LucideExpressiveAccent.AZURE,
    onSelectUiStyle: (LucideUiStyle) -> Unit = {},
    onSelectExpressiveAccent: (LucideExpressiveAccent) -> Unit = {},
    notificationsEnabled: Boolean = true,
    notificationPreviewEnabled: Boolean = false,
    onToggleNotifications: (Boolean) -> Unit = {},
    onToggleNotificationPreview: (Boolean) -> Unit = {},
    appLockEnabled: Boolean = false,
    onEnableAppLock: (String) -> Unit = {},
    onDisableAppLock: suspend (String) -> PinVerifyResult = { PinVerifyResult(true) },
    blockedPeers: Set<String> = emptySet(),
    peerNames: Map<String, String> = emptyMap(),
    onUnblockPeer: (String) -> Unit = {},
    backupStatusMessage: String? = null,
    onExportBackup: (Uri) -> Unit = {},
    onImportBackup: (Uri) -> Unit = {},
    displayName: String = "",
    onSaveDisplayName: (String) -> Unit = {},
    serviceNodes: List<String> = emptyList(),
    registeredUsername: String? = null,
    usernameBusy: Boolean = false,
    usernameMessage: String? = null,
    mailboxSyncMessage: String? = null,
    onAddServiceNode: (String) -> Unit = {},
    onRemoveServiceNode: (String) -> Unit = {},
    onRegisterUsername: (String) -> Unit = {},
    onSyncMailbox: () -> Unit = {},
) {
    val tokens = LocalLucideTokens.current
    val context = LocalContext.current
    val coroutineScope = rememberCoroutineScope()
    val ready = core as? CoreStatus.Ready

    var section by remember { mutableStateOf(SettingsSection.ROOT) }
    var searchOpen by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var topMenuOpen by remember { mutableStateOf(false) }
    var copied by remember { mutableStateOf(false) }
    var accountQrVisible by remember { mutableStateOf(false) }
    var nameInput by remember(displayName) { mutableStateOf(displayName) }
    var nameSaved by remember { mutableStateOf(false) }
    var uniqueNameInput by remember(registeredUsername) { mutableStateOf(registeredUsername.orEmpty()) }
    var nodeInput by remember { mutableStateOf("") }
    var pinDialogVisible by remember { mutableStateOf(false) }
    var disablePinDialogVisible by remember { mutableStateOf(false) }
    var pinVerifying by remember { mutableStateOf(false) }
    var pinInput by remember { mutableStateOf("") }
    var pinError by remember { mutableStateOf<String?>(null) }

    val exportBackupLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/octet-stream"),
    ) { uri -> if (uri != null) onExportBackup(uri) }
    val importBackupLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
    ) { uri -> if (uri != null) onImportBackup(uri) }

    BackHandler(enabled = section != SettingsSection.ROOT) {
        section = SettingsSection.ROOT
    }

    LaunchedEffect(nameSaved) {
        if (nameSaved) {
            delay(1800)
            nameSaved = false
        }
    }
    LaunchedEffect(copied) {
        if (copied) {
            delay(1800)
            copied = false
        }
    }

    val shownName = displayName.ifBlank {
        registeredUsername?.let { "@$it" } ?: "Lucide"
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .lucideAmbientBackdrop(tokens)
            .statusBarsPadding(),
    ) {
        if (section == SettingsSection.ROOT) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 6.dp),
                    horizontalArrangement = Arrangement.End,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(
                        onClick = {
                            searchOpen = !searchOpen
                            if (!searchOpen) searchQuery = ""
                        },
                    ) {
                        Icon(
                            imageVector = if (searchOpen) LucideIcons.X else LucideIcons.Search,
                            contentDescription = "Ayarlarda ara",
                            tint = tokens.textPrimary,
                            modifier = Modifier.size(22.dp),
                        )
                    }
                    Box {
                        IconButton(onClick = { topMenuOpen = true }) {
                            Icon(
                                imageVector = LucideIcons.MoreVertical,
                                contentDescription = "Ayarlar menüsü",
                                tint = tokens.textPrimary,
                                modifier = Modifier.size(22.dp),
                            )
                        }
                        DropdownMenu(
                            expanded = topMenuOpen,
                            onDismissRequest = { topMenuOpen = false },
                            modifier = Modifier.background(tokens.surfaceElevated),
                        ) {
                            DropdownMenuItem(
                                text = { Text("Ağı Yenile", color = tokens.textPrimary) },
                                onClick = {
                                    topMenuOpen = false
                                    onRefreshNetwork()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Onboarding / Kimlik Ekranı", color = tokens.textPrimary) },
                                onClick = {
                                    topMenuOpen = false
                                    onShowOnboarding()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Çekirdeği Yeniden Başlat", color = tokens.textPrimary) },
                                onClick = {
                                    topMenuOpen = false
                                    onRetryCore()
                                },
                            )
                        }
                    }
                }

                LucideAvatar(
                    name = shownName,
                    seed = ready?.accountId ?: shownName,
                    size = 94.dp,
                    preferCoral = true,
                    showCameraBadge = true,
                    modifier = Modifier.clickable { section = SettingsSection.ACCOUNT },
                )
                Spacer(Modifier.height(12.dp))
                Text(
                    text = shownName,
                    color = tokens.textPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(16.dp))

                if (searchOpen) {
                    LucideSearchPill(
                        query = searchQuery,
                        placeholder = "Ayarlarda ara…",
                        onQueryChange = { searchQuery = it },
                    )
                    Spacer(Modifier.height(14.dp))
                }

                val q = searchQuery.trim().lowercase()
                val matches: (String, String) -> Boolean = { title, sub ->
                    q.isEmpty() || title.lowercase().contains(q) || sub.lowercase().contains(q)
                }

                if (matches("Lucide P2P Ayarları", "relay iroh servis düğümü kullanıcı adı posta kutusu")) {
                    LucideGroupedCard {
                        SettingsCategoryRow(
                            icon = LucideIcons.Settings,
                            iconColor = Color(0xFF2FA0F6),
                            title = "Lucide P2P Ayarları",
                            subtitle = null,
                            onClick = { section = SettingsSection.P2P_NODE },
                        )
                    }
                    Spacer(Modifier.height(14.dp))
                }

                val categoryItems = listOf(
                    SettingsCategoryEntry(
                        section = SettingsSection.ACCOUNT,
                        icon = LucideIcons.User,
                        color = Color(0xFF2FA0F6),
                        title = "Hesap",
                        subtitle = "Account ID, @Kullanıcı Adı, 12 Kelime",
                        keywords = "hesap account id qr seed kurtarma geri yükle",
                    ),
                    SettingsCategoryEntry(
                        section = SettingsSection.CHAT_APPEARANCE,
                        icon = LucideIcons.MessageCircle,
                        color = Color(0xFFF5A623),
                        title = "Sohbet Ayarları",
                        subtitle = "Tema, Vurgu Rengi, Liquid Glass",
                        keywords = "tema görünüm stil renk mavi yeşil cam expressive",
                    ),
                    SettingsCategoryEntry(
                        section = SettingsSection.PRIVACY,
                        icon = LucideIcons.KeyRound,
                        color = Color(0xFF34C759),
                        title = "Gizlilik ve Güvenlik",
                        subtitle = "PIN Kilidi, Gizli Klavye, Ekran Koruma",
                        keywords = "gizlilik güvenlik pin kilit şifre ekran koruma gizli klavye ime engellenenler yazıyor",
                    ),
                    SettingsCategoryEntry(
                        section = SettingsSection.NOTIFICATIONS,
                        icon = LucideIcons.Bell,
                        color = Color(0xFFF24865),
                        title = "Bildirimler",
                        subtitle = "Yerel Bildirimler, Mesaj Önizleme",
                        keywords = "bildirim ses önizleme",
                    ),
                    SettingsCategoryEntry(
                        section = SettingsSection.STORAGE,
                        icon = LucideIcons.Database,
                        color = Color(0xFF5B6CF9),
                        title = "Veri ve Depolama",
                        subtitle = "Şifreli Yedekleme (.lucidebackup), Medya",
                        keywords = "veri depolama yedek backup şifreli medya",
                    ),
                    SettingsCategoryEntry(
                        section = SettingsSection.P2P_NODE,
                        icon = LucideIcons.Folder,
                        color = Color(0xFF2EA3F2),
                        title = "Servis Düğümleri & Klasörler",
                        subtitle = if (serviceNodes.isEmpty()) {
                            "Çevrimdışı posta kutusu ve @ad ağı"
                        } else {
                            "${serviceNodes.size} düğüm aktif · Posta kutusu hazır"
                        },
                        keywords = "klasör servis düğümü node posta kutusu mailbox",
                    ),
                ).filter { entry ->
                    q.isEmpty() ||
                        entry.title.lowercase().contains(q) ||
                        entry.subtitle.lowercase().contains(q) ||
                        entry.keywords.contains(q)
                }

                if (categoryItems.isNotEmpty()) {
                    LucideGroupedCard {
                        categoryItems.forEachIndexed { idx, entry ->
                            SettingsCategoryRow(
                                icon = entry.icon,
                                iconColor = entry.color,
                                title = entry.title,
                                subtitle = entry.subtitle,
                                onClick = { section = entry.section },
                            )
                            if (idx < categoryItems.lastIndex) {
                                LucideSectionDivider(startIndent = 66.dp)
                            }
                        }
                    }
                }
                Spacer(Modifier.height(112.dp))
            }
        } else {
            // Alt sayfa ust cubugu
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = { section = SettingsSection.ROOT }) {
                    Icon(
                        imageVector = LucideIcons.ArrowLeft,
                        contentDescription = "Geri",
                        tint = tokens.textPrimary,
                        modifier = Modifier.size(22.dp),
                    )
                }
                Spacer(Modifier.width(4.dp))
                Text(
                    text = section.title,
                    color = tokens.textPrimary,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                )
            }

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                when (section) {
                    SettingsSection.P2P_NODE -> {
                        P2pAndServiceNodeSection(
                            transportMode = transportMode,
                            p2pStatus = p2pStatus,
                            onSelectTransportMode = onSelectTransportMode,
                            onRefreshNetwork = onRefreshNetwork,
                            serviceNodes = serviceNodes,
                            nodeInput = nodeInput,
                            onNodeInputChange = { nodeInput = it },
                            onAddServiceNode = {
                                onAddServiceNode(nodeInput)
                                nodeInput = ""
                            },
                            onRemoveServiceNode = onRemoveServiceNode,
                            registeredUsername = registeredUsername,
                            uniqueNameInput = uniqueNameInput,
                            onUniqueNameInputChange = { uniqueNameInput = it },
                            usernameBusy = usernameBusy,
                            usernameMessage = usernameMessage,
                            mailboxSyncMessage = mailboxSyncMessage,
                            onRegisterUsername = { onRegisterUsername(uniqueNameInput) },
                            onSyncMailbox = onSyncMailbox,
                        )
                    }

                    SettingsSection.ACCOUNT -> {
                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Görünen Ad",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(8.dp))
                                OutlinedTextField(
                                    value = nameInput,
                                    onValueChange = { if (it.length <= 24) nameInput = it },
                                    modifier = Modifier.fillMaxWidth(),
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
                                )
                                Spacer(Modifier.height(10.dp))
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Button(
                                        onClick = {
                                            onSaveDisplayName(nameInput)
                                            nameSaved = true
                                        },
                                        shape = RoundedCornerShape(12.dp),
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = tokens.accent,
                                            contentColor = Color.White,
                                        ),
                                    ) {
                                        Text(if (nameSaved) "Kaydedildi" else "Adı Kaydet", fontWeight = FontWeight.SemiBold)
                                    }
                                    if (ready != null) {
                                        Spacer(Modifier.width(10.dp))
                                        TextButton(onClick = { accountQrVisible = true }) {
                                            Icon(LucideIcons.QrCode, contentDescription = null, tint = tokens.accent, modifier = Modifier.size(16.dp))
                                            Spacer(Modifier.width(6.dp))
                                            Text("QR Göster", color = tokens.accent)
                                        }
                                    }
                                }
                            }
                        }

                        if (ready != null) {
                            LucideGroupedCard {
                                Column(modifier = Modifier.padding(16.dp)) {
                                    Text(
                                        text = "Account ID (Ed25519 · Telefon Numarasız)",
                                        color = tokens.accent,
                                        fontSize = 13.sp,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                    Spacer(Modifier.height(8.dp))
                                    Text(
                                        text = LocalChatStore.groupAccountId(ready.accountId),
                                        color = tokens.textPrimary,
                                        fontSize = 12.sp,
                                        fontFamily = FontFamily.Monospace,
                                        lineHeight = 18.sp,
                                    )
                                    Spacer(Modifier.height(10.dp))
                                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        TextButton(
                                            onClick = {
                                                copyToClipboard(context, "Lucide Account ID", ready.accountId)
                                                copied = true
                                            },
                                        ) {
                                            Icon(LucideIcons.Copy, contentDescription = null, tint = tokens.accent, modifier = Modifier.size(16.dp))
                                            Spacer(Modifier.width(6.dp))
                                            Text(if (copied) "Kopyalandı" else "Kopyala", color = tokens.accent)
                                        }
                                        TextButton(onClick = onShowOnboarding) {
                                            Text("Kimlik Kartını Aç", color = tokens.textSecondary)
                                        }
                                    }
                                }
                            }
                        }

                        RecoverySeedCard(
                            seedPhrase = seedPhrase,
                            onReveal = onRevealSeed,
                            onHide = onHideSeed,
                        )
                        RestoreAccountCard(
                            restoreInProgress = restoreInProgress,
                            restoreError = restoreError,
                            restoreSuccess = restoreSuccess,
                            onRestore = onRestore,
                        )
                    }

                    SettingsSection.CHAT_APPEARANCE -> {
                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Arayüz Stili",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(10.dp))
                                LucideUiStyle.entries.forEach { style ->
                                    val selected = style == uiStyle
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(if (selected) tokens.accentContainer else Color.Transparent)
                                            .clickable { onSelectUiStyle(style) }
                                            .padding(horizontal = 12.dp, vertical = 10.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Column(modifier = Modifier.weight(1f)) {
                                            Text(
                                                text = style.title,
                                                color = if (selected) tokens.onAccentContainer else tokens.textPrimary,
                                                fontSize = 15.sp,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                            Text(
                                                text = style.subtitle,
                                                color = tokens.textSecondary,
                                                fontSize = 12.sp,
                                            )
                                        }
                                        if (selected) {
                                            Icon(
                                                imageVector = LucideIcons.Check,
                                                contentDescription = null,
                                                tint = tokens.accent,
                                                modifier = Modifier.size(18.dp),
                                            )
                                        }
                                    }
                                    Spacer(Modifier.height(4.dp))
                                }
                            }
                        }

                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Vurgu Rengi",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(12.dp))
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .horizontalScroll(rememberScrollState()),
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    LucideExpressiveAccent.entries.filter { it.isAvailable() }.forEach { accent ->
                                        val selected = accent == expressiveAccent
                                        Column(
                                            modifier = Modifier
                                                .clip(RoundedCornerShape(14.dp))
                                                .background(if (selected) tokens.accentContainer else tokens.surfaceElevated)
                                                .border(
                                                    width = if (selected) 1.5.dp else 0.7.dp,
                                                    color = if (selected) accent.swatch else tokens.outline,
                                                    shape = RoundedCornerShape(14.dp),
                                                )
                                                .clickable { onSelectExpressiveAccent(accent) }
                                                .padding(horizontal = 12.dp, vertical = 10.dp),
                                            horizontalAlignment = Alignment.CenterHorizontally,
                                        ) {
                                            Box(
                                                modifier = Modifier
                                                    .size(24.dp)
                                                    .clip(CircleShape)
                                                    .background(accent.swatch),
                                            )
                                            Spacer(Modifier.height(6.dp))
                                            Text(
                                                text = accent.label,
                                                color = tokens.textPrimary,
                                                fontSize = 11.sp,
                                                fontWeight = FontWeight.Medium,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }

                    SettingsSection.PRIVACY -> {
                        LucideGroupedCard {
                            SettingsToggleRow(
                                title = "6 Haneli Gizlilik PIN Kilidi",
                                subtitle = if (appLockEnabled) {
                                    "Aktif · PBKDF2-SHA256 + üstel kaba kuvvet koruması"
                                } else {
                                    "Uygulama arka plana geçince cihaz içi PIN ile kilitle"
                                },
                                checked = appLockEnabled,
                                onCheckedChange = { enable ->
                                    pinInput = ""
                                    pinError = null
                                    if (enable) {
                                        pinDialogVisible = true
                                    } else {
                                        disablePinDialogVisible = true
                                    }
                                },
                            )
                            LucideSectionDivider(startIndent = 16.dp)
                            SettingsToggleRow(
                                title = "Ekran Görüntüsü Engeli (FLAG_SECURE)",
                                subtitle = "Ekran görüntüsü, kayıt ve son uygulamalar önizlemesini gizle",
                                checked = secureScreenEnabled,
                                onCheckedChange = onToggleSecureScreen,
                            )
                            LucideSectionDivider(startIndent = 16.dp)
                            SettingsToggleRow(
                                title = "Gizli Klavye (Öğrenmeyi Kapat)",
                                subtitle = "Klavyenin yazdıklarınızı öğrenmesini engeller (IME_FLAG_NO_PERSONALIZED_LEARNING)",
                                checked = incognitoKeyboardEnabled,
                                onCheckedChange = onToggleIncognitoKeyboard,
                            )
                            LucideSectionDivider(startIndent = 16.dp)
                            SettingsToggleRow(
                                title = "Yazıyor ve Çevrimiçi Durumu",
                                subtitle = "Kapatıldığında canlı yazıyor ve çevrimiçi sinyalleri gönderilmez",
                                checked = presenceEnabled,
                                onCheckedChange = onTogglePresence,
                            )
                        }

                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Engellenen Kişiler (${blockedPeers.size})",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(8.dp))
                                if (blockedPeers.isEmpty()) {
                                    Text(
                                        text = "Engellenmiş kişi yok.",
                                        color = tokens.textSecondary,
                                        fontSize = 13.sp,
                                    )
                                } else {
                                    blockedPeers.forEach { peerId ->
                                        val label = LocalChatStore.resolvePeerLabel(peerId, peerNames)
                                        Row(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(vertical = 6.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Text(
                                                text = label,
                                                color = tokens.textPrimary,
                                                fontSize = 14.sp,
                                                modifier = Modifier.weight(1f),
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            TextButton(onClick = { onUnblockPeer(peerId) }) {
                                                Text("Engeli Kaldır", color = tokens.accent, fontSize = 12.sp)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    SettingsSection.NOTIFICATIONS -> {
                        LucideGroupedCard {
                            SettingsToggleRow(
                                title = "Yerel Mesaj Bildirimleri",
                                subtitle = "Sıfır FCM / Google Play Services — doğrudan P2P olaylarından üretilir",
                                checked = notificationsEnabled,
                                onCheckedChange = onToggleNotifications,
                            )
                            LucideSectionDivider(startIndent = 16.dp)
                            SettingsToggleRow(
                                title = "Bildirimde Mesaj Önizlemesi",
                                subtitle = "Kilit ekranında mesaj içeriği her zaman gizli kalır",
                                checked = notificationPreviewEnabled,
                                enabled = notificationsEnabled,
                                onCheckedChange = onToggleNotificationPreview,
                            )
                        }
                    }

                    SettingsSection.STORAGE -> {
                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Şifreli Yerel Yedekleme (.lucidebackup)",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    text = "Tüm sohbet, mesaj ve engelleme listesi 12-kelime kimlikten türetilen ChaCha20-Poly1305 db_key ile şifrelenir (sıfır bulut).",
                                    color = tokens.textSecondary,
                                    fontSize = 13.sp,
                                    lineHeight = 18.sp,
                                )
                                Spacer(Modifier.height(12.dp))
                                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                    Button(
                                        onClick = { exportBackupLauncher.launch("lucide-backup.lucidebackup") },
                                        shape = RoundedCornerShape(12.dp),
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = tokens.accent,
                                            contentColor = Color.White,
                                        ),
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Text("Dışa Aktar", fontWeight = FontWeight.SemiBold)
                                    }
                                    Surface(
                                        modifier = Modifier
                                            .weight(1f)
                                            .clip(RoundedCornerShape(12.dp))
                                            .clickable { importBackupLauncher.launch(arrayOf("*/*")) },
                                        color = tokens.surfaceElevated,
                                        shape = RoundedCornerShape(12.dp),
                                        border = BorderStroke(1.dp, tokens.outline),
                                    ) {
                                        Box(
                                            modifier = Modifier.padding(vertical = 10.dp),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Text(
                                                text = "İçe Aktar",
                                                color = tokens.textPrimary,
                                                fontSize = 14.sp,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                        }
                                    }
                                }
                                if (!backupStatusMessage.isNullOrBlank()) {
                                    Spacer(Modifier.height(10.dp))
                                    Text(
                                        text = backupStatusMessage,
                                        color = tokens.accent,
                                        fontSize = 12.sp,
                                    )
                                }
                            }
                        }

                        LucideGroupedCard {
                            Column(modifier = Modifier.padding(16.dp)) {
                                Text(
                                    text = "Diskte Şifreli Medya & Önbellek",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(6.dp))
                                Text(
                                    text = "Gelen ve giden fotoğraf, sesli not ve dosya ekleri filesDir/media/ altında db_key ile .lmd olarak şifreli saklanır; süresi dolan/silinen dosyalar otomatik temizlenir.",
                                    color = tokens.textSecondary,
                                    fontSize = 13.sp,
                                    lineHeight = 18.sp,
                                )
                            }
                        }
                    }

                    SettingsSection.ROOT -> Unit
                }
                Spacer(Modifier.height(112.dp))
            }
        }
    }

    if (accountQrVisible && ready != null) {
        QrCodeDialog(
            title = "Lucide Account ID",
            subtitle = "Telefon numarasız doğrudan P2P bağlantı QR kodu.",
            payload = ready.accountId,
            onCopy = {
                copyToClipboard(context, "Lucide Account ID", ready.accountId)
                copied = true
            },
            onDismiss = { accountQrVisible = false },
        )
    }

    if (pinDialogVisible) {
        AlertDialog(
            onDismissRequest = { pinDialogVisible = false },
            containerColor = tokens.surface,
            titleContentColor = tokens.textPrimary,
            textContentColor = tokens.textSecondary,
            shape = RoundedCornerShape(20.dp),
            title = { Text("6 Haneli Gizlilik PIN'i Belirle", fontWeight = FontWeight.Bold) },
            text = {
                Column {
                    Text(
                        text = "PIN yalnızca cihazınızda PBKDF2-HMAC-SHA256 özet olarak saklanır.",
                        fontSize = 13.sp,
                        color = tokens.textSecondary,
                    )
                    Spacer(Modifier.height(12.dp))
                    OutlinedTextField(
                        value = pinInput,
                        onValueChange = { raw ->
                            val digits = raw.filter { it.isDigit() }.take(6)
                            pinInput = digits
                            pinError = null
                        },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                        placeholder = { Text("••••••", color = tokens.textSecondary) },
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
                    if (pinError != null) {
                        Spacer(Modifier.height(6.dp))
                        Text(pinError!!, color = tokens.error, fontSize = 12.sp)
                    }
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        if (pinInput.length != 6) {
                            pinError = "PIN tam 6 rakam olmalıdır."
                        } else {
                            onEnableAppLock(pinInput)
                            pinDialogVisible = false
                        }
                    },
                ) {
                    Text("Etkinleştir", color = tokens.accent, fontWeight = FontWeight.SemiBold)
                }
            },
            dismissButton = {
                TextButton(onClick = { pinDialogVisible = false }) {
                    Text("Vazgeç", color = tokens.textSecondary)
                }
            },
        )
    }

    if (disablePinDialogVisible) {
        AlertDialog(
            onDismissRequest = { if (!pinVerifying) disablePinDialogVisible = false },
            containerColor = tokens.surface,
            titleContentColor = tokens.textPrimary,
            textContentColor = tokens.textSecondary,
            shape = RoundedCornerShape(20.dp),
            title = { Text("PIN Kilidini Kapat", fontWeight = FontWeight.Bold) },
            text = {
                Column {
                    Text(
                        text = "Kilidi kaldırmak için mevcut 6 haneli PIN kodunuzu doğrulayın.",
                        fontSize = 13.sp,
                        color = tokens.textSecondary,
                    )
                    Spacer(Modifier.height(12.dp))
                    OutlinedTextField(
                        value = pinInput,
                        onValueChange = { raw ->
                            val digits = raw.filter { it.isDigit() }.take(6)
                            pinInput = digits
                            pinError = null
                        },
                        enabled = !pinVerifying,
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                        placeholder = { Text("Mevcut PIN", color = tokens.textSecondary) },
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
                    if (pinError != null) {
                        Spacer(Modifier.height(6.dp))
                        Text(pinError!!, color = tokens.error, fontSize = 12.sp)
                    }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !pinVerifying,
                    onClick = {
                        if (pinInput.length != 6) {
                            pinError = "PIN tam 6 rakam olmalıdır."
                            return@TextButton
                        }
                        pinVerifying = true
                        coroutineScope.launch {
                            val result = onDisableAppLock(pinInput)
                            pinVerifying = false
                            if (result.success) {
                                disablePinDialogVisible = false
                                pinInput = ""
                                pinError = null
                            } else if (result.lockoutRemainingMs > 0L) {
                                val sec = ((result.lockoutRemainingMs + 999L) / 1000L).coerceAtLeast(1L)
                                pinError = "Çok fazla hatalı deneme — ${sec} sn sonra tekrar deneyin."
                                pinInput = ""
                            } else {
                                pinError = "Mevcut PIN hatalı."
                                pinInput = ""
                            }
                        }
                    },
                ) {
                    Text(
                        text = if (pinVerifying) "Doğrulanıyor…" else "Kilidi Kapat",
                        color = tokens.error,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            },
            dismissButton = {
                TextButton(
                    enabled = !pinVerifying,
                    onClick = { disablePinDialogVisible = false },
                ) {
                    Text("Vazgeç", color = tokens.textSecondary)
                }
            },
        )
    }
}

private data class SettingsCategoryEntry(
    val section: SettingsSection,
    val icon: ImageVector,
    val color: Color,
    val title: String,
    val subtitle: String,
    val keywords: String,
)

@Composable
private fun SettingsCategoryRow(
    icon: ImageVector,
    iconColor: Color,
    title: String,
    subtitle: String?,
    onClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LucideCategoryIcon(icon = icon, containerColor = iconColor, size = 36.dp)
        Spacer(Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = tokens.textPrimary,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!subtitle.isNullOrBlank()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = subtitle,
                    color = tokens.textSecondary,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun SettingsToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    enabled: Boolean = true,
    onCheckedChange: (Boolean) -> Unit,
) {
    val tokens = LocalLucideTokens.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(enabled = enabled) { onCheckedChange(!checked) }
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                color = if (enabled) tokens.textPrimary else tokens.textSecondary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                text = subtitle,
                color = tokens.textSecondary,
                fontSize = 12.sp,
                lineHeight = 17.sp,
            )
        }
        Spacer(Modifier.width(12.dp))
        Switch(
            checked = checked,
            enabled = enabled,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.White,
                checkedTrackColor = tokens.accent,
                uncheckedThumbColor = tokens.textSecondary,
                uncheckedTrackColor = tokens.surfaceElevated,
            ),
        )
    }
}

@Composable
private fun P2pAndServiceNodeSection(
    transportMode: TransportMode,
    p2pStatus: String?,
    onSelectTransportMode: (TransportMode) -> Unit,
    onRefreshNetwork: () -> Unit,
    serviceNodes: List<String>,
    nodeInput: String,
    onNodeInputChange: (String) -> Unit,
    onAddServiceNode: () -> Unit,
    onRemoveServiceNode: (String) -> Unit,
    registeredUsername: String?,
    uniqueNameInput: String,
    onUniqueNameInputChange: (String) -> Unit,
    usernameBusy: Boolean,
    usernameMessage: String?,
    mailboxSyncMessage: String?,
    onRegisterUsername: () -> Unit,
    onSyncMailbox: () -> Unit,
) {
    val tokens = LocalLucideTokens.current

    LucideGroupedCard {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = "P2P Taşıma Modu (iroh QUIC)",
                color = tokens.accent,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(6.dp))
            if (!p2pStatus.isNullOrBlank()) {
                Text(
                    text = p2pStatus,
                    color = tokens.textSecondary,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace,
                )
                Spacer(Modifier.height(10.dp))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val modes = listOf(
                    TransportMode.DIRECT_P2P to "Doğrudan P2P",
                    TransportMode.RELAY_ONLY to "RelayOnly (IP Gizli)",
                )
                modes.forEach { (mode, label) ->
                    val selected = transportMode == mode
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (selected) tokens.accent else tokens.surfaceElevated)
                            .clickable { onSelectTransportMode(mode) }
                            .padding(vertical = 11.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = label,
                            color = if (selected) Color.White else tokens.textSecondary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            TextButton(onClick = onRefreshNetwork) {
                Icon(LucideIcons.RefreshCw, contentDescription = null, tint = tokens.accent, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Ağ Bağlantısını Yenile", color = tokens.accent)
            }
        }
    }

    LucideGroupedCard {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = "Benzersiz @Kullanıcı Adı (PoW + Ed25519)",
                color = tokens.accent,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(6.dp))
            Text(
                text = registeredUsername?.let { "Aktif ad: @$it" }
                    ?: "Servis düğümü ağı üzerinden 1 yıllık benzersiz kullanıcı adı tescil edin.",
                color = tokens.textSecondary,
                fontSize = 12.sp,
            )
            Spacer(Modifier.height(10.dp))
            OutlinedTextField(
                value = uniqueNameInput,
                onValueChange = onUniqueNameInputChange,
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                placeholder = { Text("@kullaniciadi", color = tokens.textSecondary) },
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedTextColor = tokens.textPrimary,
                    unfocusedTextColor = tokens.textPrimary,
                    focusedBorderColor = tokens.accent,
                    unfocusedBorderColor = tokens.outline,
                    cursorColor = tokens.accent,
                ),
            )
            Spacer(Modifier.height(10.dp))
            Button(
                onClick = onRegisterUsername,
                enabled = !usernameBusy,
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = tokens.accent,
                    contentColor = Color.White,
                ),
            ) {
                Text(if (usernameBusy) "PoW Hesaplanıyor…" else "Tescil Et / Yenile", fontWeight = FontWeight.SemiBold)
            }
            if (!usernameMessage.isNullOrBlank()) {
                Spacer(Modifier.height(8.dp))
                Text(usernameMessage, color = tokens.accent, fontSize = 12.sp)
            }
        }
    }

    LucideGroupedCard {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = "Topluluk Servis Düğümleri (${serviceNodes.size})",
                color = tokens.accent,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(8.dp))
            OutlinedTextField(
                value = nodeInput,
                onValueChange = onNodeInputChange,
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                placeholder = { Text("64 hex lucide-node Endpoint ID", color = tokens.textSecondary) },
                textStyle = TextStyle(color = tokens.textPrimary, fontFamily = FontFamily.Monospace, fontSize = 12.sp),
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedTextColor = tokens.textPrimary,
                    unfocusedTextColor = tokens.textPrimary,
                    focusedBorderColor = tokens.accent,
                    unfocusedBorderColor = tokens.outline,
                    cursorColor = tokens.accent,
                ),
            )
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = onAddServiceNode,
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = tokens.accent,
                        contentColor = Color.White,
                    ),
                ) {
                    Text("Düğüm Ekle", fontWeight = FontWeight.SemiBold)
                }
                TextButton(onClick = onSyncMailbox) {
                    Text("Posta Kutusunu Çek", color = tokens.accent)
                }
            }
            if (!mailboxSyncMessage.isNullOrBlank()) {
                Spacer(Modifier.height(8.dp))
                Text(mailboxSyncMessage, color = tokens.textSecondary, fontSize = 12.sp)
            }
            serviceNodes.forEach { nodeId ->
                Spacer(Modifier.height(6.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(tokens.surfaceElevated)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = LocalChatStore.shortAccountId(nodeId),
                        color = tokens.textPrimary,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(onClick = { onRemoveServiceNode(nodeId) }, modifier = Modifier.size(28.dp)) {
                        Icon(LucideIcons.Trash, contentDescription = "Kaldır", tint = tokens.error, modifier = Modifier.size(16.dp))
                    }
                }
            }
        }
    }
}
