package com.lucide.ui.theme

import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * UpChord'un gorsel dilinden uyarlanan Lucide arayuz stilleri.
 */
enum class LucideUiStyle(
    val title: String,
    val subtitle: String,
    val badge: String,
) {
    LIQUID_GLASS(
        title = "Liquid Glass",
        subtitle = "Yarı saydam cam yüzeyler, yönlü kenar parıltısı ve yüzen seçici",
        badge = "Cam",
    ),
    MATERIAL_3_EXPRESSIVE(
        title = "Material 3 Expressive",
        subtitle = "Yuvarlatılmış tonal yüzeyler, yaylı etkileşim ve renkli kapsayıcılar",
        badge = "M3E",
    ),
    MATERIAL_3_EXPRESSIVE_PLUS(
        title = "Material 3 Expressive+",
        subtitle = "Dinamik renk harmanı, aurora derinlik ve cam vurgulu üst/alt barlar",
        badge = "M3E+",
    ),
    CLASSIC(
        title = "Klasik Lucide",
        subtitle = "Minimal koyu gizlilik arayüzü",
        badge = "Klasik",
    ),
}

/**
 * UpChord'un Expressive vurgu rengi secenekleri (Android 12+ Duvar Kagidi dahil).
 */
enum class LucideExpressiveAccent(
    val label: String,
    val swatch: Color,
    val isWallpaper: Boolean = false,
) {
    EMERALD("Lucide Yeşil", Color(0xFF31F196)),
    WALLPAPER("Duvar Kağıdı", Color(0xFF8AB4F8), isWallpaper = true),
    ROSE("UpChord Gül", Color(0xFFFFB3AE)),
    CYAN("Buz Mavi", Color(0xFF5CE1E6)),
    AMBER("Kehribar", Color(0xFFFFC266)),
    VIOLET("Lila", Color(0xFFC7A4FF)),
    ;

    fun isAvailable(sdkInt: Int = Build.VERSION.SDK_INT): Boolean =
        !isWallpaper || sdkInt >= Build.VERSION_CODES.S
}

@Immutable
data class LucideStyleTokens(
    val style: LucideUiStyle,
    val background: Color,
    val surface: Color,
    val surfaceElevated: Color,
    val surfaceVariant: Color,
    val accent: Color,
    val onAccent: Color,
    val accentContainer: Color,
    val onAccentContainer: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val outline: Color,
    val error: Color,
    val glassFillTop: Color,
    val glassFillBottom: Color,
    val glassRimStart: Color,
    val glassRimMid: Color,
    val glassRimEnd: Color,
    val ambientPrimary: Color,
    val ambientSecondary: Color,
    val outgoingBubble: Color,
    val outgoingBubbleBorder: Color,
    val outgoingQuote: Color,
    val incomingBubble: Color,
    val incomingBubbleBorder: Color,
    val cardRadius: Dp,
    val pillRadius: Dp,
    val bubbleRadius: Dp,
    val fabRadius: Dp,
) {
    val isLiquidGlass: Boolean get() = style == LucideUiStyle.LIQUID_GLASS
    val isExpressive: Boolean get() = style == LucideUiStyle.MATERIAL_3_EXPRESSIVE
    val isExpressivePlus: Boolean get() = style == LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS
    val isClassic: Boolean get() = style == LucideUiStyle.CLASSIC
    val useAmbientBackdrop: Boolean get() = isLiquidGlass || isExpressivePlus
    val useGlassChrome: Boolean get() = isLiquidGlass || isExpressivePlus
}

val LocalLucideUiStyle = staticCompositionLocalOf { LucideUiStyle.LIQUID_GLASS }

val LocalLucideTokens = staticCompositionLocalOf {
    buildLucideStyleTokens(
        style = LucideUiStyle.LIQUID_GLASS,
        accent = LucidePalette.Accent,
        surfaceBase = Color(0xFF0A0D12),
    )
}

internal fun readableContentOn(color: Color): Color =
    if (color.luminance() > 0.45f) Color(0xFF071610) else Color(0xFFF6F8FA)

