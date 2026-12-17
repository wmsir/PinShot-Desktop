package cn.fwpt.pinshot.mobile

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import cn.fwpt.pinshot.mobile.ui.PinShotMobileApp

class MainActivity : ComponentActivity() {
    private var incomingMediaUri by mutableStateOf<Uri?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        incomingMediaUri = extractIncomingMediaUri(intent)
        setContent {
            PinShotMobileApp(initialMediaUri = incomingMediaUri)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        extractIncomingMediaUri(intent)?.let { incomingMediaUri = it }
    }

    private fun extractIncomingMediaUri(intent: Intent?): Uri? {
        if (intent == null) return null
        return if (intent.action == Intent.ACTION_VIEW) intent.data else null
    }
}
