package com.lucide.ui.screens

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
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.ui.text.TextStyle
import androidx.compose.material3.Switch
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import com.lucide.bridge.PinVerifyResult
import com.lucide.data.LocalChatStore
import com.lucide.ui.components.QrCodeDialog
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideExpressiveAccent
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucidePalette
import com.lucide.ui.theme.LucideUiStyle
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideGlassSurface
import com.lucide.viewmodel.CoreStatus
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.lucide_core.TransportMode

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
    presenceEnabled: Boolean = true,
    onTogglePresence: (Boolean) -> Unit = {},
    uiStyle: LucideUiStyle = LucideUiStyle.LIQUID_GLASS,
    expressiveAccent: LucideExpressiveAccent = LucideExpressiveAccent.EMERALD,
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
    BackHandler(onBack = onBack)
    val context = LocalContext.current
    val coroutineScope = rememberCoroutineScope()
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
    val ready = core as? CoreStatus.Ready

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

    val tokens = LocalLucideTokens.current
    Box(
        modifier = Modifier
            .fillMaxSize()
            .lucideAmbientBackdrop(tokens),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(onClick = onBack) {
                    Icon(
                        imageVector = LucideIcons.ArrowLeft,
                        contentDescription = "Geri",
                        tint = LucidePalette.TextPrimary,
                    )
                }
                Text(
                    text = "Ayarlar",
                    color = LucidePalette.TextPrimary,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp, vertical = 8.dp),
            ) {
                AppearanceStyleCard(
                    selectedStyle = uiStyle,
                    selectedAccent = expressiveAccent,
                    onSelectStyle = onSelectUiStyle,
                    onSelectAccent = onSelectExpressiveAccent,
                )

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = tokens.surface,
                    shape = RoundedCornerShape(tokens.cardRadius),
                    border = BorderStroke(1.dp, tokens.outline),
                ) {
                    Column(modifier = Modifier.padding(18.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "CORE",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 1.2.sp,
                                modifier = Modifier.weight(1f),
                            )
                            when (core) {
                                CoreStatus.Loading -> Text(
                                    text = "bekleniyor",
                                    color = LucidePalette.TextSecondary,
                                    fontSize = 11.sp,
                                )
                                is CoreStatus.Ready -> Row(verticalAlignment = Alignment.CenterVertically) {
                                    Box(
                                        modifier = Modifier
                                            .size(7.dp)
                                            .clip(CircleShape)
                                            .background(LucidePalette.Accent),
                                    )
                                    Spacer(Modifier.width(6.dp))
                                    Text(
                                        text = core.health,
                                        color = LucidePalette.Accent,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                    )
                                }
                                is CoreStatus.Error -> Text(
                                    text = "hata",
                                    color = LucidePalette.Error,
                                    fontSize = 11.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                        Spacer(Modifier.height(12.dp))
                        when (core) {
                            CoreStatus.Loading -> Text(
                                text = "Kimlik yükleniyor…",
                                color = LucidePalette.TextSecondary,
                                fontSize = 13.sp,
                            )
                            is CoreStatus.Ready -> {
                                Text(
                                    text = LocalChatStore.groupAccountId(core.accountId),
                                    color = LucidePalette.TextPrimary,
                                    fontFamily = FontFamily.Monospace,
                                    fontSize = 13.sp,
                                    lineHeight = 21.sp,
                                )
                                Spacer(Modifier.height(12.dp))
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    Surface(
                                        modifier = Modifier
                                            .weight(1f)
                                            .clip(RoundedCornerShape(12.dp))
                                            .clickable {
                                                copyToClipboard(context, "Lucide Account ID", core.accountId)
                                                copied = true
                                            },
                                        color = if (copied) LucidePalette.Accent else LucidePalette.SurfaceVariant,
                                        shape = RoundedCornerShape(12.dp),
                                    ) {
                                        Row(
                                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 12.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.Center,
                                        ) {
                                            Icon(
                                                imageVector = if (copied) LucideIcons.Check else LucideIcons.Copy,
                                                contentDescription = null,
                                                tint = if (copied) LucidePalette.OnAccent else LucidePalette.TextPrimary,
                                                modifier = Modifier.size(18.dp),
                                            )
                                            Spacer(Modifier.width(8.dp))
                                            Text(
                                                text = if (copied) "Kopyalandı" else "Kopyala",
                                                color = if (copied) LucidePalette.OnAccent else LucidePalette.TextPrimary,
                                                fontSize = 13.sp,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                        }
                                    }
                                    Surface(
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(12.dp))
                                            .clickable { accountQrVisible = true },
                                        color = LucidePalette.SurfaceVariant,
                                        shape = RoundedCornerShape(12.dp),
                                        border = BorderStroke(1.dp, LucidePalette.Outline),
                                    ) {
                                        Row(
                                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            Icon(
                                                imageVector = LucideIcons.QrCode,
                                                contentDescription = "Account ID QR Kodu",
                                                tint = LucidePalette.Accent,
                                                modifier = Modifier.size(18.dp),
                                            )
                                            Spacer(Modifier.width(6.dp))
                                            Text(
                                                text = "QR",
                                                color = LucidePalette.TextPrimary,
                                                fontSize = 13.sp,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                        }
                                    }
                                }
                                if (accountQrVisible) {
                                    QrCodeDialog(
                                        title = "Account ID QR Kodu",
                                        subtitle = "Karşı cihazdaki Lucide'den (+ → Kişi → QR Tara) okutarak seni doğrudan ekleyebilir.",
                                        payload = core.accountId,
                                        onCopy = {
                                            copyToClipboard(context, "Lucide Account ID", core.accountId)
                                            copied = true
                                        },
                                        onDismiss = { accountQrVisible = false },
                                    )
                                }
                            }
                            is CoreStatus.Error -> {
                                Text(
                                    text = core.message,
                                    color = LucidePalette.Error,
                                    fontSize = 13.sp,
                                    lineHeight = 19.sp,
                                )
                                Spacer(Modifier.height(8.dp))
                                TextButton(onClick = onRetryCore) {
                                    Text(text = "Tekrar Dene", color = LucidePalette.Accent)
                                }
                            }
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Column(modifier = Modifier.padding(18.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "KULLANICI ADI",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 1.2.sp,
                                modifier = Modifier.weight(1f),
                            )
                            val preview = nameInput.trim().removePrefix("@").trim()
                            if (preview.isNotEmpty()) {
                                Text(
                                    text = "@$preview",
                                    color = LucidePalette.Accent,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "Sunucusuzdur; Ed25519 imzalı mesajlarla taşınır. Aynı adda başka biri varsa otomatik #4hane eklenir.",
                            color = LucidePalette.TextSecondary,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                        Spacer(Modifier.height(10.dp))
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            OutlinedTextField(
                                value = nameInput,
                                onValueChange = { if (it.length <= 24) nameInput = it },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                                prefix = {
                                    Text(
                                        text = "@",
                                        color = LucidePalette.Accent,
                                        fontSize = 14.sp,
                                        fontWeight = FontWeight.SemiBold,
                                    )
                                },
                                placeholder = {
                                    Text(
                                        text = "adınız (isteğe bağlı)",
                                        color = LucidePalette.TextSecondary,
                                        fontSize = 13.sp,
                                    )
                                },
                                shape = RoundedCornerShape(12.dp),
                                textStyle = TextStyle(
                                    color = LucidePalette.TextPrimary,
                                    fontSize = 14.sp,
                                ),
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedTextColor = LucidePalette.TextPrimary,
                                    unfocusedTextColor = LucidePalette.TextPrimary,
                                    cursorColor = LucidePalette.Accent,
                                    focusedBorderColor = LucidePalette.Accent,
                                    unfocusedBorderColor = LucidePalette.Outline,
                                    focusedContainerColor = LucidePalette.Background,
                                    unfocusedContainerColor = LucidePalette.Background,
                                ),
                            )
                            Spacer(Modifier.width(8.dp))
                            TextButton(
                                onClick = {
                                    onSaveDisplayName(nameInput)
                                    nameSaved = true
                                },
                            ) {
                                Text(
                                    text = if (nameSaved) "Kaydedildi" else "Kaydet",
                                    color = LucidePalette.Accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))

                // Faz 6.2: Topluluk Servis Dugumleri (lucide-node) + Benzersiz @kullaniciadi + Posta Kutusu
                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Column(modifier = Modifier.padding(18.dp)) {
                        Text(
                            text = "TOPLULUK SERVİS AĞI (LUCIDE-NODE)",
                            color = LucidePalette.TextSecondary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            letterSpacing = 1.2.sp,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "Benzersiz @kullanıcıadı (PoW + Ed25519) ve çevrimdışı şifreli posta kutusu için topluluk düğümleri.",
                            color = LucidePalette.TextSecondary,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                        if (registeredUsername != null) {
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = "Tescilli adın: @$registeredUsername · 1 yıl yenilenebilir",
                                color = LucidePalette.Accent,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                        Spacer(Modifier.height(10.dp))
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            OutlinedTextField(
                                value = uniqueNameInput,
                                onValueChange = { if (it.length <= 25) uniqueNameInput = it },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                                placeholder = {
                                    Text(
                                        text = "@benzersiz_ad",
                                        color = LucidePalette.TextSecondary,
                                        fontSize = 13.sp,
                                    )
                                },
                                shape = RoundedCornerShape(12.dp),
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedTextColor = LucidePalette.TextPrimary,
                                    unfocusedTextColor = LucidePalette.TextPrimary,
                                    cursorColor = LucidePalette.Accent,
                                    focusedBorderColor = LucidePalette.Accent,
                                    unfocusedBorderColor = LucidePalette.Outline,
                                    focusedContainerColor = LucidePalette.Background,
                                    unfocusedContainerColor = LucidePalette.Background,
                                ),
                            )
                            Spacer(Modifier.width(8.dp))
                            TextButton(
                                onClick = { onRegisterUsername(uniqueNameInput) },
                                enabled = !usernameBusy,
                            ) {
                                Text(
                                    text = if (usernameBusy) "…" else "Tescil Et",
                                    color = LucidePalette.Accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                        if (usernameMessage != null) {
                            Spacer(Modifier.height(6.dp))
                            Text(
                                text = usernameMessage,
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                            )
                        }

                        Spacer(Modifier.height(14.dp))
                        Text(
                            text = "SERVİS DÜĞÜMLERİ (${serviceNodes.size})",
                            color = LucidePalette.TextSecondary,
                            fontSize = 10.sp,
                            fontWeight = FontWeight.SemiBold,
                            letterSpacing = 1.sp,
                        )
                        Spacer(Modifier.height(6.dp))
                        serviceNodes.forEach { nodeId ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 3.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = "${nodeId.take(12)}…${nodeId.takeLast(8)}",
                                    color = LucidePalette.TextPrimary,
                                    fontSize = 12.sp,
                                    fontFamily = FontFamily.Monospace,
                                    modifier = Modifier.weight(1f),
                                )
                                TextButton(onClick = { onRemoveServiceNode(nodeId) }) {
                                    Text("Kaldır", color = LucidePalette.Error, fontSize = 11.sp)
                                }
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            OutlinedTextField(
                                value = nodeInput,
                                onValueChange = { nodeInput = it },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                                placeholder = {
                                    Text(
                                        text = "64 hex lucide-node ID",
                                        color = LucidePalette.TextSecondary,
                                        fontSize = 12.sp,
                                    )
                                },
                                shape = RoundedCornerShape(12.dp),
                                colors = OutlinedTextFieldDefaults.colors(
                                    focusedTextColor = LucidePalette.TextPrimary,
                                    unfocusedTextColor = LucidePalette.TextPrimary,
                                    cursorColor = LucidePalette.Accent,
                                    focusedBorderColor = LucidePalette.Accent,
                                    unfocusedBorderColor = LucidePalette.Outline,
                                    focusedContainerColor = LucidePalette.Background,
                                    unfocusedContainerColor = LucidePalette.Background,
                                ),
                            )
                            Spacer(Modifier.width(8.dp))
                            TextButton(
                                onClick = {
                                    onAddServiceNode(nodeInput)
                                    nodeInput = ""
                                },
                            ) {
                                Text(
                                    text = "Ekle",
                                    color = LucidePalette.Accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                        Spacer(Modifier.height(8.dp))
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = mailboxSyncMessage ?: "Çevrimdışı mesajlar otomatik çekilir.",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                modifier = Modifier.weight(1f),
                            )
                            TextButton(onClick = onSyncMailbox) {
                                Text(
                                    text = "Posta Kutusunu Çek",
                                    color = LucidePalette.Accent,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Column(modifier = Modifier.padding(18.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "P2P & RELAY",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 1.2.sp,
                                modifier = Modifier.weight(1f),
                            )
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(
                                        if (core is CoreStatus.Ready) LucidePalette.Accent
                                        else LucidePalette.TextSecondary,
                                    ),
                            )
                        }
                        Spacer(Modifier.height(12.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = p2pStatus ?: "başlatılıyor…",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                fontFamily = FontFamily.Monospace,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Spacer(Modifier.width(8.dp))
                            IconButton(
                                onClick = onRefreshNetwork,
                                modifier = Modifier.size(30.dp),
                            ) {
                                Icon(
                                    imageVector = LucideIcons.RefreshCw,
                                    contentDescription = "Yenile",
                                    tint = LucidePalette.TextSecondary,
                                    modifier = Modifier.size(15.dp),
                                )
                            }
                        }
                        Spacer(Modifier.height(12.dp))
                        TransportOptionRow(
                            icon = LucideIcons.Sliders,
                            label = "DirectP2p (Hızlı)",
                            description = "Doğrudan QUIC + UDP delik delme; gerekirse şifreli relay yedeği.",
                            selected = transportMode == TransportMode.DIRECT_P2P,
                            onClick = { onSelectTransportMode(TransportMode.DIRECT_P2P) },
                        )
                        Spacer(Modifier.height(8.dp))
                        TransportOptionRow(
                            icon = LucideIcons.Lock,
                            label = "RelayOnly (IP Gizle)",
                            description = "Tüm trafik yalnızca şifreli relay üzerinden; karşı taraf IP'nizi görmez.",
                            selected = transportMode == TransportMode.RELAY_ONLY,
                            onClick = { onSelectTransportMode(TransportMode.RELAY_ONLY) },
                        )
                    }
                }

                Spacer(Modifier.height(14.dp))

                RecoverySeedCard(
                    seedPhrase = seedPhrase,
                    onReveal = onRevealSeed,
                    onHide = onHideSeed,
                )

                Spacer(Modifier.height(14.dp))

                RestoreAccountCard(
                    restoreInProgress = restoreInProgress,
                    restoreError = restoreError,
                    restoreSuccess = restoreSuccess,
                    onRestore = onRestore,
                )

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Row(
                        modifier = Modifier.padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clip(CircleShape)
                                .background(LucidePalette.SurfaceVariant),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Lock,
                                contentDescription = null,
                                tint = LucidePalette.Accent,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                        Spacer(Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Ekran görüntüsünü engelle",
                                color = LucidePalette.TextPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                text = "FLAG_SECURE açıkken ekran görüntüsü ve ekran kaydı engellenir.",
                                color = LucidePalette.TextSecondary,
                                fontSize = 12.sp,
                                lineHeight = 17.sp,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Switch(
                            checked = secureScreenEnabled,
                            onCheckedChange = onToggleSecureScreen,
                        )
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = tokens.surface,
                    shape = RoundedCornerShape(tokens.cardRadius),
                    border = BorderStroke(1.dp, tokens.outline),
                ) {
                    Row(
                        modifier = Modifier.padding(18.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Uygulama Kilidi (6 Haneli PIN)",
                                color = tokens.textPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                text = "Açıkken arka plandan dönüşte cihaz içi PBKDF2-SHA256 PIN sorulur.",
                                color = tokens.textSecondary,
                                fontSize = 12.sp,
                                lineHeight = 17.sp,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Switch(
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
                    }
                }

                if (pinDialogVisible) {
                    AlertDialog(
                        onDismissRequest = { pinDialogVisible = false },
                        containerColor = tokens.surface,
                        title = {
                            Text(
                                text = "6 Haneli PIN Belirle",
                                color = tokens.textPrimary,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        },
                        text = {
                            Column {
                                OutlinedTextField(
                                    value = pinInput,
                                    onValueChange = { raw ->
                                        pinInput = raw.filter { it.isDigit() }.take(6)
                                        pinError = null
                                    },
                                    singleLine = true,
                                    placeholder = { Text("6 rakam girin", color = tokens.textSecondary) },
                                    visualTransformation = PasswordVisualTransformation(),
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                                    textStyle = TextStyle(
                                        color = tokens.textPrimary,
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 16.sp,
                                    ),
                                    colors = OutlinedTextFieldDefaults.colors(
                                        focusedTextColor = tokens.textPrimary,
                                        unfocusedTextColor = tokens.textPrimary,
                                        focusedBorderColor = tokens.accent,
                                        unfocusedBorderColor = tokens.outline,
                                        cursorColor = tokens.accent,
                                    ),
                                )
                                pinError?.let { err ->
                                    Spacer(Modifier.height(6.dp))
                                    Text(text = err, color = tokens.error, fontSize = 12.sp)
                                }
                            }
                        },
                        confirmButton = {
                            TextButton(
                                onClick = {
                                    if (pinInput.length != 6) {
                                        pinError = "PIN tam 6 rakam olmalıdır"
                                    } else {
                                        onEnableAppLock(pinInput)
                                        pinDialogVisible = false
                                    }
                                },
                            ) {
                                Text("Kaydet", color = tokens.accent, fontWeight = FontWeight.SemiBold)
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
                        title = {
                            Text(
                                text = "PIN Kilidini Kaldır",
                                color = tokens.textPrimary,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        },
                        text = {
                            Column {
                                Text(
                                    text = "Kilidi kapatmak için mevcut 6 haneli PIN kodunu doğrulayın.",
                                    color = tokens.textSecondary,
                                    fontSize = 12.sp,
                                )
                                Spacer(Modifier.height(10.dp))
                                OutlinedTextField(
                                    value = pinInput,
                                    onValueChange = { raw ->
                                        pinInput = raw.filter { it.isDigit() }.take(6)
                                        pinError = null
                                    },
                                    singleLine = true,
                                    placeholder = { Text("Mevcut PIN", color = tokens.textSecondary) },
                                    visualTransformation = PasswordVisualTransformation(),
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                                    textStyle = TextStyle(
                                        color = tokens.textPrimary,
                                        fontFamily = FontFamily.Monospace,
                                        fontSize = 16.sp,
                                    ),
                                    colors = OutlinedTextFieldDefaults.colors(
                                        focusedTextColor = tokens.textPrimary,
                                        unfocusedTextColor = tokens.textPrimary,
                                        focusedBorderColor = tokens.accent,
                                        unfocusedBorderColor = tokens.outline,
                                        cursorColor = tokens.accent,
                                    ),
                                )
                                pinError?.let { err ->
                                    Spacer(Modifier.height(6.dp))
                                    Text(text = err, color = tokens.error, fontSize = 12.sp)
                                }
                            }
                        },
                        confirmButton = {
                            TextButton(
                                enabled = !pinVerifying,
                                onClick = {
                                    if (pinInput.length != 6) {
                                        pinError = "PIN tam 6 rakam olmalıdır"
                                    } else {
                                        pinVerifying = true
                                        pinError = null
                                        coroutineScope.launch {
                                            val result = onDisableAppLock(pinInput)
                                            pinVerifying = false
                                            if (result.success) {
                                                disablePinDialogVisible = false
                                                pinInput = ""
                                            } else if (result.lockoutRemainingMs > 0L) {
                                                val sec = ((result.lockoutRemainingMs + 999L) / 1000L).toInt().coerceAtLeast(1)
                                                pinError = "Çok fazla hatalı deneme — ${sec}sn bekleyin"
                                                pinInput = ""
                                            } else {
                                                pinError = "Mevcut PIN hatalı"
                                                pinInput = ""
                                            }
                                        }
                                    }
                                },
                            ) {
                                Text(
                                    if (pinVerifying) "Doğrulanıyor…" else "Kilidi Kaldır",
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

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = tokens.surface,
                    shape = RoundedCornerShape(tokens.cardRadius),
                    border = BorderStroke(1.dp, tokens.outline),
                ) {
                    Column(modifier = Modifier.padding(18.dp)) {
                        Text(
                            text = "ŞİFRELİ YEDEKLEME (.lucidebackup)",
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            letterSpacing = 1.2.sp,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            text = "Sohbetler ve mesajlar 12 kelimelik kimliğinizden türetilen ChaCha20-Poly1305 anahtarıyla şifrelenir; bulut veya sunucu kullanılmaz.",
                            color = tokens.textSecondary,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                        Spacer(Modifier.height(12.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(tokens.accentContainer)
                                    .clickable { exportBackupLauncher.launch("lucide-backup.lucidebackup") }
                                    .padding(vertical = 10.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = "Dışa Aktar",
                                    color = tokens.accent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(tokens.surfaceVariant)
                                    .clickable { importBackupLauncher.launch(arrayOf("*/*")) }
                                    .padding(vertical = 10.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = "Geri Yükle",
                                    color = tokens.textPrimary,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                        if (!backupStatusMessage.isNullOrBlank()) {
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = backupStatusMessage,
                                color = tokens.accent,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }

                if (blockedPeers.isNotEmpty()) {
                    Spacer(Modifier.height(14.dp))
                    Surface(
                        modifier = Modifier.fillMaxWidth(),
                        color = tokens.surface,
                        shape = RoundedCornerShape(tokens.cardRadius),
                        border = BorderStroke(1.dp, tokens.outline),
                    ) {
                        Column(modifier = Modifier.padding(18.dp)) {
                            Text(
                                text = "ENGELLENEN KİŞİLER (${blockedPeers.size})",
                                color = tokens.textSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 1.2.sp,
                            )
                            Spacer(Modifier.height(10.dp))
                            blockedPeers.sorted().forEach { peerId ->
                                val label = peerNames[peerId]?.takeIf { it.isNotBlank() }
                                    ?: "${peerId.take(10)}…${peerId.takeLast(6)}"
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(vertical = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = label,
                                        color = tokens.textPrimary,
                                        fontSize = 13.sp,
                                        fontFamily = FontFamily.Monospace,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f),
                                    )
                                    TextButton(onClick = { onUnblockPeer(peerId) }) {
                                        Text("Kaldır", color = tokens.accent, fontSize = 12.sp)
                                    }
                                }
                            }
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Row(
                        modifier = Modifier.padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Yazıyor ve Çevrimiçi Durumu",
                                color = LucidePalette.TextPrimary,
                                fontSize = 15.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                text = "Açıkken 1-1 sohbetlerde şifreli 'yazıyor…' göstergesi ve aktif P2P bağlantı durumu paylaşılır.",
                                color = LucidePalette.TextSecondary,
                                fontSize = 12.sp,
                                lineHeight = 17.sp,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Switch(
                            checked = presenceEnabled,
                            onCheckedChange = onTogglePresence,
                        )
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Column(modifier = Modifier.padding(16.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Yerel Mesaj Bildirimleri",
                                    color = LucidePalette.TextPrimary,
                                    fontSize = 15.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = "Sıfır FCM ve Google servisi olmadan arka planda gelen şifreli P2P mesajlarını bildirir.",
                                    color = LucidePalette.TextSecondary,
                                    fontSize = 12.sp,
                                    lineHeight = 17.sp,
                                )
                            }
                            Spacer(Modifier.width(8.dp))
                            Switch(
                                checked = notificationsEnabled,
                                onCheckedChange = onToggleNotifications,
                            )
                        }
                        Spacer(Modifier.height(12.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Bildirimde Mesaj Önizlemesi",
                                    color = if (notificationsEnabled) LucidePalette.TextPrimary else LucidePalette.TextSecondary,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.Medium,
                                )
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = "Kapalıyken yalnızca 'Yeni şifreli mesaj' görünür; kilit ekranında içerik daima gizlidir.",
                                    color = LucidePalette.TextSecondary,
                                    fontSize = 12.sp,
                                    lineHeight = 17.sp,
                                )
                            }
                            Spacer(Modifier.width(8.dp))
                            Switch(
                                checked = notificationPreviewEnabled,
                                onCheckedChange = onToggleNotificationPreview,
                                enabled = notificationsEnabled,
                            )
                        }
                    }
                }

                Spacer(Modifier.height(14.dp))

                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(18.dp))
                        .clickable(onClick = onShowOnboarding),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(18.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Row(
                        modifier = Modifier.padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(40.dp)
                                .clip(CircleShape)
                                .background(LucidePalette.SurfaceVariant),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = LucideIcons.Lock,
                                contentDescription = null,
                                tint = LucidePalette.Accent,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                        Spacer(Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Karşılama ekranını göster",
                                color = LucidePalette.TextPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                text = "Account ID kartını ve Core durumunu tekrar aç",
                                color = LucidePalette.TextSecondary,
                                fontSize = 12.sp,
                            )
                        }
                        Icon(
                            imageVector = LucideIcons.ChevronRight,
                            contentDescription = null,
                            tint = LucidePalette.TextSecondary,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }

                Spacer(Modifier.height(16.dp))

                Text(
                    text = "Yerel sohbetler ChaCha20-Poly1305 ile şifrelenerek cihaz içinde lucide_local_state.enc dosyasında saklanır. Kurtarma ifadesi Android Keystore ile şifrelenir.",
                    color = LucidePalette.TextSecondary,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                )
            }
        }
    }
}

/** P2P taşıma modu seçim satırı. */
@Composable
private fun TransportOptionRow(
    icon: ImageVector,
    label: String,
    description: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .clickable(onClick = onClick),
        color = if (selected) LucidePalette.Accent.copy(alpha = 0.14f) else LucidePalette.SurfaceVariant,
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, if (selected) LucidePalette.Accent else LucidePalette.Outline),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = if (selected) LucidePalette.Accent else LucidePalette.TextSecondary,
                modifier = Modifier.size(18.dp),
            )
            Spacer(Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = label,
                    color = LucidePalette.TextPrimary,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = description,
                    color = LucidePalette.TextSecondary,
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                )
            }
            if (selected) {
                Spacer(Modifier.width(8.dp))
                Icon(
                    imageVector = LucideIcons.Check,
                    contentDescription = "Seçili",
                    tint = LucidePalette.Accent,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}

@Composable
private fun AppearanceStyleCard(
    selectedStyle: LucideUiStyle,
    selectedAccent: LucideExpressiveAccent,
    onSelectStyle: (LucideUiStyle) -> Unit,
    onSelectAccent: (LucideExpressiveAccent) -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val cardShape = RoundedCornerShape(tokens.cardRadius)
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .lucideGlassSurface(shape = cardShape, tokens = tokens, elevated = false),
    ) {
        Column(modifier = Modifier.padding(18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "GÖRÜNÜM & TASARIM STİLİ",
                    color = tokens.textSecondary,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.2.sp,
                    modifier = Modifier.weight(1f),
                )
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(50))
                        .background(tokens.accentContainer)
                        .padding(horizontal = 9.dp, vertical = 3.dp),
                ) {
                    Text(
                        text = selectedStyle.badge,
                        color = tokens.accent,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
            LucideUiStyle.entries.forEachIndexed { index, style ->
                val isSelected = style == selectedStyle
                val itemShape = RoundedCornerShape(14.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(itemShape)
                        .background(
                            if (isSelected) tokens.accentContainer.copy(alpha = 0.72f)
                            else tokens.surfaceVariant.copy(alpha = 0.45f),
                        )
                        .border(
                            width = if (isSelected) 1.2.dp else 0.7.dp,
                            color = if (isSelected) tokens.accent else tokens.outline.copy(alpha = 0.6f),
                            shape = itemShape,
                        )
                        .clickable { onSelectStyle(style) }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        modifier = Modifier
                            .size(18.dp)
                            .clip(CircleShape)
                            .background(if (isSelected) tokens.accent else tokens.surface)
                            .border(
                                width = 1.5.dp,
                                color = if (isSelected) tokens.accent else tokens.textSecondary,
                                shape = CircleShape,
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (isSelected) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(tokens.onAccent),
                            )
                        }
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = style.title,
                            color = tokens.textPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = style.subtitle,
                            color = tokens.textSecondary,
                            fontSize = 11.sp,
                            lineHeight = 15.sp,
                        )
                    }
                }
                if (index < LucideUiStyle.entries.lastIndex) {
                    Spacer(Modifier.height(8.dp))
                }
            }

            if (selectedStyle != LucideUiStyle.CLASSIC) {
                Spacer(Modifier.height(14.dp))
                Text(
                    text = "VURGU RENGİ",
                    color = tokens.textSecondary,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.1.sp,
                )
                Spacer(Modifier.height(8.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    LucideExpressiveAccent.entries
                        .filter { it.isAvailable() }
                        .forEach { accent ->
                            val isSelected = accent == selectedAccent
                            val chipShape = RoundedCornerShape(50)
                            Row(
                                modifier = Modifier
                                    .clip(chipShape)
                                    .background(
                                        if (isSelected) tokens.accentContainer
                                        else tokens.surfaceVariant.copy(alpha = 0.55f),
                                    )
                                    .border(
                                        width = if (isSelected) 1.2.dp else 0.7.dp,
                                        color = if (isSelected) tokens.accent else tokens.outline,
                                        shape = chipShape,
                                    )
                                    .clickable { onSelectAccent(accent) }
                                    .padding(horizontal = 10.dp, vertical = 7.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(12.dp)
                                        .clip(CircleShape)
                                        .background(accent.swatch),
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    text = accent.label,
                                    color = if (isSelected) tokens.textPrimary else tokens.textSecondary,
                                    fontSize = 12.sp,
                                    fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                )
                            }
                        }
                }
            }
        }
    }
}
