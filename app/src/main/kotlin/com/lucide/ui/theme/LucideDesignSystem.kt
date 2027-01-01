package com.lucide.ui.theme

import android.os.Build
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lucide.viewmodel.MainTab
import kotlin.math.abs

/**
 * Nagram X / Liquid Glass esinli Lucide arayuz stilleri.
 */
enum class LucideUiStyle(
    val title: String,
    val subtitle: String,
    val badge: String,
) {
    LIQUID_GLASS(
        title = "Liquid Glass",
        subtitle = "Koyu arduvaz yüzeyler, yarı saydam yüzen alt çubuk ve cam kapsüller",
        badge = "Cam",
    ),
    MATERIAL_3_EXPRESSIVE(
        title = "Material 3 Expressive",
        subtitle = "Yuvarlatılmış tonal kartlar, yaylı etkileşim ve renkli kapsayıcılar",
        badge = "M3E",
    ),
    MATERIAL_3_EXPRESSIVE_PLUS(
        title = "Material 3 Expressive+",
        subtitle = "Dinamik renk harmanı, hafif aurora derinlik ve cam vurgulu barlar",
        badge = "M3E+",
    ),
    CLASSIC(
        title = "Klasik Lucide",
        subtitle = "Düz yüksek kontrastlı koyu gizlilik arayüzü",
        badge = "Klasik",
    ),
}

/**
 * Vurgu rengi secenekleri (varsayilan: Nagram X referans mavi #2FA0F6).
 */
enum class LucideExpressiveAccent(
    val label: String,
    val swatch: Color,
    val isWallpaper: Boolean = false,
) {
    AZURE("Lucide Mavi", Color(0xFF2FA0F6)),
    EMERALD("Zümrüt Yeşil", Color(0xFF31F196)),
    WALLPAPER("Duvar Kağıdı", Color(0xFF8AB4F8), isWallpaper = true),
    ROSE("Gül", Color(0xFFFF8FA3)),
    CYAN("Buz Mavi", Color(0xFF4CC9F0)),
    AMBER("Kehribar", Color(0xFFF5A623)),
    VIOLET("Lila", Color(0xFFA78BFA)),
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
    val outgoingMeta: Color,
    val outgoingAccent: Color,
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
    val useAmbientBackdrop: Boolean get() = isExpressivePlus
    val useGlassChrome: Boolean get() = isLiquidGlass || isExpressivePlus
}

val LocalLucideUiStyle = staticCompositionLocalOf { LucideUiStyle.LIQUID_GLASS }

val LocalLucideTokens = staticCompositionLocalOf {
    buildLucideStyleTokens(
        style = LucideUiStyle.LIQUID_GLASS,
        accent = LucideExpressiveAccent.AZURE.swatch,
        surfaceBase = Color(0xFF121A22),
    )
}

internal fun readableContentOn(color: Color): Color =
    if (color.luminance() > 0.56f) Color(0xFF0A141E) else Color(0xFFFFFFFF)

