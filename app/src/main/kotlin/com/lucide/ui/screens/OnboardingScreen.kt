package com.lucide.ui.screens

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.data.LocalChatStore
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.LucidePalette
import com.lucide.viewmodel.CoreStatus
import kotlinx.coroutines.delay

@Composable
fun OnboardingScreen(
    core: CoreStatus,
    seedPhrase: String?,
    restoreInProgress: Boolean,
    restoreError: String?,
    restoreSuccess: Boolean,
    onRevealSeed: () -> Unit,
    onHideSeed: () -> Unit,
    onRestore: (String) -> Unit,
    onContinue: () -> Unit,
    onRetry: () -> Unit,
) {
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }
    val ready = core as? CoreStatus.Ready

    LaunchedEffect(copied) {
        if (copied) {
            delay(1800)
            copied = false
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = LucidePalette.Background) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding(),
        ) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 24.dp, vertical = 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .size(72.dp)
                        .clip(CircleShape)
                        .background(LucidePalette.SurfaceVariant),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = LucideIcons.Lock,
                        contentDescription = null,
                        tint = LucidePalette.Accent,
                        modifier = Modifier.size(32.dp),
                    )
                }
                Spacer(Modifier.height(20.dp))
                Text(
                    text = "Lucide",
                    color = LucidePalette.TextPrimary,
                    fontSize = 34.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.5.sp,
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    text = "Telefon numarasız, uçtan uca şifreli P2P mesajlaşma.",
                    color = LucidePalette.TextSecondary,
                    fontSize = 14.sp,
                    lineHeight = 20.sp,
                    textAlign = TextAlign.Center,
                )
                Spacer(Modifier.height(28.dp))
                Surface(
                    modifier = Modifier.fillMaxWidth(),
                    color = LucidePalette.Surface,
                    shape = RoundedCornerShape(20.dp),
                    border = BorderStroke(1.dp, LucidePalette.Outline),
                ) {
                    Column(modifier = Modifier.padding(20.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = "ACCOUNT ID",
                                color = LucidePalette.TextSecondary,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = 1.2.sp,
                                modifier = Modifier.weight(1f),
                            )
                            CoreBadge(core)
                        }
                        Spacer(Modifier.height(14.dp))
                        when (core) {
                            CoreStatus.Loading -> Row(verticalAlignment = Alignment.CenterVertically) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(18.dp),
                                    color = LucidePalette.Accent,
                                    strokeWidth = 2.dp,
                                )
                                Spacer(Modifier.width(10.dp))
                                Text(
                                    text = "Kimlik yükleniyor…",
                                    color = LucidePalette.TextSecondary,
                                    fontSize = 13.sp,
                                )
                            }
                            is CoreStatus.Ready -> {
                                Text(
                                    text = LocalChatStore.groupAccountId(core.accountId),
                                    color = LucidePalette.TextPrimary,
                                    fontFamily = FontFamily.Monospace,
                                    fontSize = 13.sp,
                                    lineHeight = 21.sp,
                                )
                                Spacer(Modifier.height(14.dp))
                                Surface(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(12.dp))
                                        .clickable {
                                            copyToClipboard(context, "Lucide Account ID", core.accountId)
                                            copied = true
                                        },
                                    color = if (copied) LucidePalette.Accent else LucidePalette.SurfaceVariant,
                                    shape = RoundedCornerShape(12.dp),
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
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
                                            text = if (copied) "Kopyalandı" else "Account ID'yi kopyala",
                                            color = if (copied) LucidePalette.OnAccent else LucidePalette.TextPrimary,
                                            fontSize = 13.sp,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                    }
                                }
                            }
                            is CoreStatus.Error -> {
                                Text(
                                    text = "Core başlatılamadı: ${core.message}",
                                    color = LucidePalette.Error,
                                    fontSize = 13.sp,
                                    lineHeight = 19.sp,
                                )
                                Spacer(Modifier.height(8.dp))
                                TextButton(onClick = onRetry) {
                                    Text(text = "Tekrar Dene", color = LucidePalette.Accent)
                                }
                            }
                        }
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
                Spacer(Modifier.height(16.dp))
                Text(
                    text = "Kimliğiniz cihazınızda üretilir. Telefon numarası veya e-posta istenmez.",
                    color = LucidePalette.TextSecondary,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                    textAlign = TextAlign.Center,
                )
            }
            Button(
                onClick = onContinue,
                enabled = ready != null,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp, vertical = 16.dp)
                    .height(54.dp),
                shape = RoundedCornerShape(16.dp),
            ) {
                Text(
                    text = if (ready != null) "Devam Et" else "Core hazırlanıyor…",
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 16.sp,
                )
            }
        }
    }
}

