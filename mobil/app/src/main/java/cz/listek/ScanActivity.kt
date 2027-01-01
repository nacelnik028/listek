package cz.listek

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeCallback
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import com.journeyapps.barcodescanner.Size
import cz.listek.core.Pairing

/** Foťák, který čeká na QR kód z Lístku v počítači. */
class ScanActivity : Activity() {
    private lateinit var camera: BarcodeView
    private lateinit var message: TextView
    private lateinit var allow: View

    private val found = BarcodeCallback { result ->
        val pairing = Pairing.parse(result.text.orEmpty())
        if (pairing == null) {
            message.text = "Tohle není kód z Lístku."
        } else if (!isFinishing) {
            (application as App).syncing.pair(pairing)
            finish()
        }
    }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        val paper = Paper(this)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        camera = BarcodeView(this).apply {
            decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE))
            // Jinak by se hledalo jen ve čtverci uprostřed, o kterém člověk neví.
            framingRectSize = Size(Int.MAX_VALUE, Int.MAX_VALUE)
            decodeContinuous(found)
        }
        message = TextView(this).apply {
            text = "Namiř na kód v počítači."
            typeface = paper.hand
            gravity = Gravity.CENTER
            setTextSize(TypedValue.COMPLEX_UNIT_PX, Paper.BODY * paper.u)
            setTextColor(paper.palette.ink)
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        allow = PenButton(this, paper, "Povolit foťák v nastavení") {
            startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }.apply { visibility = View.GONE }

        val label = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setBackgroundColor(paper.palette.paper)
            val space = (18 * paper.density).toInt()
            setPadding(space, space, space, space)
            addView(message, MATCH_PARENT, WRAP_CONTENT)
            addView(allow, WRAP_CONTENT, WRAP_CONTENT)
        }
        val root = FrameLayout(this).apply {
            addView(camera, MATCH_PARENT, MATCH_PARENT)
            addView(label, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        }
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val edge = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            val space = (18 * paper.density).toInt()
            label.setPadding(space, space, space, space + edge.bottom)
            insets
        }
        setContentView(root)
        if (!allowed()) requestPermissions(arrayOf(Manifest.permission.CAMERA), 1)
    }

    private fun allowed() = checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        if (allowed()) return
        message.text = "Bez foťáku kód nepřečtu."
        allow.visibility = View.VISIBLE
    }

    override fun onResume() {
        super.onResume()
        if (!allowed()) return
        allow.visibility = View.GONE
        message.text = "Namiř na kód v počítači."
        camera.resume()
    }

    override fun onPause() {
        camera.pause()
        super.onPause()
    }
}