internal fun buildLucideStyleTokens(
    style: LucideUiStyle,
    accent: Color,
    surfaceBase: Color,
): LucideStyleTokens {
    val onAccent = readableContentOn(accent)
    return when (style) {
        LucideUiStyle.LIQUID_GLASS -> {
            val bg = Color(0xFF080A0E)
            val surface = Color(0xFF12161F)
            val elevated = Color(0xFF191F2C)
            val variant = Color(0xFF212838)
            val accentContainer = lerp(bg, accent, 0.24f)
            LucideStyleTokens(
                style = style,
                background = bg,
                surface = surface,
                surfaceElevated = elevated,
                surfaceVariant = variant,
                accent = accent,
                onAccent = onAccent,
                accentContainer = accentContainer,
                onAccentContainer = lerp(accent, Color.White, 0.45f),
                textPrimary = Color(0xFFF5F7FA),
                textSecondary = Color(0xFF98A2B3),
                outline = Color.White.copy(alpha = 0.12f),
                error = LucidePalette.Error,
                glassFillTop = Color.White.copy(alpha = 0.10f),
                glassFillBottom = Color(0xFF10141C).copy(alpha = 0.62f),
                glassRimStart = Color.White.copy(alpha = 0.28f),
                glassRimMid = Color.White.copy(alpha = 0.06f),
                glassRimEnd = accent.copy(alpha = 0.20f),
                ambientPrimary = accent.copy(alpha = 0.15f),
                ambientSecondary = Color(0xFF4B7BFF).copy(alpha = 0.12f),
                outgoingBubble = lerp(Color(0xFF0C1814), accent, 0.26f).copy(alpha = 0.84f),
                outgoingBubbleBorder = accent.copy(alpha = 0.42f),
                outgoingQuote = Color.Black.copy(alpha = 0.28f),
                incomingBubble = Color(0xFF161B26).copy(alpha = 0.78f),
                incomingBubbleBorder = Color.White.copy(alpha = 0.14f),
                cardRadius = 22.dp,
                pillRadius = 28.dp,
                bubbleRadius = 20.dp,
                fabRadius = 22.dp,
            )
        }

        LucideUiStyle.MATERIAL_3_EXPRESSIVE -> {
            val bg = lerp(surfaceBase, accent, 0.03f)
            val surface = lerp(bg, Color.White, 0.06f)
            val elevated = lerp(bg, Color.White, 0.10f)
            val variant = lerp(bg, accent, 0.14f)
            val accentContainer = lerp(bg, accent, 0.30f)
            LucideStyleTokens(
                style = style,
                background = bg,
                surface = surface,
                surfaceElevated = elevated,
                surfaceVariant = variant,
                accent = accent,
                onAccent = onAccent,
                accentContainer = accentContainer,
                onAccentContainer = lerp(accent, Color.White, 0.55f),
                textPrimary = Color(0xFFF3F0F4),
                textSecondary = Color(0xFFB5B0BA),
                outline = lerp(bg, Color.White, 0.18f),
                error = LucidePalette.Error,
                glassFillTop = elevated,
                glassFillBottom = surface,
                glassRimStart = lerp(bg, accent, 0.34f),
                glassRimMid = lerp(bg, Color.White, 0.14f),
                glassRimEnd = lerp(bg, Color.White, 0.10f),
                ambientPrimary = Color.Transparent,
                ambientSecondary = Color.Transparent,
                outgoingBubble = lerp(bg, accent, 0.32f),
                outgoingBubbleBorder = lerp(bg, accent, 0.48f),
                outgoingQuote = lerp(bg, Color.Black, 0.28f),
                incomingBubble = elevated,
                incomingBubbleBorder = lerp(bg, Color.White, 0.14f),
                cardRadius = 24.dp,
                pillRadius = 28.dp,
                bubbleRadius = 22.dp,
                fabRadius = 20.dp,
            )
        }

        LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS -> {
            val bg = lerp(surfaceBase, accent, 0.045f)
            val surface = lerp(bg, Color.White, 0.07f)
            val elevated = lerp(bg, Color.White, 0.12f)
            val variant = lerp(bg, accent, 0.18f)
            val accentContainer = lerp(bg, accent, 0.34f)
            LucideStyleTokens(
                style = style,
                background = bg,
                surface = surface,
                surfaceElevated = elevated,
                surfaceVariant = variant,
                accent = accent,
                onAccent = onAccent,
                accentContainer = accentContainer,
                onAccentContainer = lerp(accent, Color.White, 0.60f),
                textPrimary = Color(0xFFF7F5FA),
                textSecondary = Color(0xFFB9B5C4),
                outline = accent.copy(alpha = 0.22f),
                error = LucidePalette.Error,
                glassFillTop = lerp(elevated, accent, 0.10f).copy(alpha = 0.82f),
                glassFillBottom = surface.copy(alpha = 0.78f),
                glassRimStart = accent.copy(alpha = 0.38f),
                glassRimMid = Color.White.copy(alpha = 0.12f),
                glassRimEnd = accent.copy(alpha = 0.22f),
                ambientPrimary = accent.copy(alpha = 0.20f),
                ambientSecondary = lerp(accent, Color(0xFFFF7AA8), 0.45f).copy(alpha = 0.14f),
                outgoingBubble = lerp(bg, accent, 0.35f).copy(alpha = 0.90f),
                outgoingBubbleBorder = accent.copy(alpha = 0.55f),
                outgoingQuote = Color.Black.copy(alpha = 0.26f),
                incomingBubble = elevated.copy(alpha = 0.86f),
                incomingBubbleBorder = Color.White.copy(alpha = 0.16f),
                cardRadius = 26.dp,
                pillRadius = 30.dp,
                bubbleRadius = 24.dp,
                fabRadius = 24.dp,
            )
        }

        LucideUiStyle.CLASSIC -> LucideStyleTokens(
            style = style,
            background = LucidePalette.Background,
            surface = LucidePalette.Surface,
            surfaceElevated = LucidePalette.Surface,
            surfaceVariant = LucidePalette.SurfaceVariant,
            accent = LucidePalette.Accent,
            onAccent = LucidePalette.OnAccent,
            accentContainer = LucidePalette.SurfaceVariant,
            onAccentContainer = LucidePalette.Accent,
            textPrimary = LucidePalette.TextPrimary,
            textSecondary = LucidePalette.TextSecondary,
            outline = LucidePalette.Outline,
            error = LucidePalette.Error,
            glassFillTop = LucidePalette.Surface,
            glassFillBottom = LucidePalette.Surface,
            glassRimStart = LucidePalette.Outline,
            glassRimMid = LucidePalette.Outline,
            glassRimEnd = LucidePalette.Outline,
            ambientPrimary = Color.Transparent,
            ambientSecondary = Color.Transparent,
            outgoingBubble = Color(0xFF123A29),
            outgoingBubbleBorder = Color(0xFF1F5C43),
            outgoingQuote = Color(0xFF0C2A1D),
            incomingBubble = LucidePalette.Surface,
            incomingBubbleBorder = LucidePalette.Outline,
            cardRadius = 16.dp,
            pillRadius = 14.dp,
            bubbleRadius = 16.dp,
            fabRadius = 18.dp,
        )
    }
}