internal fun buildLucideStyleTokens(
    style: LucideUiStyle,
    accent: Color,
    surfaceBase: Color,
): LucideStyleTokens {
    val onAccent = readableContentOn(accent)
    return when (style) {
        LucideUiStyle.LIQUID_GLASS -> {
            val bg = Color(0xFF121A22)
            val surface = Color(0xFF1C2632)
            val elevated = Color(0xFF212D3A)
            val variant = Color(0xFF263445)
            val accentContainer = lerp(Color(0xFF1B2836), accent, 0.25f)
            LucideStyleTokens(
                style = style,
                background = bg,
                surface = surface,
                surfaceElevated = elevated,
                surfaceVariant = variant,
                accent = accent,
                onAccent = onAccent,
                accentContainer = accentContainer,
                onAccentContainer = lerp(accent, Color.White, 0.34f),
                textPrimary = Color(0xFFF3F6FA),
                textSecondary = Color(0xFF7D8E9F),
                outline = Color(0xFF273545),
                error = LucidePalette.Error,
                glassFillTop = Color(0xFF1E2936).copy(alpha = 0.94f),
                glassFillBottom = Color(0xFF17212C).copy(alpha = 0.94f),
                glassRimStart = Color.White.copy(alpha = 0.14f),
                glassRimMid = Color.White.copy(alpha = 0.05f),
                glassRimEnd = accent.copy(alpha = 0.14f),
                ambientPrimary = accent.copy(alpha = 0.06f),
                ambientSecondary = Color(0xFF3390EC).copy(alpha = 0.05f),
                outgoingBubble = lerp(Color(0xFF1B3F66), accent, 0.52f),
                outgoingBubbleBorder = accent.copy(alpha = 0.48f),
                outgoingQuote = Color.Black.copy(alpha = 0.22f),
                outgoingMeta = Color.White.copy(alpha = 0.76f),
                outgoingAccent = lerp(accent, Color.White, 0.58f),
                incomingBubble = Color(0xFF1C2632),
                incomingBubbleBorder = Color(0xFF283747),
                cardRadius = 20.dp,
                pillRadius = 26.dp,
                bubbleRadius = 18.dp,
                fabRadius = 28.dp,
            )
        }

        LucideUiStyle.MATERIAL_3_EXPRESSIVE -> {
            val bg = lerp(surfaceBase, accent, 0.03f)
            val surface = Color(0xFF1C2632)
            val elevated = Color(0xFF222E3C)
            val variant = lerp(surface, accent, 0.16f)
            val accentContainer = lerp(surface, accent, 0.28f)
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
                textPrimary = Color(0xFFF3F6FA),
                textSecondary = Color(0xFF8C9CAC),
                outline = Color(0xFF2B3949),
                error = LucidePalette.Error,
                glassFillTop = elevated,
                glassFillBottom = surface,
                glassRimStart = accent.copy(alpha = 0.26f),
                glassRimMid = Color.White.copy(alpha = 0.08f),
                glassRimEnd = Color.White.copy(alpha = 0.06f),
                ambientPrimary = Color.Transparent,
                ambientSecondary = Color.Transparent,
                outgoingBubble = lerp(Color(0xFF1C3B5E), accent, 0.50f),
                outgoingBubbleBorder = accent.copy(alpha = 0.48f),
                outgoingQuote = Color.Black.copy(alpha = 0.22f),
                outgoingMeta = Color.White.copy(alpha = 0.76f),
                outgoingAccent = lerp(accent, Color.White, 0.56f),
                incomingBubble = surface,
                incomingBubbleBorder = Color(0xFF2B3949),
                cardRadius = 22.dp,
                pillRadius = 28.dp,
                bubbleRadius = 20.dp,
                fabRadius = 26.dp,
            )
        }

        LucideUiStyle.MATERIAL_3_EXPRESSIVE_PLUS -> {
            val bg = lerp(surfaceBase, accent, 0.045f)
            val surface = lerp(bg, Color.White, 0.065f)
            val elevated = lerp(bg, Color.White, 0.11f)
            val variant = lerp(bg, accent, 0.18f)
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
                onAccentContainer = lerp(accent, Color.White, 0.50f),
                textPrimary = Color(0xFFF5F8FC),
                textSecondary = Color(0xFF93A3B5),
                outline = accent.copy(alpha = 0.20f),
                error = LucidePalette.Error,
                glassFillTop = lerp(elevated, accent, 0.08f).copy(alpha = 0.90f),
                glassFillBottom = surface.copy(alpha = 0.88f),
                glassRimStart = accent.copy(alpha = 0.32f),
                glassRimMid = Color.White.copy(alpha = 0.10f),
                glassRimEnd = accent.copy(alpha = 0.18f),
                ambientPrimary = accent.copy(alpha = 0.14f),
                ambientSecondary = lerp(accent, Color(0xFF5B6CF9), 0.45f).copy(alpha = 0.10f),
                outgoingBubble = lerp(bg, accent, 0.48f),
                outgoingBubbleBorder = accent.copy(alpha = 0.54f),
                outgoingQuote = Color.Black.copy(alpha = 0.24f),
                outgoingMeta = Color.White.copy(alpha = 0.78f),
                outgoingAccent = lerp(accent, Color.White, 0.60f),
                incomingBubble = elevated.copy(alpha = 0.92f),
                incomingBubbleBorder = Color.White.copy(alpha = 0.12f),
                cardRadius = 24.dp,
                pillRadius = 28.dp,
                bubbleRadius = 22.dp,
                fabRadius = 28.dp,
            )
        }

        LucideUiStyle.CLASSIC -> LucideStyleTokens(
            style = style,
            background = LucidePalette.Background,
            surface = LucidePalette.Surface,
            surfaceElevated = LucidePalette.SurfaceVariant,
            surfaceVariant = LucidePalette.SurfaceVariant,
            accent = LucidePalette.Accent,
            onAccent = LucidePalette.OnAccent,
            accentContainer = Color(0xFF223548),
            onAccentContainer = Color(0xFF66B9F8),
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
            outgoingBubble = Color(0xFF225B8E),
            outgoingBubbleBorder = Color(0xFF3378B5),
            outgoingQuote = Color(0xFF173D61),
            outgoingMeta = Color.White.copy(alpha = 0.76f),
            outgoingAccent = Color(0xFF9BD4FF),
            incomingBubble = LucidePalette.Surface,
            incomingBubbleBorder = LucidePalette.Outline,
            cardRadius = 18.dp,
            pillRadius = 22.dp,
            bubbleRadius = 16.dp,
            fabRadius = 28.dp,
        )
    }
}

