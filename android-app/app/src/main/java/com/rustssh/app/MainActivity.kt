package com.rustssh.app

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.PowerManager
import android.provider.Settings
import android.text.InputType
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast

class MainActivity : Activity() {

    private lateinit var statusBadge: TextView
    private lateinit var toggleBtn: Button
    private lateinit var portInput: EditText
    private lateinit var adbPortInput: EditText
    private lateinit var userInput: EditText
    private lateinit var passInput: EditText
    private lateinit var autoStartCheck: CheckBox
    private lateinit var keepAwakeCheck: CheckBox
    private lateinit var useRootCheck: CheckBox
    private lateinit var adbWirelessCheck: CheckBox
    private lateinit var adbStatusText: TextView
    private lateinit var connectionInfo: TextView
    private lateinit var logView: TextView
    private lateinit var logScroll: ScrollView

    private val stateListener: () -> Unit = {
        runOnUiThread { refreshUi() }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requestNotificationPermissionIfNeeded()

        val rootScroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#0F172A"))
            isFillViewport = true
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(24), dp(20), dp(24))
        }
        rootScroll.addView(root, MATCH_PARENT, WRAP_CONTENT)

        // Header
        val titleRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(this).apply {
            text = "Rust SSH Server"
            textSize = 22f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
        }
        statusBadge = TextView(this).apply {
            text = "STOPPED"
            textSize = 12f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            setPadding(dp(10), dp(4), dp(10), dp(4))
        }
        titleRow.addView(title, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        titleRow.addView(statusBadge)
        root.addView(titleRow)

        val subtitle = TextView(this).apply {
            text = "v0.2.4 • Portable OpenSSH-Compatible SSH & SFTP (Zero Root)"
            textSize = 12f
            setTextColor(Color.parseColor("#94A3B8"))
            setPadding(0, dp(4), 0, dp(16))
        }
        root.addView(subtitle)

        // Primary 1-Click START / STOP button (default focus for Android TV remote!)
        toggleBtn = Button(this).apply {
            textSize = 17f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            isFocusable = true
            isFocusableInTouchMode = false
            setPadding(dp(16), dp(14), dp(16), dp(14))
            setOnClickListener {
                saveInputs()
                if (SshForegroundService.isRunning.get()) {
                    SshForegroundService.stopService(this@MainActivity)
                } else {
                    SshForegroundService.startService(this@MainActivity)
                }
            }
        }
        root.addView(toggleBtn, marginBottom(dp(16)))
        toggleBtn.requestFocus()

        // Config Card
        val cfg = SshConfig.load(this)
        val cfgCard = makeCard()
        cfgCard.addView(sectionLabel("Konfigurasi Server"))

        portInput = makeInput("Port SSH (contoh: 2222)", cfg.port.toString(), InputType.TYPE_CLASS_NUMBER)
        adbPortInput = makeInput("Port ADB (contoh: 5555)", cfg.adbPort.toString(), InputType.TYPE_CLASS_NUMBER)
        userInput = makeInput("Username (contoh: admin)", cfg.user, InputType.TYPE_CLASS_TEXT)
        passInput = makeInput("Password (kosongkan = tanpa password)", cfg.pass, InputType.TYPE_CLASS_TEXT)

        cfgCard.addView(fieldLabel("Port SSH"))
        cfgCard.addView(portInput, marginBottom(dp(10)))
        cfgCard.addView(fieldLabel("Port ADB Wireless"))
        cfgCard.addView(adbPortInput, marginBottom(dp(10)))
        cfgCard.addView(fieldLabel("Username"))
        cfgCard.addView(userInput, marginBottom(dp(10)))
        cfgCard.addView(fieldLabel("Password"))
        cfgCard.addView(passInput, marginBottom(dp(10)))

        adbWirelessCheck = CheckBox(this).apply {
            text = "Aktifkan ADB Wireless otomatis saat START (setprop + restart adbd)"
            isChecked = cfg.adbWireless
            setTextColor(Color.parseColor("#38BDF8"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        autoStartCheck = CheckBox(this).apply {
            text = "Auto-Start saat HP/TV nyala (Survive Reboot)"
            isChecked = cfg.autoStart
            setTextColor(Color.parseColor("#E2E8F0"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        keepAwakeCheck = CheckBox(this).apply {
            text = "Keep Awake (cegah Wi-Fi/CPU sleep saat SSH aktif)"
            isChecked = cfg.keepAwake
            setTextColor(Color.parseColor("#E2E8F0"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        val suDetected = SshForegroundService.findSuBinary() != null
        useRootCheck = CheckBox(this).apply {
            text = if (suDetected) {
                "Mode Root (su -> Full Akses uid=0) [su terdeteksi]"
            } else {
                "Mode Root (su -> Full Akses uid=0) [tidak tersedia di perangkat ini]"
            }
            isEnabled = suDetected
            isChecked = suDetected && cfg.useRoot
            setTextColor(if (suDetected) Color.parseColor("#4ADE80") else Color.parseColor("#64748B"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        cfgCard.addView(adbWirelessCheck)
        cfgCard.addView(autoStartCheck)
        cfgCard.addView(keepAwakeCheck)
        cfgCard.addView(useRootCheck)
        root.addView(cfgCard, marginBottom(dp(14)))

        // Quick ADB Wireless Control Card
        val adbCard = makeCard()
        adbCard.addView(sectionLabel("Kontrol ADB Wireless (Port 5555)"))
        adbStatusText = TextView(this).apply {
            textSize = 12f
            typeface = Typeface.MONOSPACE
            setTextColor(Color.parseColor("#94A3B8"))
            setPadding(0, dp(2), 0, dp(8))
            text = "Status ADB TCP: memeriksa..."
        }
        adbCard.addView(adbStatusText)
        val adbBtnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
        }
        val adbOnBtn = makeSecondaryButton("Aktifkan ADB") {
            saveInputs()
            val c = readInputs()
            Thread {
                SshForegroundService.appendLog("[INFO] Mengaktifkan ADB Wireless port ${c.adbPort}...")
                val res = AdbWirelessHelper.enable(this, c.adbPort, c.useRoot)
                SshForegroundService.lastAdbStatus = res.status
                SshForegroundService.appendLog(if (res.success) "[OK] ${res.message}" else "[WARN] ${res.message}")
                runOnUiThread {
                    Toast.makeText(this, res.message, Toast.LENGTH_LONG).show()
                    refreshUi()
                }
            }.start()
        }
        val adbOffBtn = makeSecondaryButton("Matikan ADB") {
            val c = readInputs()
            Thread {
                SshForegroundService.appendLog("[INFO] Mematikan ADB Wireless...")
                val res = AdbWirelessHelper.disable(this, c.useRoot)
                SshForegroundService.lastAdbStatus = res.status
                SshForegroundService.appendLog(if (res.success) "[OK] ${res.message}" else "[WARN] ${res.message}")
                runOnUiThread {
                    Toast.makeText(this, res.message, Toast.LENGTH_SHORT).show()
                    refreshUi()
                }
            }.start()
        }
        val devSettingsBtn = makeSecondaryButton("Dev / Wireless ADB") {
            openDeveloperOptions()
        }
        adbBtnRow.addView(adbOnBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        adbBtnRow.addView(adbOffBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(6) })
        adbBtnRow.addView(devSettingsBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        adbCard.addView(adbBtnRow)
        root.addView(adbCard, marginBottom(dp(14)))

        // Connection Info Card
        val connCard = makeCard()
        connCard.addView(sectionLabel("Alamat Koneksi SSH"))
        connectionInfo = TextView(this).apply {
            textSize = 13f
            typeface = Typeface.MONOSPACE
            setTextColor(Color.parseColor("#38BDF8"))
            setPadding(0, dp(6), 0, dp(10))
        }
        connCard.addView(connectionInfo)

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
        }
        val copyBtn = makeSecondaryButton("Copy SSH Command") {
            val c = readInputs()
            val firstIp = NetworkHelper.getLocalIps(this).firstOrNull()?.ip ?: "<IP-ANDROID>"
            val cmd = "ssh -o StrictHostKeyChecking=no -p ${c.port} ${c.user}@$firstIp"
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("SSH Command", cmd))
            Toast.makeText(this, "Disalin: $cmd", Toast.LENGTH_SHORT).show()
        }
        val refreshBtn = makeSecondaryButton("Refresh IP") {
            Thread {
                SshForegroundService.lastAdbStatus = AdbWirelessHelper.getStatus(this)
                runOnUiThread { refreshUi() }
            }.start()
        }
        btnRow.addView(copyBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        btnRow.addView(refreshBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        connCard.addView(btnRow)
        root.addView(connCard, marginBottom(dp(14)))

        // Permissions Helper Card (Storage + Battery)
        val permCard = makeCard()
        permCard.addView(sectionLabel("Izin Tambahan (Disarankan untuk SFTP & Background)"))
        val permRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(8), 0, 0)
        }
        val storageBtn = makeSecondaryButton("Izin File (/sdcard)") {
            openAllFilesPermission()
        }
        val batteryBtn = makeSecondaryButton("Anti-Sleep Baterai") {
            requestIgnoreBatteryOptimization()
        }
        permRow.addView(storageBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        permRow.addView(batteryBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        permCard.addView(permRow)
        root.addView(permCard, marginBottom(dp(14)))

        // Live Log Card
        val logCard = makeCard()
        val logHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        logHeader.addView(sectionLabel("Log Real-Time"), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        val clearBtn = makeSecondaryButton("Clear") {
            SshForegroundService.clearLogs()
        }
        logHeader.addView(clearBtn)
        logCard.addView(logHeader)

        logScroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#020617"))
            setPadding(dp(10), dp(8), dp(10), dp(8))
        }
        logView = TextView(this).apply {
            textSize = 11f
            typeface = Typeface.MONOSPACE
            setTextColor(Color.parseColor("#CBD5E1"))
            text = "Klik START SSH untuk menyalakan server..."
        }
        logScroll.addView(logView, MATCH_PARENT, WRAP_CONTENT)
        logCard.addView(logScroll, LinearLayout.LayoutParams(MATCH_PARENT, dp(180)).apply {
            topMargin = dp(8)
        })
        root.addView(logCard)

        setContentView(rootScroll)
    }

    override fun onStart() {
        super.onStart()
        SshForegroundService.addListener(stateListener)
        Thread {
            SshForegroundService.lastAdbStatus = AdbWirelessHelper.getStatus(this)
            runOnUiThread { refreshUi() }
        }.start()
        refreshUi()
    }

    override fun onStop() {
        SshForegroundService.removeListener(stateListener)
        saveInputs()
        super.onStop()
    }

    private fun readInputs(): SshConfig {
        val port = portInput.text.toString().toIntOrNull()?.coerceIn(1025, 65535) ?: 2222
        val adbPort = adbPortInput.text.toString().toIntOrNull()?.coerceIn(1025, 65535) ?: 5555
        val user = userInput.text.toString().trim().ifBlank { "admin" }
        val pass = passInput.text.toString()
        return SshConfig(
            port = port,
            user = user,
            pass = pass,
            autoStart = autoStartCheck.isChecked,
            keepAwake = keepAwakeCheck.isChecked,
            useRoot = useRootCheck.isChecked,
            adbWireless = adbWirelessCheck.isChecked,
            adbPort = adbPort
        )
    }

    private fun saveInputs() {
        SshConfig.save(this, readInputs())
    }

    private fun refreshUi() {
        val running = SshForegroundService.isRunning.get()
        statusBadge.text = if (running) "RUNNING" else "STOPPED"
        statusBadge.background = roundedRect(if (running) "#16A34A" else "#475569", 12)

        toggleBtn.text = if (running) "STOP SSH SERVER" else "START SSH SERVER"
        toggleBtn.background = roundedRect(if (running) "#DC2626" else "#22C55E", 12)

        val adbSt = SshForegroundService.lastAdbStatus
        if (adbSt != null) {
            adbStatusText.text = "Status ADB: ${adbSt.summary()}"
            adbStatusText.setTextColor(
                if (adbSt.isActive) Color.parseColor("#4ADE80") else Color.parseColor("#94A3B8")
            )
        } else {
            adbStatusText.text = "Status ADB: memeriksa..."
            adbStatusText.setTextColor(Color.parseColor("#94A3B8"))
        }

        refreshConnectionInfo()

        val logs = SshForegroundService.getLogs()
        if (logs.isNotBlank()) {
            logView.text = logs
            logScroll.post { logScroll.fullScroll(ScrollView.FOCUS_DOWN) }
        }
    }

    private fun refreshConnectionInfo() {
        val cfg = readInputs()
        val ips = NetworkHelper.getLocalIps(this)
        if (ips.isEmpty()) {
            connectionInfo.text = "Belum terhubung ke Wi-Fi / LAN / VPN.\nPort SSH: ${cfg.port} | Port ADB: ${cfg.adbPort} | User: ${cfg.user}"
        } else {
            val sb = StringBuilder()
            val activeAdb = SshForegroundService.lastAdbStatus?.tcpPort ?: 0
            for (item in ips) {
                sb.append("[${item.label}] ssh -o StrictHostKeyChecking=no -p ${cfg.port} ${cfg.user}@${item.ip}\n")
                if (activeAdb > 0) {
                    sb.append("[ADB]   adb connect ${item.ip}:$activeAdb\n")
                }
            }
            connectionInfo.text = sb.toString().trimEnd()
        }
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 101)
            }
        }
    }

    private fun openDeveloperOptions() {
        try {
            startActivity(Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS))
        } catch (_: Exception) {
            try {
                startActivity(Intent(Settings.ACTION_DEVICE_INFO_SETTINGS))
                Toast.makeText(
                    this,
                    "Tap Build Number 7x untuk membuka Developer Options.",
                    Toast.LENGTH_LONG
                ).show()
            } catch (_: Exception) {
                startActivity(Intent(Settings.ACTION_SETTINGS))
            }
        }
    }

    private fun openAllFilesPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            if (Environment.isExternalStorageManager()) {
                Toast.makeText(this, "Izin akses semua file (/sdcard) sudah aktif!", Toast.LENGTH_SHORT).show()
                return
            }
            try {
                val intent = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {
                    data = Uri.parse("package:$packageName")
                }
                startActivity(intent)
            } catch (_: Exception) {
                startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
            }
        } else {
            requestPermissions(
                arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE),
                102
            )
        }
    }

    private fun requestIgnoreBatteryOptimization() {
        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            if (pm.isIgnoringBatteryOptimizations(packageName)) {
                Toast.makeText(this, "Optimasi baterai sudah dinonaktifkan untuk aplikasi ini.", Toast.LENGTH_SHORT).show()
                return
            }
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
        } catch (_: Exception) {
            Toast.makeText(this, "Buka Pengaturan Baterai secara manual di perangkat ini.", Toast.LENGTH_SHORT).show()
        }
    }

    private fun makeCard(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = roundedRect("#1E293B", 12)
        setPadding(dp(14), dp(14), dp(14), dp(14))
    }

    private fun sectionLabel(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 14f
        setTypeface(null, Typeface.BOLD)
        setTextColor(Color.parseColor("#F8FAFC"))
        setPadding(0, 0, 0, dp(6))
    }

    private fun fieldLabel(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 12f
        setTextColor(Color.parseColor("#94A3B8"))
        setPadding(0, 0, 0, dp(4))
    }

    private fun makeInput(hintText: String, value: String, inputTypeFlag: Int): EditText = EditText(this).apply {
        hint = hintText
        setText(value)
        inputType = inputTypeFlag
        setTextColor(Color.WHITE)
        setHintTextColor(Color.parseColor("#64748B"))
        background = roundedRect("#0F172A", 8)
        setPadding(dp(12), dp(10), dp(12), dp(10))
    }

    private fun makeSecondaryButton(label: String, onClick: () -> Unit): Button = Button(this).apply {
        text = label
        textSize = 12f
        isAllCaps = false
        setTextColor(Color.WHITE)
        background = roundedRect("#334155", 8)
        setPadding(dp(10), dp(8), dp(10), dp(8))
        setOnClickListener { onClick() }
    }

    private fun roundedRect(hexColor: String, radiusDp: Int): GradientDrawable = GradientDrawable().apply {
        setColor(Color.parseColor(hexColor))
        cornerRadius = dp(radiusDp).toFloat()
    }

    private fun marginBottom(px: Int): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = px }

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
}
