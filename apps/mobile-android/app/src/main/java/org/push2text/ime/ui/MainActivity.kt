package org.push2text.ime.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import android.widget.Button
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import org.push2text.ime.R
import org.push2text.ime.engine.ModelManager
import org.push2text.ime.model.TriggerMode

class MainActivity : AppCompatActivity() {

    private lateinit var modelManager: ModelManager
    private lateinit var tvDiagnostics: TextView

    private val requestMicPermission = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {
        refreshDiagnostics()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        modelManager = ModelManager(applicationContext)
        tvDiagnostics = findViewById(R.id.tvDiagnostics)

        findViewById<Button>(R.id.btnGrantMic).setOnClickListener {
            requestMicPermission.launch(Manifest.permission.RECORD_AUDIO)
        }

        findViewById<Button>(R.id.btnEnableIme).setOnClickListener {
            startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
        }

        findViewById<Button>(R.id.btnPickIme).setOnClickListener {
            val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
            imm.showInputMethodPicker()
        }

        val prefs = getSharedPreferences("push2text_prefs", MODE_PRIVATE)
        val rgMode = findViewById<RadioGroup>(R.id.rgTriggerMode)
        val rbPtt = findViewById<RadioButton>(R.id.rbPtt)
        val rbToggle = findViewById<RadioButton>(R.id.rbToggle)

        val currentMode = prefs.getString("trigger_mode", TriggerMode.PUSH_TO_TALK.name)
        if (currentMode == TriggerMode.TOGGLE.name) {
            rbToggle.isChecked = true
        } else {
            rbPtt.isChecked = true
        }

        rgMode.setOnCheckedChangeListener { _, checkedId ->
            val selected = if (checkedId == R.id.rbToggle) {
                TriggerMode.TOGGLE.name
            } else {
                TriggerMode.PUSH_TO_TALK.name
            }
            prefs.edit().putString("trigger_mode", selected).apply()
        }

        refreshDiagnostics()
    }

    override fun onResume() {
        super.onResume()
        refreshDiagnostics()
    }

    private fun refreshDiagnostics() {
        val micOk = ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED
        val coreVer = modelManager.ffiCoreVersion()
        val validation = modelManager.validateLocalModels()
        val modelStatus = validation.fold(
            onSuccess = { "OK (SHA-256: ${it.modelSha256.take(12)}…)" },
            onFailure = { "Missing / Invalid (${modelManager.asrModelDir().absolutePath})" },
        )
        val ortStatus = if (modelManager.ortLibraryFile().isFile) "Bundled" else "Missing"

        tvDiagnostics.text = buildString {
            appendLine("FFI Core: v$coreVer")
            appendLine("Network Permissions: None (100% Offline)")
            appendLine("Microphone: ${if (micOk) "Granted" else "Not granted"}")
            appendLine("ASR Model: $modelStatus")
            append("ONNX Runtime: $ortStatus")
        }
    }
}
