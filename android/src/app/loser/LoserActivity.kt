package app.loser

import android.content.Intent
import android.os.Bundle
import dev.rune.RuneActivity

class LoserActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        LoserBridge.recordCrashes(this)
        // Loads libloser.so, so the bridge's native methods exist afterwards.
        super.onCreate(savedInstanceState)
        LoserBridge.attach(this)
    }

    override fun onNewIntent(intent: Intent) {
        // The update installer's answer, not a link for the app.
        if (intent.action == LoserUpdate.ACTION_INSTALL_STATUS) {
            LoserUpdate.onStatus(this, intent)
            return
        }
        super.onNewIntent(intent)
    }

    override fun onDestroy() {
        LoserBridge.detach(this)
        super.onDestroy()
    }

    @Suppress("DEPRECATION")
    @Deprecated("Deprecated in Android 11")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (LoserBridge.onActivityResult(this, requestCode, resultCode, data)) return
        super.onActivityResult(requestCode, resultCode, data)
    }
}
