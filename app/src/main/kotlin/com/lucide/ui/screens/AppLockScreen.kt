package com.lucide.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.bridge.PinVerifyResult
import com.lucide.ui.theme.LocalLucideTokens
import com.lucide.ui.theme.LucideIcons
import com.lucide.ui.theme.lucideAmbientBackdrop
import com.lucide.ui.theme.lucideGlassSurface
import com.lucide.ui.theme.lucidePressScale
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Faz 8.1 / 9: Liquid Glass / Material 3 Expressive+ uyumlu 6 haneli gizlilik kilit ekrani.
 */
@Composable
fun AppLockScreen(
    initialLockoutMs: Long = 0L,
    onVerifyPin: suspend (String) -> PinVerifyResult,
) {
    val tokens = LocalLucideTokens.current
    val scope = rememberCoroutineScope()
    var entered by remember { mutableStateOf("") }
    var errorMessage by remember { mutableStateOf<String?>(null) }
    var verifying by remember { mutableStateOf(false) }
    var lockoutRemainingSec by remember {
        mutableIntStateOf(((initialLockoutMs + 999L) / 1000L).toInt().coerceAtLeast(0))
    }

    LaunchedEffect(lockoutRemainingSec) {
        if (lockoutRemainingSec > 0) {
            delay(1000L)
            lockoutRemainingSec -= 1
        }
    }

    fun pushDigit(digit: String) {
        if (verifying || lockoutRemainingSec > 0 || entered.length >= 6) return
        errorMessage = null
        val next = entered + digit
        entered = next
        if (next.length == 6) {
            verifying = true
            scope.launch {
                val result = onVerifyPin(next)
                verifying = false
                if (!result.success) {
                    entered = ""
                    if (result.lockoutRemainingMs > 0L) {
                        lockoutRemainingSec = ((result.lockoutRemainingMs + 999L) / 1000L).toInt().coerceAtLeast(1)
                        errorMessage = "Çok fazla hatalı deneme"
                    } else {
                        errorMessage = "PIN hatalı, tekrar deneyin (${result.failedAttempts}/5)"
                    }
                }
            }
        }
    }

    val statusText = when {
        lockoutRemainingSec > 0 -> "Çok fazla hatalı deneme — ${lockoutRemainingSec}sn bekleyin"
        verifying -> "Doğrulanıyor…"
        errorMessage != null -> errorMessage!!
        else -> "Devam etmek için 6 haneli PIN kodunu girin"
    }
    val statusColor = when {
        lockoutRemainingSec > 0 || errorMessage != null -> tokens.error
        else -> tokens.textSecondary
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .lucideAmbientBackdrop(tokens)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 28.dp, vertical = 24.dp),
    ) {
        Column(
            modifier = Modifier.fillMaxSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(
                modifier = Modifier.padding(top = 42.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    modifier = Modifier
                        .size(64.dp)
                        .lucideGlassSurface(CircleShape, tokens, elevated = true),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = LucideIcons.Lock,
                        contentDescription = null,
                        tint = tokens.accent,
                        modifier = Modifier.size(28.dp),
                    )
                }
                Spacer(Modifier.height(18.dp))
                Text(
                    text = "Lucide Kilitli",
                    color = tokens.textPrimary,
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.4).sp,
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    text = statusText,
                    color = statusColor,
                    fontSize = 13.sp,
                )
                Spacer(Modifier.height(28.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    repeat(6) { index ->
                        val filled = index < entered.length
                        Box(
                            modifier = Modifier
                                .size(14.dp)
                                .clip(CircleShape)
                                .background(if (filled) tokens.accent else tokens.surfaceVariant)
                                .border(
                                    width = 1.dp,
                                    color = if (filled) tokens.accent else tokens.outline,
                                    shape = CircleShape,
                                ),
                        )
                    }
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                val rows = listOf(
                    listOf("1", "2", "3"),
                    listOf("4", "5", "6"),
                    listOf("7", "8", "9"),
                    listOf("", "0", "⌫"),
                )
                rows.forEach { row ->
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(22.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        row.forEach { key ->
                            if (key.isEmpty()) {
                                Spacer(Modifier.size(72.dp))
                            } else {
                                PinKeyButton(
                                    label = key,
                                    onClick = {
                                        if (verifying || lockoutRemainingSec > 0) return@PinKeyButton
                                        if (key == "⌫") {
                                            if (entered.isNotEmpty()) {
                                                entered = entered.dropLast(1)
                                            }
                                            errorMessage = null
                                        } else {
                                            pushDigit(key)
                                        }
                                    },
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
private fun PinKeyButton(
    label: String,
    onClick: () -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    Box(
        modifier = Modifier
            .size(72.dp)
            .lucidePressScale(pressed, tokens.style, pressedScale = 0.92f)
            .lucideGlassSurface(CircleShape, tokens, elevated = true)
            .clickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = tokens.textPrimary,
            fontSize = if (label == "⌫") 22.sp else 26.sp,
            fontWeight = FontWeight.SemiBold,
        )
    }
}