/**
 * Arka plan yuzeyi: Nagram X duz koyu arduvaz zemin (#121A22); M3E+ modunda hafif aurora derinlik.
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
 * Koyu arduvaz / yarı saydam cam yüzey modifier'ı.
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
                tokens.surfaceElevated.copy(alpha = 0.96f)
            } else {
                tokens.surface.copy(alpha = 0.96f)
            }
            val bottom = tintOverride?.copy(alpha = 0.18f) ?: if (elevated) {
                tokens.surface.copy(alpha = 0.95f)
            } else {
                tokens.surface.copy(alpha = 0.94f)
            }
            clipped
                .background(
                    brush = Brush.verticalGradient(listOf(top, bottom)),
                    shape = shape,
                )
                .border(
                    width = 0.75.dp,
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
            val bottom = tintOverride?.copy(alpha = 0.20f) ?: tokens.glassFillBottom
            clipped
                .background(
                    brush = Brush.verticalGradient(listOf(top, bottom)),
                    shape = shape,
                )
                .border(
                    width = 0.9.dp,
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
                .border(0.8.dp, tokens.outline.copy(alpha = 0.7f), shape)
        }

        else -> {
            val fill = tintOverride ?: tokens.surface
            clipped
                .background(fill, shape)
                .border(0.8.dp, tokens.outline, shape)
        }
    }
}

fun Modifier.lucidePressScale(
    pressed: Boolean,
    style: LucideUiStyle,
    pressedScale: Float = 0.975f,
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
 * Herhangi bir InteractionSource (Button, FAB, clickable) icin yayli basma olcegi.
 */
fun Modifier.lucideInteractiveScale(
    interactionSource: InteractionSource,
    pressedScale: Float = 0.94f,
): Modifier = composed {
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) pressedScale else 1f,
        animationSpec = spring(
            dampingRatio = 0.58f,
            stiffness = 620f,
        ),
        label = "lucideInteractiveScale",
    )
    graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * Tek satirda yayli basma tepkili tiklama (butonlar, secenek satirlari ve aksiyon kartlari).
 */
fun Modifier.lucideBouncyClick(
    enabled: Boolean = true,
    pressedScale: Float = 0.95f,
    showIndication: Boolean = true,
    onClick: () -> Unit,
): Modifier = composed {
    val interaction = remember { MutableInteractionSource() }
    val scaleMod = this.lucideInteractiveScale(interaction, pressedScale)
    if (showIndication) {
        scaleMod.clickable(
            interactionSource = interaction,
            indication = androidx.compose.foundation.LocalIndication.current,
            enabled = enabled,
            onClick = onClick,
        )
    } else {
        scaleMod.clickable(
            interactionSource = interaction,
            indication = null,
            enabled = enabled,
            onClick = onClick,
        )
    }
}

/** Nagram X referansindaki yuvarlatilmis gruplanmis kart (#1C2632). */
@Composable
fun LucideGroupedCard(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val tokens = LocalLucideTokens.current
    val shape = RoundedCornerShape(tokens.cardRadius)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .lucideGlassSurface(shape = shape, tokens = tokens, elevated = false),
        content = content,
    )
}

@Composable
fun LucideSectionDivider(startIndent: Dp = 64.dp) {
    val tokens = LocalLucideTokens.current
    HorizontalDivider(
        modifier = Modifier.padding(start = startIndent, end = 16.dp),
        thickness = 0.6.dp,
        color = tokens.outline.copy(alpha = 0.65f),
    )
}

