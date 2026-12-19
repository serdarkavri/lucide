package com.lucide.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/**
 * Session Android'den esinlenen ozgun Lucide koyu gizlilik paleti.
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

private val LucideDarkColorScheme = darkColorScheme(
    primary = LucidePalette.Accent,
    onPrimary = LucidePalette.OnAccent,
    primaryContainer = LucidePalette.SurfaceVariant,
    onPrimaryContainer = LucidePalette.Accent,
    secondary = LucidePalette.TextSecondary,
    onSecondary = LucidePalette.Background,
    secondaryContainer = LucidePalette.SurfaceVariant,
    onSecondaryContainer = LucidePalette.TextPrimary,
    tertiary = LucidePalette.Accent,
    onTertiary = LucidePalette.OnAccent,
    background = LucidePalette.Background,
    onBackground = LucidePalette.TextPrimary,
    surface = LucidePalette.Surface,
    onSurface = LucidePalette.TextPrimary,
    surfaceVariant = LucidePalette.SurfaceVariant,
    onSurfaceVariant = LucidePalette.TextSecondary,
    surfaceTint = LucidePalette.Accent,
    surfaceContainerLowest = LucidePalette.Background,
    surfaceContainerLow = LucidePalette.Surface,
    surfaceContainer = LucidePalette.Surface,
    surfaceContainerHigh = LucidePalette.SurfaceVariant,
    surfaceContainerHighest = LucidePalette.SurfaceVariant,
    outline = LucidePalette.Outline,
    outlineVariant = LucidePalette.Outline,
    error = LucidePalette.Error,
    onError = LucidePalette.Background,
)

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
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 15.sp,
    ),
)

@Composable
fun LucideTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = LucideDarkColorScheme,
        typography = LucideTypography,
        content = content,
    )
}
