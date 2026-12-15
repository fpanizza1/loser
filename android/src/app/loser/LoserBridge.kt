package app.loser

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.FileProvider
import androidx.health.connect.client.HealthConnectClient
import androidx.health.connect.client.PermissionController
import androidx.health.connect.client.permission.HealthPermission
import androidx.health.connect.client.records.StepsRecord
import androidx.health.connect.client.request.AggregateRequest
import androidx.health.connect.client.time.TimeRangeFilter
import androidx.exifinterface.media.ExifInterface
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.io.File
import java.io.FileOutputStream
import java.lang.ref.WeakReference
import java.time.Instant
import kotlinx.coroutines.runBlocking
import kotlin.math.max

/**
 * Runs what Rust asks for (barcode scan, label photo, share a file, steps) and hands the results back.
 * One thread waits in [nativeNextRequest]; the work itself happens on the main thread.
 */
object LoserBridge {
    private const val REQUEST_PHOTO = 0x105E
    private const val REQUEST_STEPS = 0x105F
    private const val REQUEST_STEPS_SETTINGS = 0x1060
    private const val REQUEST_PICK_PHOTO = 0x1061
    private var stepsAskedAt = 0L
    private val STEPS = setOf(HealthPermission.getReadPermission(StepsRecord::class))
    private const val AUTHORITY = "app.loser.files"
    private const val LONG_SIDE = 1024

    private var activity = WeakReference<Activity>(null)
    private var appContext: android.content.Context? = null
    private var started = false
    private var photoFile: File? = null

    @JvmStatic external fun nativeNextRequest(): String?
    @JvmStatic external fun nativeBarcode(code: String)
    @JvmStatic external fun nativePhoto(path: String)
    @JvmStatic external fun nativeCancelled(message: String)
    @JvmStatic external fun nativeStepsAccess(status: Int)
    @JvmStatic external fun nativeSteps(day: String, count: Long)
    @JvmStatic external fun nativeInstallFailed(message: String)

    private const val CRASH_FILE = "crash.txt"
    private var crashDir: File? = null

    /** Writes uncaught errors to files/crash.txt, which the app shows on its next start. */
    fun recordCrashes(a: Activity) {
        crashDir = a.filesDir
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        if (previous is LoserCrashHandler) return
        Thread.setDefaultUncaughtExceptionHandler(LoserCrashHandler(previous))
    }

    /** Appends an error and its stack to files/crash.txt. */
    fun logError(where: String, e: Throwable) {
        val dir = crashDir ?: return
        try {
            File(dir, CRASH_FILE).appendText("$where (Android ${android.os.Build.VERSION.SDK_INT}, ${android.os.Build.MODEL})\n${e.stackTraceToString()}\n")
        } catch (_: Throwable) {
        }
    }

    private class LoserCrashHandler(val previous: Thread.UncaughtExceptionHandler?) : Thread.UncaughtExceptionHandler {
        override fun uncaughtException(t: Thread, e: Throwable) {
            logError("Crash in thread ${t.name}", e)
            previous?.uncaughtException(t, e)
        }
    }

    fun attach(a: Activity) {
        activity = WeakReference(a)
        appContext = a.applicationContext
        if (started) return
        started = true
        Thread({
            while (true) {
                val what = nativeNextRequest() ?: continue
                if (what.startsWith("install:")) {
                    val ctx = appContext
                    try {
                        if (ctx == null) nativeInstallFailed("The install failed")
                        else LoserUpdate.install(ctx, File(what.removePrefix("install:")))
                    } catch (e: Throwable) {
                        logError("Update install", e)
                        nativeInstallFailed(e.message ?: "The install failed")
                    }
                    continue
                }
                if (what == "widget") {
                    try {
                        appContext?.let { LoserWidget.refresh(it) }
                    } catch (e: Throwable) {
                        logError("Widget", e)
                    }
                    continue
                }
                val a = activity.get()
                if (a == null) {
                    if (!what.startsWith("steps")) nativeCancelled("")
                    continue
                }
                // Health Connect calls block: their own thread, not the main one.
                if (what.startsWith("steps")) {
                    Thread {
                        try {
                            if (what == "steps-access") stepsAccess(a) else readSteps(a, what)
                        } catch (e: Throwable) {
                            logError("Steps ($what)", e)
                            if (what == "steps-access") nativeStepsAccess(2)
                        }
                    }.start()
                    continue
                }
                a.runOnUiThread {
                    try {
                        when {
                            what == "barcode" -> scan(a)
                            what == "photo" -> photo(a)
                            what == "pick-photo" -> pickPhoto(a)
                            what.startsWith("share:") -> share(a, File(what.removePrefix("share:")))
                        }
                    } catch (e: Throwable) {
                        logError("Request $what", e)
                        nativeCancelled(e.message ?: e.toString())
                    }
                }
            }
        }, "loser-bridge").apply { isDaemon = true }.start()
    }

