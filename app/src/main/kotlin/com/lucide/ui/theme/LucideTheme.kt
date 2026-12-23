package com.lucide.ui.theme

import android.os.Build
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Ozgun Lucide koyu gizlilik paleti (Klasik mod ve temel varsayilanlar).
 */
object LucidePalette {
    val Background = Color(0xFF0F1115)
    val Surface = Color(0xFF171A21)
    val SurfaceVariant = Color(0xFF222733)
    val Accent = Color(0xFF31F196)
    val TextPrimary = Color(0xFFF3F5F7)
    val TextSecondary = Color(0xFF8E97A8)
    val Outline = Color(0xFF2D3340)
    val Error = Color(0xFFFF5C6C)
    val OnAccent = Color(0xFF072016)
}

private val LucideTypography = Typography(
    headlineLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 30.sp,
        lineHeight = 36.sp,
        letterSpacing = 0.sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 30.sp,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 20.sp,
        lineHeight = 26.sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 15.sp,
        lineHeight = 22.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 19.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 18.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
    ),
)

/** UpChord esinli daha belirgin baslik ve ferah govde tipografisi. */
private val UpChordInspiredTypography = Typography(
    displayLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 34.sp,
        lineHeight = 40.sp,
        letterSpacing = (-0.6).sp,
    ),
    headlineLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 30.sp,
        lineHeight = 36.sp,
        letterSpacing = (-0.45).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        lineHeight = 30.sp,
        letterSpacing = (-0.3).sp,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 20.sp,
        lineHeight = 26.sp,
        letterSpacing = (-0.2).sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        letterSpacing = 0.05.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 15.sp,
        lineHeight = 22.sp,
        letterSpacing = 0.15.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 19.sp,
        letterSpacing = 0.2.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.15.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        letterSpacing = 0.25.sp,
    ),
)

/** Material 3 Expressive yuvarlatilmis sekil olcegi (UpChord ExpressiveShapes ile uyumlu). */
private val ExpressiveShapes = Shapes(
    extraSmall = RoundedCornerShape(10.dp),
    small = RoundedCornerShape(14.dp),
    medium = RoundedCornerShape(20.dp),
    large = RoundedCornerShape(26.dp),
    extraLarge = RoundedCornerShape(32.dp),
)

private val ClassicShapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(18.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

private fun colorSchemeFromTokens(tokens: LucideStyleTokens): ColorScheme = darkColorScheme(
    primary = tokens.accent,
    onPrimary = tokens.onAccent,
    primaryContainer = tokens.accentContainer,
    onPrimaryContainer = tokens.onAccentContainer,
    secondary = tokens.textSecondary,
    onSecondary = tokens.background,
    secondaryContainer = tokens.surfaceVariant,
    onSecondaryContainer = tokens.textPrimary,
    tertiary = tokens.accent,
    onTertiary = tokens.onAccent,
    background = tokens.background,
    onBackground = tokens.textPrimary,
    surface = tokens.surface,
    onSurface = tokens.textPrimary,
    surfaceVariant = tokens.surfaceVariant,
    onSurfaceVariant = tokens.textSecondary,
    surfaceTint = tokens.accent,
    surfaceContainerLowest = tokens.background,
    surfaceContainerLow = tokens.surface,
    surfaceContainer = tokens.surface,
    surfaceContainerHigh = tokens.surfaceElevated,
    surfaceContainerHighest = tokens.surfaceVariant,
    outline = tokens.outline,
    outlineVariant = tokens.outline,
    error = tokens.error,
    onError = tokens.background,
)

@Composable
fun LucideTheme(
    uiStyle: LucideUiStyle = LucideUiStyle.LIQUID_GLASS,
    expressiveAccent: LucideExpressiveAccent = LucideExpressiveAccent.EMERALD,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val dynamicScheme = remember(uiStyle, expressiveAccent, context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            (expressiveAccent.isWallpaper || (uiStyle == LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS && expressiveAccent == LucideExpressiveAccent.WALLPAPER))
        ) {
            runCatching { dynamicDarkColorScheme(context) }.getOrNull()
        } else {
            null
        }
    }

    val resolvedAccent = when {
        uiStyle == LucideUiStyle.CLASSIC -> LucidePalette.Accent
        dynamicScheme != null -> dynamicScheme.primary
        else -> expressiveAccent.swatch
    }
    val resolvedSurfaceBase = when {
        dynamicScheme != null -> dynamicScheme.background
        expressiveAccent == LucideExpressiveAccent.ROSE && uiStyle != LucideUiStyle.CLASSIC -> Color(0xFF1A1215)
        uiStyle == LucideUiStyle.MATERIAL_3_EXPRESSIVE -> Color(0xFF111319)
        uiStyle == LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS -> Color(0xFF0E1016)
        else -> Color(0xFF090B10)
    }

    val tokens = remember(uiStyle, resolvedAccent, resolvedSurfaceBase) {
        buildLucideStyleTokens(
            style = uiStyle,
            accent = resolvedAccent,
            surfaceBase = resolvedSurfaceBase,
        )
    }
    val colorScheme = remember(tokens) { colorSchemeFromTokens(tokens) }
    val shapes = if (uiStyle == LucideUiStyle.CLASSIC) ClassicShapes else ExpressiveShapes
    val typography = if (uiStyle == LucideUiStyle.CLASSIC) LucideTypography else UpChordInspiredTypography

    CompositionLocalProvider(
        LocalLucideUiStyle provides uiStyle,
        LocalLucideTokens provides tokens,
    ) {
        MaterialTheme(
            colorScheme = colorScheme,
            shapes = shapes,
            typography = typography,
            content = content,
        )
    }
}
