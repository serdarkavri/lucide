package com.lucide

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.bridge.NativeBridge
import uniffi.lucide_core.LucideNode
import uniffi.lucide_core.NodeConfig

private val LucideBg = Color(0xFF0B0F14)
private val LucideSurface = Color(0xFF131A22)
private val LucideAccent = Color(0xFF4ADE80)
private val LucideText = Color(0xFFE6EDF3)
private val LucideMuted = Color(0xFF8B98A5)
private val LucideError = Color(0xFFF87171)

private val LucideColors = darkColorScheme(
    primary = LucideAccent,
    background = LucideBg,
    surface = LucideSurface,
    onBackground = LucideText,
    onSurface = LucideText,
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(colorScheme = LucideColors) {
                PingScreen()
            }
        }
    }
}

private sealed interface PingResult {
    data class Ok(val value: String) : PingResult
    data class Error(val message: String) : PingResult
}

private fun pingCore(): PingResult = try {
    PingResult.Ok(NativeBridge.nativePing() ?: "(null)")
} catch (e: UnsatisfiedLinkError) {
    PingResult.Error(e.message ?: "liblucide_core.so yüklenemedi")
}

private sealed interface UniFfiResult {
    data class Ok(val accountId: String, val health: String) : UniFfiResult
    data class Error(val message: String) : UniFfiResult
}

private fun probeUniFfi(dataDir: String): UniFfiResult = try {
    val node = LucideNode.start(
        NodeConfig(
            dataDir = dataDir,
            dbKeyHex = "00".repeat(32),
            customRelays = emptyList(),
        )
    )
    try {
        UniFfiResult.Ok(
            accountId = node.accountId(),
            health = node.healthCheck(),
        )
    } finally {
        node.close()
    }
} catch (e: Throwable) {
    UniFfiResult.Error(e.message ?: e.javaClass.simpleName)
}

@Composable
private fun PingScreen() {
    val context = LocalContext.current
    val result = remember { pingCore() }
    val uniffi = remember { probeUniFfi(context.filesDir.absolutePath) }

    Surface(modifier = Modifier.fillMaxSize(), color = LucideBg) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(24.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "Lucide",
                color = LucideText,
                fontSize = 32.sp,
                fontWeight = FontWeight.Bold,
            )
            Spacer(Modifier.height(8.dp))
            Text(
                text = "P2P · E2EE · Telefon numarası yok",
                color = LucideMuted,
                fontSize = 13.sp,
            )
            Spacer(Modifier.height(32.dp))
            Surface(
                modifier = Modifier.fillMaxWidth(),
                color = LucideSurface,
                shape = RoundedCornerShape(16.dp),
            ) {
                Column(modifier = Modifier.padding(20.dp)) {
                    Text(
                        text = "Core ping (NativeBridge.nativePing)",
                        color = LucideMuted,
                        fontSize = 12.sp,
                    )
                    Spacer(Modifier.height(8.dp))
                    when (result) {
                        is PingResult.Ok -> Text(
                            text = result.value,
                            color = LucideAccent,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 18.sp,
                        )
                        is PingResult.Error -> Text(
                            text = "kullanılamıyor: ${result.message}",
                            color = LucideError,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 14.sp,
                        )
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            Surface(
                modifier = Modifier.fillMaxWidth(),
                color = LucideSurface,
                shape = RoundedCornerShape(16.dp),
            ) {
                Column(modifier = Modifier.padding(20.dp)) {
                    Text(
                        text = "UniFFI (LucideNode.start)",
                        color = LucideMuted,
                        fontSize = 12.sp,
                    )
                    Spacer(Modifier.height(8.dp))
                    when (uniffi) {
                        is UniFfiResult.Ok -> {
                            Text(
                                text = "accountId",
                                color = LucideMuted,
                                fontSize = 11.sp,
                            )
                            Text(
                                text = uniffi.accountId,
                                color = LucideText,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 13.sp,
                            )
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = "healthCheck",
                                color = LucideMuted,
                                fontSize = 11.sp,
                            )
                            Text(
                                text = uniffi.health,
                                color = LucideAccent,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 18.sp,
                            )
                        }
                        is UniFfiResult.Error -> Text(
                            text = "kullanılamıyor: ${uniffi.message}",
                            color = LucideError,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 14.sp,
                        )
                    }
                }
            }
        }
    }
}