/**
 * Liquid Glass ve Material 3 Expressive+ modlarinda cam yuzeylerin altinda
 * hafif derinlik ve isik kirilmasi hissi veren aurora arka plan.
 */
fun Modifier.lucideAmbientBackdrop(tokens: LucideStyleTokens): Modifier =
    background(tokens.background).drawBehind {
        if (!tokens.useAmbientBackdrop) return@drawBehind
        val w = size.width
        val h = size.height
        if (w <= 0f || h <= 0f) return@drawBehind
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(tokens.ambientPrimary, Color.Transparent),
                center = Offset(w * 0.16f, h * 0.08f),
                radius = w * 0.85f,
            ),
            radius = w * 0.85f,
            center = Offset(w * 0.16f, h * 0.08f),
        )
        drawCircle(
            brush = Brush.radialGradient(
                colors = listOf(tokens.ambientSecondary, Color.Transparent),
                center = Offset(w * 0.88f, h * 0.78f),
                radius = w * 0.80f,
            ),
            radius = w * 0.80f,
            center = Offset(w * 0.88f, h * 0.78f),
        )
    }

/**
 * UpChord'un Liquid Glass + Expressive yuzey dili:
 * - Liquid Glass: yarim saydam cam katmani + ust-sol yonlu parilti kenari
 * - Expressive+: tonal cam karisimi + yumusak vurgu pariltili kenar
 * - Expressive: Material 3 tonal yuzey + yuvarlatilmis cerceve
 * - Klasik: sade Lucide karti
 */
fun Modifier.lucideGlassSurface(
    shape: Shape,
    tokens: LucideStyleTokens,
    elevated: Boolean = false,
    tintOverride: Color? = null,
): Modifier {
    val clipped = clip(shape)
    return when {
        tokens.isLiquidGlass -> {
            val top = tintOverride?.copy(alpha = 0.24f) ?: if (elevated) {
                Color.White.copy(alpha = 0.13f)
            } else {
                tokens.glassFillTop
            }
            val bottom = tintOverride?.copy(alpha = 0.14f) ?: if (elevated) {
                Color(0xFF141925).copy(alpha = 0.72f)
            } else {
                tokens.glassFillBottom
            }
            clipped
                .background(
                    brush = Brush.verticalGradient(listOf(top, bottom)),
                    shape = shape,
                )
                .border(
                    width = 0.85.dp,
                    brush = Brush.linearGradient(
                        colors = listOf(
                            tokens.glassRimStart,
                            tokens.glassRimMid,
                            tokens.glassRimEnd,
                        ),
                    ),
                    shape = shape,
                )
        }

        tokens.isExpressivePlus -> {
            val top = tintOverride?.copy(alpha = 0.30f) ?: tokens.glassFillTop
            val bottom = tintOverride?.copy(alpha = 0.18f) ?: tokens.glassFillBottom
            clipped
                .background(
                    brush = Brush.verticalGradient(listOf(top, bottom)),
                    shape = shape,
                )
                .border(
                    width = 1.dp,
                    brush = Brush.linearGradient(
                        colors = listOf(
                            tokens.glassRimStart,
                            tokens.glassRimMid,
                            tokens.glassRimEnd,
                        ),
                    ),
                    shape = shape,
                )
        }

        tokens.isExpressive -> {
            val fill = tintOverride ?: if (elevated) tokens.surfaceElevated else tokens.surface
            clipped
                .background(fill, shape)
                .border(1.dp, tokens.outline.copy(alpha = 0.7f), shape)
        }

        else -> {
            val fill = tintOverride ?: tokens.surface
            clipped
                .background(fill, shape)
                .border(1.dp, tokens.outline, shape)
        }
    }
}