    fun detach(a: Activity) {
        if (activity.get() === a) activity = WeakReference(null)
    }

    private fun scan(a: Activity) {
        val options = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(
                Barcode.FORMAT_EAN_13, Barcode.FORMAT_EAN_8,
                Barcode.FORMAT_UPC_A, Barcode.FORMAT_UPC_E,
            )
            .enableAutoZoom()
            .build()
        GmsBarcodeScanning.getClient(a, options).startScan()
            .addOnSuccessListener { b -> nativeBarcode(b.rawValue ?: "") }
            .addOnCanceledListener { nativeCancelled("") }
            .addOnFailureListener { e -> nativeCancelled(e.message ?: "Scanner unavailable") }
    }

    @Suppress("DEPRECATION")
    private fun photo(a: Activity) {
        val dir = File(a.cacheDir, "photos").apply { mkdirs() }
        val f = File(dir, "label.jpg").apply { delete() }
        photoFile = f
        val uri: Uri = FileProvider.getUriForFile(a, AUTHORITY, f)
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (intent.resolveActivity(a.packageManager) == null) {
            nativeCancelled("No camera app")
            return
        }
        a.startActivityForResult(intent, REQUEST_PHOTO)
    }

    @Suppress("DEPRECATION")
    private fun pickPhoto(a: Activity) {
        val getContent = Intent(Intent.ACTION_GET_CONTENT)
            .setType("image/*")
            .addCategory(Intent.CATEGORY_OPENABLE)
        val primary = if (android.os.Build.VERSION.SDK_INT >= 33) {
            Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        } else {
            getContent
        }
        try {
            a.startActivityForResult(primary, REQUEST_PICK_PHOTO)
        } catch (_: ActivityNotFoundException) {
            if (primary === getContent) {
                nativeCancelled("No photo picker")
                return
            }
            try {
                a.startActivityForResult(getContent, REQUEST_PICK_PHOTO)
            } catch (_: ActivityNotFoundException) {
                nativeCancelled("No photo picker")
            }
        }
    }