/** Nagram X referansindaki kapsul arama cubugu ("Sohbetleri Ara" / "Kişileri Ara"). */
@Composable
fun LucideSearchPill(
    query: String,
    placeholder: String,
    onQueryChange: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val shape = RoundedCornerShape(24.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(44.dp)
            .clip(shape)
            .background(tokens.surfaceElevated)
            .border(0.6.dp, tokens.outline.copy(alpha = 0.45f), shape)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = LucideIcons.Search,
            contentDescription = null,
            tint = tokens.textSecondary,
            modifier = Modifier.size(19.dp),
        )
        Spacer(Modifier.width(12.dp))
        Box(
            modifier = Modifier.weight(1f),
            contentAlignment = Alignment.CenterStart,
        ) {
            if (query.isEmpty()) {
                Text(
                    text = placeholder,
                    color = tokens.textSecondary,
                    fontSize = 15.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                singleLine = true,
                cursorBrush = SolidColor(tokens.accent),
                textStyle = TextStyle(
                    color = tokens.textPrimary,
                    fontSize = 15.sp,
                ),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (query.isNotEmpty()) {
            Spacer(Modifier.width(8.dp))
            Box(
                modifier = Modifier
                    .size(26.dp)
                    .clip(CircleShape)
                    .clickable { onQueryChange("") },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = LucideIcons.X,
                    contentDescription = "Temizle",
                    tint = tokens.textSecondary,
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}

private val AvatarPalette = listOf(
    Color(0xFFE05A5A), // Coral Red (Profil "S")
    Color(0xFF4CA8E8), // Sky Blue
    Color(0xFF8B7AE6), // Soft Lavender
    Color(0xFFE89B48), // Warm Amber
    Color(0xFF3DBE78), // Fresh Green
    Color(0xFF3BB5D8), // Cyan Blue
)

fun avatarColorFor(seed: String, preferCoral: Boolean = false): Color {
    if (preferCoral || seed.isBlank()) return AvatarPalette[0]
    val idx = abs(seed.hashCode()) % AvatarPalette.size
    return AvatarPalette[idx]
}

fun initialsFor(name: String): String {
    val clean = name.trim().removePrefix("@").trim()
    if (clean.isEmpty()) return "L"
    val parts = clean.split(Regex("\\s+")).filter { it.isNotBlank() }
    return if (parts.size >= 2) {
        "${parts[0].first().uppercaseChar()}${parts[1].first().uppercaseChar()}"
    } else {
        clean.first().uppercaseChar().toString()
    }
}

/** Renkli dairesel avatar + opsiyonel TTL rozeti ("1g"/"24s") veya kamera rozeti. */
@Composable
fun LucideAvatar(
    name: String,
    seed: String = name,
    size: Dp = 52.dp,
    preferCoral: Boolean = false,
    iconOverlay: ImageVector? = null,
    ttlBadge: String? = null,
    showCameraBadge: Boolean = false,
    onlineDot: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val bg = remember(seed, preferCoral) { avatarColorFor(seed, preferCoral) }
    val initials = remember(name) { initialsFor(name) }

    Box(modifier = modifier.size(size)) {
        Box(
            modifier = Modifier
                .size(size)
                .clip(CircleShape)
                .background(bg),
            contentAlignment = Alignment.Center,
        ) {
            if (iconOverlay != null) {
                Icon(
                    imageVector = iconOverlay,
                    contentDescription = null,
                    tint = Color.White,
                    modifier = Modifier.size(size * 0.46f),
                )
            } else {
                Text(
                    text = initials,
                    color = Color.White,
                    fontSize = (size.value * 0.38f).sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                )
            }
        }
        if (showCameraBadge) {
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .size(30.dp)
                    .clip(CircleShape)
                    .background(tokens.accent)
                    .border(2.5.dp, tokens.background, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = LucideIcons.Camera,
                    contentDescription = null,
                    tint = Color.White,
                    modifier = Modifier.size(15.dp),
                )
            }
        } else if (!ttlBadge.isNullOrBlank()) {
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .clip(CircleShape)
                    .background(Color(0xFF1E2D3D))
                    .border(1.5.dp, tokens.background, CircleShape)
                    .padding(horizontal = 4.dp, vertical = 1.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = ttlBadge,
                    color = Color.White,
                    fontSize = 9.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        } else if (onlineDot) {
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .size(13.dp)
                    .clip(CircleShape)
                    .background(Color(0xFF34C759))
                    .border(2.dp, tokens.background, CircleShape),
            )
        }
    }
}

/** Ayarlar ve Kisiler ekranlarindaki renkli yuvarlak/kare ikon rozeti. */
@Composable
fun LucideCategoryIcon(
    icon: ImageVector,
    containerColor: Color,
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(CircleShape)
            .background(containerColor),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = Color.White,
            modifier = Modifier.size(size * 0.52f),
        )
    }
}

data class PillTabItem(
    val label: String,
    val badgeCount: Int = 0,
)

/**
 * Nagram X kapsul sekme cubugu: aktif sekmede mavi-arduvaz kapsul + opsiyonel sayac rozeti
 * (or. "Tüm Sohbetler 26 | Kişiler | Gruplar" veya "Kayıtlı Notlar | Paylaşılan Medya").
 */
@Composable
fun LucidePillTabStrip(
    items: List<PillTabItem>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val safeIndex = selectedIndex.coerceIn(0, (items.size - 1).coerceAtLeast(0))
    val containerShape = RoundedCornerShape(24.dp)
    val pillShape = RoundedCornerShape(20.dp)

    BoxWithConstraints(
        modifier = modifier
            .fillMaxWidth()
            .height(42.dp)
            .clip(containerShape)
            .background(tokens.surface)
            .border(0.6.dp, tokens.outline.copy(alpha = 0.5f), containerShape)
            .padding(3.dp),
    ) {
        val count = items.size.coerceAtLeast(1)
        val slotWidth = maxWidth / count
        val indicatorOffset by animateDpAsState(
            targetValue = slotWidth * safeIndex,
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 460f),
            label = "lucidePillTabOffset",
        )

        Box(
            modifier = Modifier
                .offset(x = indicatorOffset)
                .width(slotWidth)
                .fillMaxHeight()
                .clip(pillShape)
                .background(tokens.accentContainer)
                .border(0.6.dp, tokens.accent.copy(alpha = 0.25f), pillShape),
        )

        Row(modifier = Modifier.fillMaxWidth().fillMaxHeight()) {
            items.forEachIndexed { idx, item ->
                val isSelected = idx == safeIndex
                val interaction = remember { MutableInteractionSource() }
                val labelColor by animateColorAsState(
                    targetValue = if (isSelected) tokens.onAccentContainer else tokens.textSecondary,
                    animationSpec = tween(durationMillis = 190),
                    label = "pillTabLabelColor",
                )
                val badgeBg by animateColorAsState(
                    targetValue = if (isSelected) tokens.accent else tokens.surfaceVariant,
                    animationSpec = tween(durationMillis = 190),
                    label = "pillTabBadgeBg",
                )
                val badgeText by animateColorAsState(
                    targetValue = if (isSelected) tokens.onAccent else tokens.textSecondary,
                    animationSpec = tween(durationMillis = 190),
                    label = "pillTabBadgeText",
                )
                Row(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .lucideInteractiveScale(interaction, pressedScale = 0.93f)
                        .clip(pillShape)
                        .clickable(
                            interactionSource = interaction,
                            indication = null,
                            onClick = { onSelect(idx) },
                        )
                        .padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = item.label,
                        color = labelColor,
                        fontSize = 13.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (item.badgeCount > 0) {
                        Spacer(Modifier.width(5.dp))
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(10.dp))
                                .background(badgeBg)
                                .padding(horizontal = 6.dp, vertical = 1.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = if (item.badgeCount > 99) "99+" else item.badgeCount.toString(),
                                color = badgeText,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Geriye donuk uyumluluk icin sarmalayici. */
@Composable
fun LucideSegmentedPillBar(
    labels: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    LucidePillTabStrip(
        items = labels.map { PillTabItem(it) },
        selectedIndex = selectedIndex,
        onSelect = onSelect,
        modifier = modifier,
    )
}

/**
 * Nagram X referansindaki 4 sekmeli yuzen cam alt gezinme cubugu:
 * Kayan cam aktif kapsul gostergesi, yayli ikon/etiket gecisleri ve okunmamis rozeti.
 */
@Composable
fun LucideFloatingBottomBar(
    selectedTab: MainTab,
    totalUnread: Int,
    profileName: String,
    profileSeed: String,
    onSelectTab: (MainTab) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalLucideTokens.current
    val barShape = RoundedCornerShape(34.dp)
    val pillShape = RoundedCornerShape(28.dp)
    val tabs = remember {
        listOf(
            Triple(MainTab.CHATS, "Sohbetler", LucideIcons.MessageCircle),
            Triple(MainTab.CONTACTS, "Kişiler", LucideIcons.UserCircle),
            Triple(MainTab.SETTINGS, "Ayarlar", LucideIcons.Settings),
            Triple(MainTab.PROFILE, "Profil", LucideIcons.User),
        )
    }
    val selectedIndex = tabs.indexOfFirst { it.first == selectedTab }.coerceAtLeast(0)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 18.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .clip(barShape)
                .background(
                    brush = Brush.verticalGradient(
                        listOf(
                            tokens.surfaceElevated.copy(alpha = 0.94f),
                            tokens.surface.copy(alpha = 0.96f),
                        ),
                    ),
                )
                .border(
                    width = 0.9.dp,
                    brush = Brush.linearGradient(
                        listOf(
                            Color.White.copy(alpha = 0.16f),
                            Color.White.copy(alpha = 0.05f),
                            tokens.accent.copy(alpha = 0.18f),
                        ),
                    ),
                    shape = barShape,
                )
                .padding(horizontal = 6.dp, vertical = 5.dp),
        ) {
            val slotWidth = maxWidth / tabs.size
            val indicatorOffset by animateDpAsState(
                targetValue = slotWidth * selectedIndex,
                animationSpec = spring(
                    dampingRatio = 0.74f,
                    stiffness = 420f,
                ),
                label = "bottomBarPillOffset",
            )

            // Sekmeler arasinda suzulerek kayan cam aktif kapsul.
            Box(
                modifier = Modifier
                    .offset(x = indicatorOffset)
                    .width(slotWidth)
                    .fillMaxHeight()
                    .clip(pillShape)
                    .background(
                        brush = Brush.verticalGradient(
                            listOf(
                                tokens.accentContainer.copy(alpha = 0.96f),
                                tokens.accentContainer.copy(alpha = 0.78f),
                            ),
                        ),
                    )
                    .border(
                        width = 0.6.dp,
                        color = tokens.accent.copy(alpha = 0.28f),
                        shape = pillShape,
                    ),
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxHeight(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                tabs.forEach { (tab, label, icon) ->
                    val selected = tab == selectedTab
                    val interaction = remember { MutableInteractionSource() }
                    val iconScale by animateFloatAsState(
                        targetValue = if (selected) 1.10f else 1.0f,
                        animationSpec = spring(
                            dampingRatio = 0.56f,
                            stiffness = 460f,
                        ),
                        label = "bottomTabIconScale",
                    )
                    val iconLift by animateDpAsState(
                        targetValue = if (selected) (-1.5).dp else 0.dp,
                        animationSpec = spring(
                            dampingRatio = 0.65f,
                            stiffness = 480f,
                        ),
                        label = "bottomTabIconLift",
                    )
                    val tintColor by animateColorAsState(
                        targetValue = if (selected) tokens.accent else tokens.textPrimary.copy(alpha = 0.86f),
                        animationSpec = tween(durationMillis = 200),
                        label = "bottomTabTint",
                    )
                    val profileRingColor by animateColorAsState(
                        targetValue = if (selected) tokens.accent else Color.Transparent,
                        animationSpec = tween(durationMillis = 200),
                        label = "bottomTabProfileRing",
                    )
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .lucideInteractiveScale(interaction, pressedScale = 0.91f)
                            .clip(pillShape)
                            .clickable(
                                interactionSource = interaction,
                                indication = null,
                                onClick = { onSelectTab(tab) },
                            ),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .offset(y = iconLift)
                                .graphicsLayer {
                                    scaleX = iconScale
                                    scaleY = iconScale
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            if (tab == MainTab.PROFILE) {
                                Box(
                                    modifier = Modifier
                                        .clip(CircleShape)
                                        .border(1.4.dp, profileRingColor, CircleShape)
                                        .padding(1.5.dp),
                                ) {
                                    LucideAvatar(
                                        name = profileName.ifBlank { "S" },
                                        seed = profileSeed,
                                        size = 24.dp,
                                        preferCoral = true,
                                    )
                                }
                            } else {
                                Icon(
                                    imageVector = icon,
                                    contentDescription = label,
                                    tint = tintColor,
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                            if (tab == MainTab.CHATS && totalUnread > 0) {
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.TopEnd)
                                        .offset(x = 10.dp, y = (-5).dp)
                                        .widthIn(min = 18.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(tokens.accent)
                                        .padding(horizontal = 5.dp, vertical = 1.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = if (totalUnread > 99) "99+" else totalUnread.toString(),
                                        color = Color.White,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.Bold,
                                    )
                                }
                            }
                        }
                        Spacer(Modifier.height(2.dp))
                        Text(
                            text = label,
                            color = tintColor,
                            fontSize = 11.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}