/**
 * 12 kelimelik BIP-39 kurtarma ifadesi kartı: varsayılan gizli,
 * "Göster / Gizle / Kopyala" kontrollü.
 */
@Composable
internal fun RecoverySeedCard(
    seedPhrase: String?,
    onReveal: () -> Unit,
    onHide: () -> Unit,
) {
    val context = LocalContext.current
    var copied by remember { mutableStateOf(false) }

    LaunchedEffect(copied) {
        if (copied) {
            delay(1800)
            copied = false
        }
    }

    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = LucidePalette.Surface,
        shape = RoundedCornerShape(18.dp),
        border = BorderStroke(1.dp, LucidePalette.Outline),
    ) {
        Column(modifier = Modifier.padding(18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(LucidePalette.SurfaceVariant),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = LucideIcons.Lock,
                        contentDescription = null,
                        tint = LucidePalette.Accent,
                        modifier = Modifier.size(18.dp),
                    )
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "12 KELİMELİK KURTARMA İFADESİ",
                        color = LucidePalette.TextPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "Cihazınızda şifreli saklanır. Hesabınızın tek yedeği budur, kimseyle paylaşmayın.",
                        color = LucidePalette.TextSecondary,
                        fontSize = 12.sp,
                        lineHeight = 17.sp,
                    )
                }
            }
            Spacer(Modifier.height(14.dp))
            if (seedPhrase == null) {
                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .clickable(onClick = onReveal),
                    color = LucidePalette.SurfaceVariant,
                    shape = RoundedCornerShape(12.dp),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            imageVector = LucideIcons.Eye,
                            contentDescription = null,
                            tint = LucidePalette.TextPrimary,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = "Göster",
                            color = LucidePalette.TextPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            } else {
                Text(
                    text = seedPhrase!!,
                    color = LucidePalette.TextPrimary,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp,
                    lineHeight = 21.sp,
                )
                Spacer(Modifier.height(12.dp))
                Row {
                    Surface(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable {
                                copyToClipboard(context, "Lucide Kurtarma İfadesi", seedPhrase)
                                copied = true
                            },
                        color = if (copied) LucidePalette.Accent else LucidePalette.SurfaceVariant,
                        shape = RoundedCornerShape(12.dp),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.Center,
                        ) {
                            Icon(
                                imageVector = if (copied) LucideIcons.Check else LucideIcons.Copy,
                                contentDescription = null,
                                tint = if (copied) LucidePalette.OnAccent else LucidePalette.TextPrimary,
                                modifier = Modifier.size(16.dp),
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
                    Spacer(Modifier.width(8.dp))
                    Surface(
                        modifier = Modifier
                            .clip(RoundedCornerShape(12.dp))
                            .clickable(onClick = onHide),
                        color = LucidePalette.SurfaceVariant,
                        shape = RoundedCornerShape(12.dp),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = LucideIcons.EyeOff,
                                contentDescription = null,
                                tint = LucidePalette.TextPrimary,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = "Gizle",
                                color = LucidePalette.TextPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * "Mevcut 12 Kelime ile Hesabı Geri Yükle" bölümü: ifade girişi + BIP-39 doğrulama.
 */
@Composable
internal fun RestoreAccountCard(
    restoreInProgress: Boolean,
    restoreError: String?,
    restoreSuccess: Boolean,
    onRestore: (String) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    var phrase by remember { mutableStateOf("") }

    Surface(
        modifier = Modifier.fillMaxWidth(),
        color = LucidePalette.Surface,
        shape = RoundedCornerShape(18.dp),
        border = BorderStroke(1.dp, LucidePalette.Outline),
    ) {
        Column(modifier = Modifier.padding(18.dp)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { expanded = !expanded },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(LucidePalette.SurfaceVariant),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = LucideIcons.KeyRound,
                        contentDescription = null,
                        tint = LucidePalette.Accent,
                        modifier = Modifier.size(18.dp),
                    )
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Mevcut 12 Kelime ile Hesabı Geri Yükle",
                        color = LucidePalette.TextPrimary,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = "Bu cihazdaki kimliği kurtarma ifadenizle değiştirir.",
                        color = LucidePalette.TextSecondary,
                        fontSize = 12.sp,
                    )
                }
                Icon(
                    imageVector = LucideIcons.ChevronDown,
                    contentDescription = null,
                    tint = LucidePalette.TextSecondary,
                    modifier = Modifier.size(18.dp),
                )
            }
            if (expanded) {
                Spacer(Modifier.height(14.dp))
                OutlinedTextField(
                    value = phrase,
                    onValueChange = { phrase = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Kurtarma ifadesi") },
                    placeholder = { Text("12 kelimeyi boşlukla ayırarak yazın") },
                    minLines = 3,
                    maxLines = 5,
                    textStyle = TextStyle(
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                    ),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None),
                )
                if (restoreError != null) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = restoreError,
                        color = LucidePalette.Error,
                        fontSize = 12.sp,
                        lineHeight = 18.sp,
                    )
                }
                if (restoreSuccess) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = "Hesap geri yüklendi. Yeni Account ID yukarıda görünüyor.",
                        color = LucidePalette.Accent,
                        fontSize = 12.sp,
                        lineHeight = 18.sp,
                    )
                }
                Spacer(Modifier.height(12.dp))
                Button(
                    onClick = { onRestore(phrase) },
                    enabled = !restoreInProgress && phrase.isNotBlank(),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp),
                    shape = RoundedCornerShape(14.dp),
                ) {
                    if (restoreInProgress) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(18.dp),
                            color = LucidePalette.OnAccent,
                            strokeWidth = 2.dp,
                        )
                    } else {
                        Text(
                            text = "Geri Yükle",
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CoreBadge(core: CoreStatus) {
    val badgeColor = when (core) {
        CoreStatus.Loading -> LucidePalette.TextSecondary
        is CoreStatus.Ready -> LucidePalette.Accent
        is CoreStatus.Error -> LucidePalette.Error
    }
    val label = when (core) {
        CoreStatus.Loading -> "bekleniyor"
        is CoreStatus.Ready -> core.health
        is CoreStatus.Error -> "hata"
    }
    Row(
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(LucidePalette.SurfaceVariant)
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(7.dp)
                .clip(CircleShape)
                .background(badgeColor),
        )
        Spacer(Modifier.width(6.dp))
        Text(
            text = label,
            color = badgeColor,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            fontFamily = if (core is CoreStatus.Ready) FontFamily.Monospace else FontFamily.SansSerif,
        )
    }
}

private const val CLIPBOARD_CLEAR_DELAY_MS = 30_000L

internal fun copyToClipboard(context: Context, label: String, text: String) {
    val appContext = context.applicationContext
    val manager = appContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
    val clip = ClipData.newPlainText(label, text)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        clip.description.extras = PersistableBundle().apply {
            putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
        }
    }
    manager.setPrimaryClip(clip)
    Handler(Looper.getMainLooper()).postDelayed({
        runCatching {
            val current = manager.primaryClip
            val currentText = current
                ?.takeIf { it.itemCount > 0 }
                ?.getItemAt(0)
                ?.coerceToText(appContext)
                ?.toString()
            if (currentText == text) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    manager.clearPrimaryClip()
                } else {
                    manager.setPrimaryClip(ClipData.newPlainText("", ""))
                }
            }
        }
    }, CLIPBOARD_CLEAR_DELAY_MS)
}
