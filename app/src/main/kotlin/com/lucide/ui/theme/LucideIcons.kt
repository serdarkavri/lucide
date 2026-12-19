package com.lucide.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * Lucide ikon seti icin bagimlilik gerektirmeyen ozgun 24x24 cizgi ikonlari.
 */
object LucideIcons {
    val Search: ImageVector by lazy {
        strokeIcon("Search") {
            circle(11f, 11f, 7f)
            moveTo(20f, 20f)
            lineTo(16.1f, 16.1f)
        }
    }

    val Plus: ImageVector by lazy {
        strokeIcon("Plus") {
            moveTo(12f, 5f)
            lineTo(12f, 19f)
            moveTo(5f, 12f)
            lineTo(19f, 12f)
        }
    }

    val Bookmark: ImageVector by lazy {
        strokeIcon("Bookmark") {
            moveTo(19f, 21f)
            lineTo(12f, 16f)
            lineTo(5f, 21f)
            lineTo(5f, 4f)
            lineTo(19f, 4f)
            close()
        }
    }

    val User: ImageVector by lazy {
        strokeIcon("User") {
            circle(12f, 8f, 4f)
            moveTo(4f, 21f)
            lineTo(4f, 19.5f)
            lineTo(8f, 15.5f)
            lineTo(16f, 15.5f)
            lineTo(20f, 19.5f)
            lineTo(20f, 21f)
        }
    }

    val Users: ImageVector by lazy {
        strokeIcon("Users") {
            circle(9f, 8f, 3.5f)
            circle(17f, 9f, 2.5f)
            moveTo(2.5f, 20f)
            lineTo(2.5f, 18.5f)
            lineTo(6f, 15f)
            lineTo(12f, 15f)
            lineTo(14f, 17f)
            moveTo(15.5f, 15f)
            lineTo(18f, 15f)
            lineTo(21.5f, 18f)
            lineTo(21.5f, 20f)
        }
    }

    val Megaphone: ImageVector by lazy {
        strokeIcon("Megaphone") {
            moveTo(3f, 11f)
            lineTo(21f, 5f)
            lineTo(21f, 17f)
            lineTo(3f, 13f)
            close()
            moveTo(8f, 14.2f)
            lineTo(9.5f, 19.5f)
            lineTo(13f, 19.5f)
            lineTo(11.6f, 15.2f)
        }
    }

    val Sliders: ImageVector by lazy {
        strokeIcon("Sliders") {
            moveTo(4f, 6f)
            lineTo(20f, 6f)
            moveTo(4f, 12f)
            lineTo(20f, 12f)
            moveTo(4f, 18f)
            lineTo(20f, 18f)
            circle(9f, 6f, 2f)
            circle(15f, 12f, 2f)
            circle(7f, 18f, 2f)
        }
    }

    val Copy: ImageVector by lazy {
        strokeIcon("Copy") {
            moveTo(9f, 9f)
            lineTo(20f, 9f)
            lineTo(20f, 21f)
            lineTo(9f, 21f)
            close()
            moveTo(15f, 5f)
            lineTo(4f, 5f)
            lineTo(4f, 16f)
        }
    }

    val Check: ImageVector by lazy {
        strokeIcon("Check") {
            moveTo(20f, 6f)
            lineTo(9f, 17f)
            lineTo(4f, 12f)
        }
    }

    val ArrowLeft: ImageVector by lazy {
        strokeIcon("ArrowLeft") {
            moveTo(19f, 12f)
            lineTo(5f, 12f)
            moveTo(12f, 19f)
            lineTo(5f, 12f)
            lineTo(12f, 5f)
        }
    }

    val X: ImageVector by lazy {
        strokeIcon("X") {
            moveTo(18f, 6f)
            lineTo(6f, 18f)
            moveTo(6f, 6f)
            lineTo(18f, 18f)
        }
    }

    val Lock: ImageVector by lazy {
        strokeIcon("Lock") {
            moveTo(5f, 11f)
            lineTo(19f, 11f)
            lineTo(19f, 20f)
            lineTo(5f, 20f)
            close()
            moveTo(8f, 11f)
            lineTo(8f, 8f)
            arcTo(4f, 4f, 0f, false, true, 16f, 8f)
            lineTo(16f, 11f)
            circle(12f, 15.5f, 1.2f)
        }
    }

    val ChevronRight: ImageVector by lazy {
        strokeIcon("ChevronRight") {
            moveTo(9f, 6f)
            lineTo(15f, 12f)
            lineTo(9f, 18f)
        }
    }
}

private fun PathBuilder.circle(cx: Float, cy: Float, r: Float) {
    moveTo(cx, cy - r)
    arcTo(r, r, 0f, false, true, cx + r, cy)
    arcTo(r, r, 0f, false, true, cx, cy + r)
    arcTo(r, r, 0f, false, true, cx - r, cy)
    arcTo(r, r, 0f, false, true, cx, cy - r)
    close()
}

private fun strokeIcon(name: String, block: PathBuilder.() -> Unit): ImageVector =
    ImageVector.Builder(
        name = name,
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).apply {
        path(
            fill = null,
            stroke = SolidColor(Color.White),
            strokeLineWidth = 2f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
            pathBuilder = block,
        )
    }.build()