    fun onActivityResult(a: Activity, requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode == REQUEST_STEPS) {
            try {
                val granted = PermissionController.createRequestPermissionResultContract().parseResult(resultCode, data)
                val quick = android.os.SystemClock.elapsedRealtime() - stepsAskedAt < 1000
                when {
                    granted.containsAll(STEPS) -> nativeStepsAccess(0)
                    // Back at once: the dialog wasn't shown (Health Connect stops asking after
                    // refusals). Its permission page for this app instead.
                    quick -> openStepsSettings(a)
                    else -> nativeStepsAccess(1)
                }
            } catch (e: Throwable) {
                logError("Steps permission result", e)
                nativeStepsAccess(2)
            }
            return true
        }
        if (requestCode == REQUEST_STEPS_SETTINGS) {
            Thread {
                try {
                    val granted = runBlocking { HealthConnectClient.getOrCreate(a).permissionController.getGrantedPermissions() }
                    nativeStepsAccess(if (granted.containsAll(STEPS)) 0 else 1)
                } catch (e: Throwable) {
                    logError("Steps after settings", e)
                    nativeStepsAccess(2)
                }
            }.start()
            return true
        }
        if (requestCode == REQUEST_PICK_PHOTO) {
            val uri = data?.data
            if (resultCode != Activity.RESULT_OK || uri == null) {
                nativeCancelled("")
                return true
            }
            Thread {
                val dir = File(a.cacheDir, "photos").apply { mkdirs() }
                val tmp = File(dir, "picked.img").apply { delete() }
                try {
                    a.contentResolver.openInputStream(uri)?.use { input ->
                        FileOutputStream(tmp).use { output -> input.copyTo(output) }
                    } ?: error("Couldn't read the photo")
                    nativePhoto(shrink(a, tmp).absolutePath)
                } catch (e: Exception) {
                    nativeCancelled(e.message ?: "Couldn't read the photo")
                } finally {
                    tmp.delete()
                }
            }.start()
            return true
        }
        if (requestCode != REQUEST_PHOTO) return false
        val f = photoFile
        photoFile = null
        if (resultCode != Activity.RESULT_OK || f == null || !f.isFile || f.length() == 0L) {
            nativeCancelled("")
            return true
        }
        // Decoding and re-encoding takes a moment: off the main thread.
        Thread {
            try {
                nativePhoto(shrink(a, f).absolutePath)
            } catch (e: Exception) {
                nativeCancelled(e.message ?: "Couldn't read the photo")
            } finally {
                f.delete()
            }
        }.start()
        return true
    }

    /** The photo upright, at most [LONG_SIDE] px on its long side, as a JPEG in the files dir. */
    private fun shrink(a: Activity, f: File): File {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(f.path, bounds)
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= LONG_SIDE) sample *= 2
        val raw = BitmapFactory.decodeFile(f.path, BitmapFactory.Options().apply { inSampleSize = sample })
            ?: error("Couldn't read the photo")
        val scale = LONG_SIDE.toFloat() / max(raw.width, raw.height)
        val m = Matrix()
        if (scale < 1f) m.postScale(scale, scale)
        val orientation = runCatching {
            ExifInterface(f.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
        when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> m.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> m.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> m.postRotate(270f)
        }
        val out = Bitmap.createBitmap(raw, 0, 0, raw.width, raw.height, m, true)
        val dest = File(a.filesDir, "label.jpg")
        FileOutputStream(dest).use { out.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        if (out !== raw) out.recycle()
        raw.recycle()
        return dest
    }

    private fun share(a: Activity, f: File) {
        val uri = FileProvider.getUriForFile(a, AUTHORITY, f)
        val send = Intent(Intent.ACTION_SEND)
            .setType(if (f.name.endsWith(".csv")) "text/csv" else "text/plain")
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        a.startActivity(Intent.createChooser(send, null))
    }

    /** 0: steps can be read. 1: not allowed. 2: no Health Connect on this phone. */
    private fun stepsAccess(a: Activity) {
        if (HealthConnectClient.getSdkStatus(a) != HealthConnectClient.SDK_AVAILABLE) {
            nativeStepsAccess(2)
            return
        }
        try {
            val client = HealthConnectClient.getOrCreate(a)
            val granted = runBlocking { client.permissionController.getGrantedPermissions() }
            if (granted.containsAll(STEPS)) {
                nativeStepsAccess(0)
                return
            }
            val ask = PermissionController.createRequestPermissionResultContract().createIntent(a, STEPS)
            a.runOnUiThread {
                try {
                    stepsAskedAt = android.os.SystemClock.elapsedRealtime()
                    a.startActivityForResult(ask, REQUEST_STEPS)
                } catch (e: Throwable) {
                    logError("Steps permission screen", e)
                    nativeStepsAccess(2)
                }
            }
        } catch (e: Throwable) {
            logError("Steps access", e)
            nativeStepsAccess(2)
        }
    }

    /** Health Connect's page for this app's permissions, to switch steps on there. */
    private fun openStepsSettings(a: Activity) {
        val intent = if (android.os.Build.VERSION.SDK_INT >= 34) {
            Intent("android.health.connect.action.MANAGE_HEALTH_PERMISSIONS").putExtra(Intent.EXTRA_PACKAGE_NAME, a.packageName)
        } else {
            Intent("androidx.health.ACTION_HEALTH_CONNECT_SETTINGS")
        }
        try {
            a.startActivityForResult(intent, REQUEST_STEPS_SETTINGS)
        } catch (e: Throwable) {
            logError("Steps settings", e)
            nativeStepsAccess(1)
        }
    }

    /** `steps:<day>:<start ms>:<end ms>`: the steps in that span, or -1 when they can't be read. */
    private fun readSteps(a: Activity, what: String) {
        val parts = what.split(":")
        if (parts.size != 4) return
        val day = parts[1]
        val count = try {
            if (HealthConnectClient.getSdkStatus(a) != HealthConnectClient.SDK_AVAILABLE) {
                -1L
            } else {
                val client = HealthConnectClient.getOrCreate(a)
                val range = TimeRangeFilter.between(Instant.ofEpochMilli(parts[2].toLong()), Instant.ofEpochMilli(parts[3].toLong()))
                runBlocking { client.aggregate(AggregateRequest(setOf(StepsRecord.COUNT_TOTAL), range)) }[StepsRecord.COUNT_TOTAL] ?: 0L
            }
        } catch (e: SecurityException) {
            // No permission, or the app is in the background (Health Connect only reads in front).
            -1L
        } catch (e: IllegalStateException) {
            -1L
        } catch (e: Throwable) {
            logError("Steps read", e)
            -1L
        }
        nativeSteps(day, count)
    }
}
