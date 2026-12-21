package cn.fwpt.pinshot.mobile.ui

import android.graphics.Bitmap
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import cn.fwpt.pinshot.mobile.core.StudioBitmapEngine
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal object StudioPalette {
    val Canvas = Color(0xFF0B0E14)
    val NavBar = Color(0xFF0F141E)
    val Card = Color(0xFF141A26)
    val Elevated = Color(0xFF1B2436)
    val Stage = Color(0xFF080C13)
    val BorderSubtle = Color(0xFF222D40)
    val BorderStrong = Color(0xFF33435E)
    val BrandPrimary = Color(0xFF2563EB)
    val BrandText = Color(0xFF60A5FA)
    val BrandSoft = Color(0x243B82F6)
    val BrandRing = Color(0x5760A5FA)
    val ProBg = Color(0x29F59E0B)
    val ProText = Color(0xFFFCD34D)
    val ProBorder = Color(0x61FBBF24)
    val Success = Color(0xFF34D399)
    val Danger = Color(0xFFF87171)
    val TextPrimary = Color(0xFFF1F5F9)
    val TextSecondary = Color(0xFFCBD5E1)
    val TextMuted = Color(0xFF94A3B8)
}

@Composable
internal fun StudioSectionCard(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit
) {
    Card(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        border = BorderStroke(1.dp, StudioPalette.BorderSubtle),
        colors = CardDefaults.cardColors(containerColor = StudioPalette.Card)
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            content = content
        )
    }
}

@Composable
internal fun StudioChipButton(
    label: String,
    selected: Boolean = false,
    proBadge: Boolean = false,
    onClick: () -> Unit
) {
    Surface(
        shape = RoundedCornerShape(9.dp),
        color = if (selected) StudioPalette.BrandPrimary else StudioPalette.Elevated,
        border = BorderStroke(
            1.dp,
            if (selected) StudioPalette.BrandText else StudioPalette.BorderStrong
        ),
        modifier = Modifier
            .clip(RoundedCornerShape(9.dp))
            .clickable(onClick = onClick)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            Text(
                text = label,
                fontSize = 12.sp,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                color = if (selected) Color.White else StudioPalette.TextPrimary
            )
            if (proBadge) {
                Text(
                    text = "PRO",
                    fontSize = 9.sp,
                    fontWeight = FontWeight.Bold,
                    color = StudioPalette.ProText
                )
            }
        }
    }
}

@Composable
internal fun AsyncFileThumbnail(
    filePath: String,
    modifier: Modifier = Modifier,
    maxDim: Int = 420,
    contentScale: ContentScale = ContentScale.Crop
) {
    val bmp = produceState<Bitmap?>(initialValue = null, key1 = filePath) {
        value = withContext(Dispatchers.IO) {
            if (filePath.isBlank()) null else StudioBitmapEngine.loadBitmapFromFile(filePath, maxDim)
        }
    }.value

    Box(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(StudioPalette.Stage),
        contentAlignment = Alignment.Center
    ) {
        if (bmp != null) {
            Image(
                bitmap = bmp.asImageBitmap(),
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = contentScale
            )
        } else {
            Text("无预览", fontSize = 11.sp, color = StudioPalette.TextMuted)
        }
    }
}

internal val STUDIO_BTN_PAD = PaddingValues(horizontal = 10.dp, vertical = 6.dp)