/**
 * Material 3 Expressive ve Liquid Glass icin yayli dokunma tepkisi.
 */
fun Modifier.lucidePressScale(
    pressed: Boolean,
    style: LucideUiStyle,
    pressedScale: Float = 0.972f,
): Modifier = composed {
    if (style == LucideUiStyle.CLASSIC) return@composed this
    val scale by animateFloatAsState(
        targetValue = if (pressed) pressedScale else 1f,
        animationSpec = spring(
            dampingRatio = Spring.DampingRatioMediumBouncy,
            stiffness = Spring.StiffnessMedium,
        ),
        label = "lucidePressScale",
    )
    graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * UpChord'un kayan cam secici kapsulunden (GlassSelectionPill) esinlenen
 * yayli klasor secim cubugu.
 */
@Composable
fun LucideSegmentedPillBar(
    labels: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val safeIndex = selectedIndex.coerceIn(0, (labels.size - 1).coerceAtLeast(0))
    val containerShape = RoundedCornerShape(tokens.pillRadius)
    val pillShape = RoundedCornerShape((tokens.pillRadius - 4.dp).coerceAtLeast(12.dp))

    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .height(44.dp)
            .lucideGlassSurface(shape = containerShape, tokens = tokens, elevated = false)
            .padding(4.dp),
    ) {
        val count = labels.size.coerceAtLeast(1)
        val slotWidth = maxWidth / count
        val indicatorOffset by animateDpAsState(
            targetValue = slotWidth * safeIndex,
            animationSpec = spring(
                dampingRatio = 0.74f,
                stiffness = 420f,
            ),
            label = "lucideSegmentedOffset",
        )

        val pillModifier = when (tokens.style) {
            LucideUiStyle.LIQUID_GLASS -> Modifier
                .offset(x = indicatorOffset)
                .width(slotWidth)
                .fillMaxHeight()
                .clip(pillShape)
                .background(
                    brush = Brush.verticalGradient(
                        listOf(
                            Color.White.copy(alpha = 0.22f),
                            tokens.accent.copy(alpha = 0.22f),
                        ),
                    ),
                )
                .border(
                    width = 0.8.dp,
                    brush = Brush.linearGradient(
                        listOf(
                            Color.White.copy(alpha = 0.36f),
                            tokens.accent.copy(alpha = 0.32f),
                        ),
                    ),
                    shape = pillShape,
                )

            LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS -> Modifier
                .offset(x = indicatorOffset)
                .width(slotWidth)
                .fillMaxHeight()
                .clip(pillShape)
                .background(
                    brush = Brush.horizontalGradient(
                        listOf(
                            tokens.accentContainer,
                            lerp(tokens.accentContainer, tokens.accent, 0.25f),
                        ),
                    ),
                )
                .border(0.9.dp, tokens.accent.copy(alpha = 0.45f), pillShape)

            else -> Modifier
                .offset(x = indicatorOffset)
                .width(slotWidth)
                .fillMaxHeight()
                .clip(pillShape)
                .background(tokens.accentContainer)
        }

        Box(modifier = pillModifier)

        Row(modifier = Modifier.fillMaxWidth().fillMaxHeight()) {
            labels.forEachIndexed { idx, label ->
                val isSelected = idx == safeIndex
                val interaction = remember { MutableInteractionSource() }
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(pillShape)
                        .clickable(
                            interactionSource = interaction,
                            indication = null,
                            onClick = { onSelect(idx) },
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = label,
                        color = when {
                            isSelected && tokens.isLiquidGlass -> Color.White
                            isSelected -> tokens.onAccentContainer
                            else -> tokens.textSecondary
                        },
                        fontSize = 13.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
