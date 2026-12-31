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

    val Pencil: ImageVector by lazy {
        strokeIcon("Pencil") {
            moveTo(17f, 3f)
            lineTo(21f, 7f)
            lineTo(8f, 20f)
            lineTo(3f, 21f)
            lineTo(4f, 16f)
            close()
            moveTo(14.5f, 5.5f)
            lineTo(18.5f, 9.5f)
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

    val ChevronDown: ImageVector by lazy {
        strokeIcon("ChevronDown") {
            moveTo(6f, 9f)
            lineTo(12f, 15f)
            lineTo(18f, 9f)
        }
    }

    val ChevronUp: ImageVector by lazy {
        strokeIcon("ChevronUp") {
            moveTo(18f, 15f)
            lineTo(12f, 9f)
            lineTo(6f, 15f)
        }
    }

    val Send: ImageVector by lazy {
        strokeIcon("Send") {
            moveTo(22f, 2f)
            lineTo(11f, 13f)
            moveTo(22f, 2f)
            lineTo(15f, 22f)
            lineTo(11f, 13f)
            lineTo(2f, 9f)
            close()
        }
    }

    val Reply: ImageVector by lazy {
        strokeIcon("Reply") {
            moveTo(9f, 14f)
            lineTo(4f, 9f)
            lineTo(9f, 4f)
            moveTo(4f, 9f)
            lineTo(14f, 9f)
            lineTo(20f, 15f)
            lineTo(20f, 20f)
        }
    }

    val Pin: ImageVector by lazy {
        strokeIcon("Pin") {
            moveTo(12f, 17f)
            lineTo(12f, 22f)
            moveTo(5f, 17f)
            lineTo(19f, 17f)
            lineTo(17f, 13f)
            lineTo(17f, 7f)
            lineTo(19f, 5f)
            lineTo(5f, 5f)
            lineTo(7f, 7f)
            lineTo(7f, 13f)
            close()
        }
    }

    val Smile: ImageVector by lazy {
        strokeIcon("Smile") {
            circle(12f, 12f, 9f)
            circle(9f, 9.5f, 1f)
            circle(15f, 9.5f, 1f)
            moveTo(8f, 14f)
            lineTo(9.5f, 16f)
            lineTo(14.5f, 16f)
            lineTo(16f, 14f)
        }
    }

    val Trash: ImageVector by lazy {
        strokeIcon("Trash") {
            moveTo(4f, 7f)
            lineTo(20f, 7f)
            moveTo(9f, 7f)
            lineTo(9f, 4f)
            lineTo(15f, 4f)
            lineTo(15f, 7f)
            moveTo(6f, 7f)
            lineTo(7f, 20f)
            lineTo(17f, 20f)
            lineTo(18f, 7f)
            moveTo(10f, 11f)
            lineTo(10f, 16f)
            moveTo(14f, 11f)
            lineTo(14f, 16f)
        }
    }

    val Clock: ImageVector by lazy {
        strokeIcon("Clock") {
            circle(12f, 12f, 9f)
            moveTo(12f, 7f)
            lineTo(12f, 12f)
            lineTo(15.5f, 14f)
        }
    }

    val Eye: ImageVector by lazy {
        strokeIcon("Eye") {
            moveTo(2f, 12f)
            arcTo(10f, 10f, 0f, false, true, 22f, 12f)
            arcTo(10f, 10f, 0f, false, true, 2f, 12f)
            close()
            circle(12f, 12f, 3f)
        }
    }

    val EyeOff: ImageVector by lazy {
        strokeIcon("EyeOff") {
            moveTo(2f, 12f)
            arcTo(10f, 10f, 0f, false, true, 22f, 12f)
            arcTo(10f, 10f, 0f, false, true, 2f, 12f)
            close()
            circle(12f, 12f, 3f)
            moveTo(2f, 2f)
            lineTo(22f, 22f)
        }
    }

    val KeyRound: ImageVector by lazy {
        strokeIcon("KeyRound") {
            circle(8f, 15f, 4f)
            moveTo(10.9f, 12.1f)
            lineTo(21f, 2f)
            moveTo(16f, 7f)
            lineTo(21f, 2f)
        }
    }

    val RefreshCw: ImageVector by lazy {
        strokeIcon("RefreshCw") {
            moveTo(3f, 12f)
            arcTo(9f, 9f, 0f, false, true, 12f, 3f)
            arcTo(9.75f, 9.75f, 0f, false, true, 18.74f, 5.74f)
            moveTo(21f, 3f)
            lineTo(21f, 8f)
            moveTo(21f, 8f)
            lineTo(16f, 8f)
            moveTo(21f, 12f)
            arcTo(9f, 9f, 0f, false, true, 12f, 21f)
            arcTo(9.75f, 9.75f, 0f, false, true, 5.26f, 18.26f)
            moveTo(3f, 16f)
            lineTo(3f, 21f)
            moveTo(8f, 21f)
            lineTo(3f, 21f)
        }
    }

    val QrCode: ImageVector by lazy {
        strokeIcon("QrCode") {
            // Top-left finder
            moveTo(3f, 3f); lineTo(9f, 3f); lineTo(9f, 9f); lineTo(3f, 9f); close()
            // Top-right finder
            moveTo(15f, 3f); lineTo(21f, 3f); lineTo(21f, 9f); lineTo(15f, 9f); close()
            // Bottom-left finder
            moveTo(3f, 15f); lineTo(9f, 15f); lineTo(9f, 21f); lineTo(3f, 21f); close()
            // Bottom-right data modules
            moveTo(15f, 15f); lineTo(15f, 17f)
            moveTo(15f, 21f); lineTo(17f, 21f)
            moveTo(19f, 15f); lineTo(21f, 15f); lineTo(21f, 17f)
            moveTo(21f, 21f); lineTo(21f, 21f)
            moveTo(12f, 7f); lineTo(12f, 12f); lineTo(7f, 12f)
        }
    }

    val Paperclip: ImageVector by lazy {
        strokeIcon("Paperclip") {
            moveTo(21.44f, 11.05f)
            lineTo(12.25f, 20.24f)
            arcTo(6f, 6f, 0f, false, true, 3.76f, 11.75f)
            lineTo(12.95f, 2.56f)
            arcTo(4f, 4f, 0f, false, true, 18.61f, 8.22f)
            lineTo(9.41f, 17.41f)
            arcTo(2f, 2f, 0f, false, true, 6.59f, 14.59f)
            lineTo(15.07f, 6.1f)
        }
    }

    val Mic: ImageVector by lazy {
        strokeIcon("Mic") {
            moveTo(12f, 2f)
            arcTo(3f, 3f, 0f, false, false, 9f, 5f)
            lineTo(9f, 12f)
            arcTo(3f, 3f, 0f, false, false, 15f, 12f)
            lineTo(15f, 5f)
            arcTo(3f, 3f, 0f, false, false, 12f, 2f)
            moveTo(19f, 10f)
            lineTo(19f, 12f)
            arcTo(7f, 7f, 0f, false, true, 5f, 12f)
            lineTo(5f, 10f)
            moveTo(12f, 19f)
            lineTo(12f, 22f)
        }
    }

    val Play: ImageVector by lazy {
        strokeIcon("Play") {
            moveTo(6f, 4f)
            lineTo(20f, 12f)
            lineTo(6f, 20f)
            close()
        }
    }

    val Pause: ImageVector by lazy {
        strokeIcon("Pause") {
            moveTo(6f, 4f); lineTo(10f, 4f); lineTo(10f, 20f); lineTo(6f, 20f); close()
            moveTo(14f, 4f); lineTo(18f, 4f); lineTo(18f, 20f); lineTo(14f, 20f); close()
        }
    }

    val FileText: ImageVector by lazy {
        strokeIcon("FileText") {
            moveTo(14f, 2f); lineTo(6f, 2f)
            arcTo(2f, 2f, 0f, false, false, 4f, 4f)
            lineTo(4f, 20f)
            arcTo(2f, 2f, 0f, false, false, 6f, 22f)
            lineTo(18f, 22f)
            arcTo(2f, 2f, 0f, false, false, 20f, 20f)
            lineTo(20f, 8f); close()
            moveTo(14f, 2f); lineTo(14f, 8f); lineTo(20f, 8f)
            moveTo(8f, 13f); lineTo(16f, 13f)
            moveTo(8f, 17f); lineTo(13f, 17f)
        }
    }

    val MessageCircle: ImageVector by lazy {
        strokeIcon("MessageCircle") {
            moveTo(21f, 11.5f)
            arcTo(8.38f, 8.38f, 0f, false, true, 20.1f, 15.3f)
            arcTo(8.5f, 8.5f, 0f, false, true, 12.5f, 20f)
            arcTo(8.38f, 8.38f, 0f, false, true, 8.7f, 19.1f)
            lineTo(3f, 21f)
            lineTo(4.9f, 15.3f)
            arcTo(8.38f, 8.38f, 0f, false, true, 4f, 11.5f)
            arcTo(8.5f, 8.5f, 0f, false, true, 12.5f, 3f)
            arcTo(8.5f, 8.5f, 0f, false, true, 21f, 11.5f)
            close()
        }
    }

    val MessagePlus: ImageVector by lazy {
        strokeIcon("MessagePlus") {
            moveTo(21f, 11.5f)
            arcTo(8.38f, 8.38f, 0f, false, true, 20.1f, 15.3f)
            arcTo(8.5f, 8.5f, 0f, false, true, 12.5f, 20f)
            arcTo(8.38f, 8.38f, 0f, false, true, 8.7f, 19.1f)
            lineTo(3f, 21f)
            lineTo(4.9f, 15.3f)
            arcTo(8.38f, 8.38f, 0f, false, true, 4f, 11.5f)
            arcTo(8.5f, 8.5f, 0f, false, true, 12.5f, 3f)
            arcTo(8.5f, 8.5f, 0f, false, true, 21f, 11.5f)
            close()
            moveTo(12.5f, 8.5f); lineTo(12.5f, 14.5f)
            moveTo(9.5f, 11.5f); lineTo(15.5f, 11.5f)
        }
    }

    val UserCircle: ImageVector by lazy {
        strokeIcon("UserCircle") {
            circle(12f, 12f, 9f)
            circle(12f, 9.5f, 3f)
            moveTo(6.8f, 19f)
            arcTo(6f, 6f, 0f, false, true, 17.2f, 19f)
        }
    }

    val Settings: ImageVector by lazy {
        strokeIcon("Settings") {
            circle(12f, 12f, 3f)
            moveTo(12f, 2.5f); lineTo(12f, 5f)
            moveTo(12f, 19f); lineTo(12f, 21.5f)
            moveTo(4.22f, 4.22f); lineTo(6f, 6f)
            moveTo(18f, 18f); lineTo(19.78f, 19.78f)
            moveTo(2.5f, 12f); lineTo(5f, 12f)
            moveTo(19f, 12f); lineTo(21.5f, 12f)
            moveTo(4.22f, 19.78f); lineTo(6f, 18f)
            moveTo(18f, 6f); lineTo(19.78f, 4.22f)
            circle(12f, 12f, 7f)
        }
    }

    val MoreVertical: ImageVector by lazy {
        strokeIcon("MoreVertical") {
            circle(12f, 5f, 1.1f)
            circle(12f, 12f, 1.1f)
            circle(12f, 19f, 1.1f)
        }
    }

    val Star: ImageVector by lazy {
        strokeIcon("Star") {
            moveTo(12f, 2.5f)
            lineTo(14.9f, 8.6f)
            lineTo(21.5f, 9.5f)
            lineTo(16.7f, 14.1f)
            lineTo(17.9f, 20.7f)
            lineTo(12f, 17.5f)
            lineTo(6.1f, 20.7f)
            lineTo(7.3f, 14.1f)
            lineTo(2.5f, 9.5f)
            lineTo(9.1f, 8.6f)
            close()
        }
    }

    val Camera: ImageVector by lazy {
        strokeIcon("Camera") {
            moveTo(4f, 7f)
            lineTo(7.5f, 7f)
            lineTo(9f, 4.5f)
            lineTo(15f, 4.5f)
            lineTo(16.5f, 7f)
            lineTo(20f, 7f)
            arcTo(2f, 2f, 0f, false, true, 22f, 9f)
            lineTo(22f, 18f)
            arcTo(2f, 2f, 0f, false, true, 20f, 20f)
            lineTo(4f, 20f)
            arcTo(2f, 2f, 0f, false, true, 2f, 18f)
            lineTo(2f, 9f)
            arcTo(2f, 2f, 0f, false, true, 4f, 7f)
            close()
            circle(12f, 13f, 3.5f)
        }
    }

    val UserPlus: ImageVector by lazy {
        strokeIcon("UserPlus") {
            circle(9.5f, 8f, 3.5f)
            moveTo(3f, 20f)
            lineTo(3f, 18.5f)
            lineTo(6.5f, 15f)
            lineTo(12.5f, 15f)
            lineTo(16f, 18.5f)
            lineTo(16f, 20f)
            moveTo(19f, 8f); lineTo(19f, 14f)
            moveTo(16f, 11f); lineTo(22f, 11f)
        }
    }

    val SortLines: ImageVector by lazy {
        strokeIcon("SortLines") {
            moveTo(4f, 6f); lineTo(18f, 6f)
            moveTo(4f, 12f); lineTo(14f, 12f)
            moveTo(4f, 18f); lineTo(10f, 18f)
            moveTo(17f, 13f); lineTo(17f, 20f)
            moveTo(14.5f, 17.5f); lineTo(17f, 20f); lineTo(19.5f, 17.5f)
        }
    }

    val ArrowLeftRight: ImageVector by lazy {
        strokeIcon("ArrowLeftRight") {
            moveTo(4f, 9f); lineTo(19f, 9f)
            moveTo(15f, 5f); lineTo(19f, 9f); lineTo(15f, 13f)
            moveTo(20f, 15f); lineTo(5f, 15f)
            moveTo(9f, 11f); lineTo(5f, 15f); lineTo(9f, 19f)
        }
    }

    val Bell: ImageVector by lazy {
        strokeIcon("Bell") {
            moveTo(18f, 8f)
            arcTo(6f, 6f, 0f, false, false, 6f, 8f)
            lineTo(6f, 14f)
            lineTo(4f, 17f)
            lineTo(20f, 17f)
            lineTo(18f, 14f)
            close()
            moveTo(10f, 20f)
            arcTo(2f, 2f, 0f, false, false, 14f, 20f)
        }
    }

    val BellOff: ImageVector by lazy {
        strokeIcon("BellOff") {
            moveTo(18f, 8f)
            arcTo(6f, 6f, 0f, false, false, 8.5f, 4.5f)
            moveTo(6f, 9f)
            lineTo(6f, 14f)
            lineTo(4f, 17f)
            lineTo(17f, 17f)
            moveTo(10f, 20f)
            arcTo(2f, 2f, 0f, false, false, 14f, 20f)
            moveTo(3f, 3f)
            lineTo(21f, 21f)
        }
    }

    val Database: ImageVector by lazy {
        strokeIcon("Database") {
            moveTo(5f, 6f)
            arcTo(7f, 2.5f, 0f, false, true, 19f, 6f)
            arcTo(7f, 2.5f, 0f, false, true, 5f, 6f)
            close()
            moveTo(5f, 6f); lineTo(5f, 18f)
            arcTo(7f, 2.5f, 0f, false, false, 19f, 18f)
            lineTo(19f, 6f)
            moveTo(5f, 12f)
            arcTo(7f, 2.5f, 0f, false, false, 19f, 12f)
        }
    }

    val Folder: ImageVector by lazy {
        strokeIcon("Folder") {
            moveTo(3f, 6f)
            arcTo(2f, 2f, 0f, false, true, 5f, 4f)
            lineTo(9.5f, 4f)
            lineTo(11.5f, 6.5f)
            lineTo(19f, 6.5f)
            arcTo(2f, 2f, 0f, false, true, 21f, 8.5f)
            lineTo(21f, 18f)
            arcTo(2f, 2f, 0f, false, true, 19f, 20f)
            lineTo(5f, 20f)
            arcTo(2f, 2f, 0f, false, true, 3f, 18f)
            close()
        }
    }

    val Shield: ImageVector by lazy {
        strokeIcon("Shield") {
            moveTo(12f, 3f)
            lineTo(19f, 6f)
            lineTo(19f, 12f)
            arcTo(8.5f, 8.5f, 0f, false, true, 12f, 21f)
            arcTo(8.5f, 8.5f, 0f, false, true, 5f, 12f)
            lineTo(5f, 6f)
            close()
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
