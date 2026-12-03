package org.push2text.ime.ime

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.inputmethodservice.InputMethodService
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.ExtractedTextRequest
import android.widget.Button
import android.widget.TextView
import androidx.core.content.ContextCompat
import org.push2text.ime.R
import org.push2text.ime.audio.PcmAudioRecorder
import org.push2text.ime.core.KeyboardController
import org.push2text.ime.core.ReplacementStore
import org.push2text.ime.engine.ModelManager
import org.push2text.ime.model.DictationState
import org.push2text.ime.model.SpeechEngine
import org.push2text.ime.model.TextCommitFormatter
import org.push2text.ime.model.TriggerMode
import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * Push2Text offline voice-to-text Android InputMethodService.
 */
class Push2TextImeService : InputMethodService() {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val workerExecutor: ExecutorService = Executors.newSingleThreadExecutor()

    private lateinit var modelManager: ModelManager
    private lateinit var replacementStore: ReplacementStore
    private lateinit var audioRecorder: PcmAudioRecorder
    private lateinit var controller: KeyboardController

    @Volatile
    private var engine: SpeechEngine? = null

    private var tvStatus: TextView? = null
    private var rmsBar: View? = null
    private var btnDictate: Button? = null

    override fun onCreate() {
        super.onCreate()
        modelManager = ModelManager(applicationContext)
        replacementStore = ReplacementStore(File(filesDir, "replacements.json"))
        audioRecorder = PcmAudioRecorder()

        controller = KeyboardController(
            audioCapture = audioRecorder,
            engineProvider = { engine },
            rulesProvider = { replacementStore.load() },
            workerExecutor = workerExecutor,
            onStateChanged = { state -> mainHandler.post { renderState(state) } },
            onCommitText = { text -> mainHandler.post { commitDictatedText(text) } },
        )

        loadPrefs()
        workerExecutor.execute {
            engine = modelManager.loadEngine().getOrNull()
        }
    }

    @SuppressLint("ClickableViewAccessibility", "InflateParams")
    override fun onCreateInputView(): View {
        val root = layoutInflater.inflate(R.layout.keyboard_view, null)
        tvStatus = root.findViewById(R.id.tvStatus)
        rmsBar = root.findViewById(R.id.rmsMeterBar)
        btnDictate = root.findViewById(R.id.btnDictate)

        val btnGlobe = root.findViewById<Button>(R.id.btnGlobe)
        val btnPeriod = root.findViewById<Button>(R.id.btnPeriod)
        val btnSpace = root.findViewById<Button>(R.id.btnSpace)
        val btnBackspace = root.findViewById<Button>(R.id.btnBackspace)
        val btnEnter = root.findViewById<Button>(R.id.btnEnter)

        btnDictate?.setOnTouchListener { _, event ->
            if (!hasMicPermission()) {
                tvStatus?.setText(R.string.status_no_mic)
                return@setOnTouchListener true
            }
            if (controller.triggerMode == TriggerMode.PUSH_TO_TALK) {
                when (event.actionMasked) {
                    MotionEvent.ACTION_DOWN -> controller.onDictatePressDown()
                    MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> controller.onDictatePressUp()
                }
                true
            } else {
                false
            }
        }

        btnDictate?.setOnClickListener {
            if (!hasMicPermission()) {
                tvStatus?.setText(R.string.status_no_mic)
                return@setOnClickListener
            }
            if (controller.triggerMode == TriggerMode.TOGGLE) {
                controller.onDictateTap()
            }
        }

        btnGlobe.setOnClickListener { switchToNextInputMethod(false) }
        btnPeriod.setOnClickListener { currentInputConnection?.commitText(".", 1) }
        btnSpace.setOnClickListener { currentInputConnection?.commitText(" ", 1) }
        btnBackspace.setOnClickListener { deleteOneChar() }
        btnEnter.setOnClickListener { sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER) }

        loadPrefs()
        renderState(controller.currentState())
        return root
    }

    override fun onStartInputView(info: android.view.inputmethod.EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        loadPrefs()
        renderState(controller.currentState())
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        controller.cancelActive()
        super.onFinishInputView(finishingInput)
    }

    override fun onDestroy() {
        controller.cancelActive()
        runCatching { engine?.close() }
        engine = null
        workerExecutor.shutdownNow()
        super.onDestroy()
    }

    private fun loadPrefs() {
        val prefs = getSharedPreferences("push2text_prefs", MODE_PRIVATE)
        val modeName = prefs.getString("trigger_mode", TriggerMode.PUSH_TO_TALK.name)
        controller.triggerMode = runCatching { TriggerMode.valueOf(modeName ?: "") }
            .getOrDefault(TriggerMode.PUSH_TO_TALK)
    }

    private fun hasMicPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED

    private fun commitDictatedText(rawText: String) {
        val ic = currentInputConnection ?: return
        val before = ic.getTextBeforeCursor(32, 0)
            ?: ic.getExtractedText(ExtractedTextRequest(), 0)?.text
        val formatted = TextCommitFormatter.formatForInsertion(before, rawText)
        if (formatted.isNotEmpty()) {
            ic.commitText(formatted, 1)
        }
    }

    private fun deleteOneChar() {
        val ic = currentInputConnection ?: return
        val selected = ic.getSelectedText(0)
        if (!selected.isNullOrEmpty()) {
            ic.commitText("", 1)
        } else {
            ic.deleteSurroundingText(1, 0)
        }
    }

    private fun renderState(state: DictationState) {
        val isPtt = controller.triggerMode == TriggerMode.PUSH_TO_TALK
        when (state) {
            is DictationState.Idle -> {
                tvStatus?.setText(if (isPtt) R.string.status_idle_ptt else R.string.status_idle_toggle)
                btnDictate?.setText(if (isPtt) R.string.btn_hold_to_speak else R.string.btn_tap_to_speak)
                rmsBar?.scaleX = 0.08f
            }
            is DictationState.Recording -> {
                tvStatus?.setText(
                    if (isPtt) R.string.status_recording else R.string.status_recording_toggle
                )
                btnDictate?.setText(if (isPtt) R.string.status_recording else R.string.btn_tap_to_stop)
                rmsBar?.scaleX = (0.12f + state.rms * 3.5f).coerceIn(0.12f, 1.0f)
            }
            is DictationState.Transcribing -> {
                tvStatus?.setText(R.string.status_transcribing)
                rmsBar?.scaleX = 0.25f
            }
            is DictationState.Error -> {
                tvStatus?.text = state.message
                btnDictate?.setText(if (isPtt) R.string.btn_hold_to_speak else R.string.btn_tap_to_speak)
                rmsBar?.scaleX = 0.08f
            }
        }
    }
}
