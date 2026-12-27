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
import android.view.View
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

    private var activeTab = 0 // 0 = SSH Server, 1 = ADB Wireless

    // Header & Tabs
    private lateinit var statusBadge: TextView
    private lateinit var tabSshBtn: Button
    private lateinit var tabAdbBtn: Button
    private lateinit var sshTabContainer: LinearLayout
    private lateinit var adbTabContainer: LinearLayout

    // SSH Tab Views
    private lateinit var toggleBtn: Button
    private lateinit var sshConnectionInfo: TextView
    private lateinit var portInput: EditText
    private lateinit var userInput: EditText
    private lateinit var passInput: EditText
    private lateinit var autoStartCheck: CheckBox
    private lateinit var keepAwakeCheck: CheckBox
    private lateinit var useRootCheck: CheckBox

    // ADB Tab Views
    private lateinit var adbStatusBadge: TextView
    private lateinit var adbStatusText: TextView
    private lateinit var adbConnectionInfo: TextView
    private lateinit var adbPortInput: EditText
    private lateinit var adbWirelessCheck: CheckBox
    private var pairingStatusText: TextView? = null
    private var pairPortInput: EditText? = null
    private var pairCodeInput: EditText? = null

    // Shared Compact Log
    private lateinit var logView: TextView
    private lateinit var logScroll: ScrollView

    private val stateListener: () -> Unit = {
        runOnUiThread { refreshUi() }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requestNotificationPermissionIfNeeded()

        val cfg = SshConfig.load(this)

        val rootScroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#0F172A"))
            isFillViewport = true
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(20), dp(18), dp(20))
        }
        rootScroll.addView(root, MATCH_PARENT, WRAP_CONTENT)

        // ── Compact Header ───────────────────────────────────────────────
        val titleRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(this).apply {
            text = "Rust SSH"
            textSize = 21f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
        }
        val versionTag = TextView(this).apply {
            text = " v0.2.4"
            textSize = 12f
            setTextColor(Color.parseColor("#64748B"))
        }
        val titleGroup = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.BOTTOM
            addView(title)
            addView(versionTag)
        }
        statusBadge = TextView(this).apply {
            text = "STOPPED"
            textSize = 11f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            setPadding(dp(10), dp(4), dp(10), dp(4))
        }
        titleRow.addView(titleGroup, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        titleRow.addView(statusBadge)
        root.addView(titleRow, marginBottom(dp(14)))

        // ── 2-Menu Segmented Switcher (SSH Server | ADB Wireless) ────────
        val tabBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            background = roundedRect("#1E293B", 12)
            setPadding(dp(4), dp(4), dp(4), dp(4))
        }
        tabSshBtn = Button(this).apply {
            text = "SSH Server"
            textSize = 13f
            isAllCaps = false
            setTypeface(null, Typeface.BOLD)
            isFocusable = true
            setPadding(dp(10), dp(10), dp(10), dp(10))
            setOnClickListener { switchTab(0) }
        }
        tabAdbBtn = Button(this).apply {
            text = "ADB Wireless"
            textSize = 13f
            isAllCaps = false
            setTypeface(null, Typeface.BOLD)
            isFocusable = true
            setPadding(dp(10), dp(10), dp(10), dp(10))
            setOnClickListener { switchTab(1) }
        }
        tabBar.addView(tabSshBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(4) })
        tabBar.addView(tabAdbBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        root.addView(tabBar, marginBottom(dp(14)))

        // ═════════════════════════════════════════════════════════════════
        // MENU 1: SSH SERVER
        // ═════════════════════════════════════════════════════════════════
        sshTabContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }

        // Primary 1-Click START / STOP button (default focus for Android TV remote)
        toggleBtn = Button(this).apply {
            textSize = 16f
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
        sshTabContainer.addView(toggleBtn, marginBottom(dp(12)))

        // SSH Connection Info Card
        val sshConnCard = makeCard()
        sshConnCard.addView(sectionLabel("Alamat Koneksi SSH"))
        sshConnectionInfo = TextView(this).apply {
            textSize = 12.5f
            typeface = Typeface.MONOSPACE
            setTextColor(Color.parseColor("#38BDF8"))
            setPadding(0, dp(2), 0, dp(10))
        }
        sshConnCard.addView(sshConnectionInfo)
        val sshConnBtnRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val copySshBtn = makeSecondaryButton("Copy SSH") {
            val c = readInputs()
            val firstIp = NetworkHelper.getLocalIps(this).firstOrNull()?.ip ?: "<IP-ANDROID>"
            copyToClipboard("SSH Command", "ssh -o StrictHostKeyChecking=no -p ${c.port} ${c.user}@$firstIp")
        }
        val refreshBtn = makeSecondaryButton("Refresh IP") {
            refreshStatusAsync()
        }
        sshConnBtnRow.addView(copySshBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        sshConnBtnRow.addView(refreshBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        sshConnCard.addView(sshConnBtnRow)
        sshTabContainer.addView(sshConnCard, marginBottom(dp(12)))

        // SSH Config Card
        val sshCfgCard = makeCard()
        sshCfgCard.addView(sectionLabel("Konfigurasi SSH"))

        portInput = makeInput("2222", cfg.port.toString(), InputType.TYPE_CLASS_NUMBER)
        userInput = makeInput("admin", cfg.user, InputType.TYPE_CLASS_TEXT)
        passInput = makeInput("Kosong = tanpa password", cfg.pass, InputType.TYPE_CLASS_TEXT)

        // Compact 2-column row for Port & Username
        val portUserRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val portCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(fieldLabel("Port SSH"))
            addView(portInput)
        }
        val userCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(fieldLabel("Username"))
            addView(userInput)
        }
        portUserRow.addView(portCol, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        portUserRow.addView(userCol, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1.5f))
        sshCfgCard.addView(portUserRow, marginBottom(dp(10)))

        sshCfgCard.addView(fieldLabel("Password"))
        sshCfgCard.addView(passInput, marginBottom(dp(10)))

        autoStartCheck = CheckBox(this).apply {
            text = "Auto-Start saat perangkat menyala"
            textSize = 13f
            isChecked = cfg.autoStart
            setTextColor(Color.parseColor("#E2E8F0"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        keepAwakeCheck = CheckBox(this).apply {
            text = "Keep Awake (cegah Wi-Fi/CPU sleep)"
            textSize = 13f
            isChecked = cfg.keepAwake
            setTextColor(Color.parseColor("#E2E8F0"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        val suDetected = SshForegroundService.findSuBinary() != null
        useRootCheck = CheckBox(this).apply {
            text = if (suDetected) "Mode Root (su -> uid=0)" else "Mode Root (tidak tersedia)"
            textSize = 13f
            isEnabled = suDetected
            isChecked = suDetected && cfg.useRoot
            setTextColor(if (suDetected) Color.parseColor("#4ADE80") else Color.parseColor("#64748B"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        sshCfgCard.addView(autoStartCheck)
        sshCfgCard.addView(keepAwakeCheck)
        sshCfgCard.addView(useRootCheck)
        sshTabContainer.addView(sshCfgCard, marginBottom(dp(12)))

        // Permissions Helper (Compact 2-button bar)
        val permCard = makeCard()
        permCard.addView(sectionLabel("Izin Sistem (SFTP & Background)"))
        val permRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(4), 0, 0)
        }
        val storageBtn = makeSecondaryButton("Izin File (/sdcard)") { openAllFilesPermission() }
        val batteryBtn = makeSecondaryButton("Anti-Sleep Baterai") { requestIgnoreBatteryOptimization() }
        permRow.addView(storageBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        permRow.addView(batteryBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        permCard.addView(permRow)
        sshTabContainer.addView(permCard, marginBottom(dp(12)))

        root.addView(sshTabContainer)

        // ═════════════════════════════════════════════════════════════════
        // MENU 2: ADB WIRELESS
        // ═════════════════════════════════════════════════════════════════
        adbTabContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }

        // ADB Status & Connection Card
        val adbStatusCard = makeCard()
        val adbHeaderRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        adbHeaderRow.addView(sectionLabel("Status ADB Wireless"), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        adbStatusBadge = TextView(this).apply {
            text = "OFF"
            textSize = 11f
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            setPadding(dp(10), dp(3), dp(10), dp(3))
        }
        adbHeaderRow.addView(adbStatusBadge)
        adbStatusCard.addView(adbHeaderRow)

        adbStatusText = TextView(this).apply {
            textSize = 12f
            setTextColor(Color.parseColor("#94A3B8"))
            setPadding(0, dp(4), 0, dp(6))
            text = "Memeriksa status ADB..."
        }
        adbStatusCard.addView(adbStatusText)

        adbConnectionInfo = TextView(this).apply {
            textSize = 12.5f
            typeface = Typeface.MONOSPACE
            setTextColor(Color.parseColor("#4ADE80"))
            setPadding(0, 0, 0, dp(10))
        }
        adbStatusCard.addView(adbConnectionInfo)

        val adbCopyRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val copyAdbBtn = makeSecondaryButton("Copy ADB Connect") {
            val c = readInputs()
            val activePort = SshForegroundService.lastAdbStatus?.tcpPort?.takeIf { it > 0 } ?: c.adbPort
            val firstIp = NetworkHelper.getLocalIps(this).firstOrNull()?.ip ?: "<IP-ANDROID>"
            copyToClipboard("ADB Command", "adb connect $firstIp:$activePort")
        }
        val refreshAdbBtn = makeSecondaryButton("Cek Status") {
            refreshStatusAsync()
        }
        adbCopyRow.addView(copyAdbBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        adbCopyRow.addView(refreshAdbBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        adbStatusCard.addView(adbCopyRow)
        adbTabContainer.addView(adbStatusCard, marginBottom(dp(12)))

        // ADB Config & Action Card
        val adbControlCard = makeCard()
        adbControlCard.addView(sectionLabel("Konfigurasi & Kontrol ADB"))
        adbPortInput = makeInput("5555", cfg.adbPort.toString(), InputType.TYPE_CLASS_NUMBER)
        adbControlCard.addView(fieldLabel("Port TCP ADB"))
        adbControlCard.addView(adbPortInput, marginBottom(dp(8)))

        adbWirelessCheck = CheckBox(this).apply {
            text = "Otomatis aktifkan ADB saat START SSH"
            textSize = 13f
            isChecked = cfg.adbWireless
            setTextColor(Color.parseColor("#38BDF8"))
            setOnCheckedChangeListener { _, _ -> saveInputs() }
        }
        adbControlCard.addView(adbWirelessCheck, marginBottom(dp(10)))

        val adbActionRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val adbOnBtn = Button(this).apply {
            text = "Aktifkan ADB"
            textSize = 13f
            isAllCaps = false
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            background = roundedRect("#16A34A", 8)
            setPadding(dp(10), dp(11), dp(10), dp(11))
            setOnClickListener {
                saveInputs()
                val c = readInputs()
                Thread {
                    SshForegroundService.appendLog("[INFO] Mengaktifkan ADB Wireless port ${c.adbPort}...")
                    val res = AdbWirelessHelper.enable(this@MainActivity, c.adbPort, c.useRoot)
                    SshForegroundService.lastAdbStatus = res.status
                    SshForegroundService.appendLog(if (res.success) "[OK] ${res.message}" else "[WARN] ${res.message}")
                    runOnUiThread {
                        Toast.makeText(this@MainActivity, res.message, Toast.LENGTH_LONG).show()
                        refreshUi()
                    }
                }.start()
            }
        }
        val adbOffBtn = Button(this).apply {
            text = "Matikan ADB"
            textSize = 13f
            isAllCaps = false
            setTypeface(null, Typeface.BOLD)
            setTextColor(Color.WHITE)
            background = roundedRect("#475569", 8)
            setPadding(dp(10), dp(11), dp(10), dp(11))
            setOnClickListener {
                val c = readInputs()
                Thread {
                    SshForegroundService.appendLog("[INFO] Mematikan ADB Wireless...")
                    val res = AdbWirelessHelper.disable(this@MainActivity, c.useRoot)
                    SshForegroundService.lastAdbStatus = res.status
                    SshForegroundService.appendLog(if (res.success) "[OK] ${res.message}" else "[WARN] ${res.message}")
                    runOnUiThread {
                        Toast.makeText(this@MainActivity, res.message, Toast.LENGTH_SHORT).show()
                        refreshUi()
                    }
                }.start()
            }
        }
        adbActionRow.addView(adbOnBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
        adbActionRow.addView(adbOffBtn, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        adbControlCard.addView(adbActionRow)
        adbTabContainer.addView(adbControlCard, marginBottom(dp(12)))

        // Android 11+ One-Time Local Wireless Pairing Card
        if (LocalAdbManager.isSupported()) {
            val pairCard = makeCard()
            pairCard.addView(sectionLabel("Pairing Lokal 1x Saja (Android 11+)"))

            val pStatus = TextView(this).apply {
                textSize = 12f
                setPadding(0, dp(2), 0, dp(8))
            }
            pairingStatusText = pStatus
            pairCard.addView(pStatus)

            val notifPairBtn = Button(this).apply {
                text = "Mulai Pairing via Notifikasi (Rekomendasi)"
                textSize = 13f
                isAllCaps = false
                setTypeface(null, Typeface.BOLD)
                setTextColor(Color.WHITE)
                background = roundedRect("#0284C7", 8)
                setPadding(dp(10), dp(12), dp(10), dp(12))
                setOnClickListener {
                    saveInputs()
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                    ) {
                        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 101)
                        Toast.makeText(
                            this@MainActivity,
                            "Izinkan Notifikasi dulu agar bisa input kode pairing dari bar notifikasi.",
                            Toast.LENGTH_LONG
                        ).show()
                        return@setOnClickListener
                    }
                    AdbPairingService.startPairing(this@MainActivity)
                    Toast.makeText(
                        this@MainActivity,
                        "Notifikasi Pairing aktif! Buka Wireless Debugging -> Pair device with pairing code, lalu balas kode di bar notifikasi.",
                        Toast.LENGTH_LONG
                    ).show()
                    openDeveloperOptions()
                }
            }
            pairCard.addView(notifPairBtn, marginBottom(dp(10)))

            val manualLabel = TextView(this).apply {
                text = "Atau input manual (jika pakai Split-Screen / TV):"
                textSize = 11.5f
                setTextColor(Color.parseColor("#94A3B8"))
                setPadding(0, dp(2), 0, dp(6))
            }
            pairCard.addView(manualLabel)

            val pairRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
            val pPort = makeInput("Port Pairing", "", InputType.TYPE_CLASS_NUMBER)
            val pCode = makeInput("Kode 6 Digit", "", InputType.TYPE_CLASS_NUMBER)
            pairPortInput = pPort
            pairCodeInput = pCode
            pairRow.addView(pPort, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginEnd = dp(8) })
            pairRow.addView(pCode, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            pairCard.addView(pairRow, marginBottom(dp(8)))

            val pairBtn = makeSecondaryButton("Pair Manual & Set Port ADB") {
                saveInputs()
                val c = readInputs()
                val portVal = pPort.text.toString().trim().toIntOrNull() ?: 0
                val codeVal = pCode.text.toString().trim()
                Thread {
                    SshForegroundService.appendLog("[INFO] Pairing ADB Lokal ke 127.0.0.1:$portVal...")
                    val (pairOk, pairMsg) = LocalAdbManager.pairLocal(this@MainActivity, portVal, codeVal)
                    SshForegroundService.appendLog(if (pairOk) "[OK] $pairMsg" else "[WARN] $pairMsg")
                    var finalMsg = pairMsg
                    if (pairOk) {
                        Thread.sleep(350)
                        SshForegroundService.appendLog("[INFO] Pairing sukses! Mengaktifkan tcpip:${c.adbPort}...")
                        val (tcpOk, tcpMsg) = LocalAdbManager.enableTcpIpViaLocalAdb(this@MainActivity, c.adbPort)
                        SshForegroundService.appendLog(if (tcpOk) "[OK] $tcpMsg" else "[WARN] $tcpMsg")
                        finalMsg = tcpMsg
                    }
                    SshForegroundService.lastAdbStatus = AdbWirelessHelper.getStatus(this@MainActivity)
                    runOnUiThread {
                        if (pairOk) {
                            pPort.setText("")
                            pCode.setText("")
                        }
                        Toast.makeText(this@MainActivity, finalMsg, Toast.LENGTH_LONG).show()
                        refreshUi()
                    }
                }.start()
            }
            pairCard.addView(pairBtn, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            adbTabContainer.addView(pairCard, marginBottom(dp(12)))
        } else {
            // Android 7-10 info card
            val legacyCard = makeCard()
            legacyCard.addView(sectionLabel("Info Android ${Build.VERSION.RELEASE}"))
            val infoText = TextView(this).apply {
                text = "Pada TV Box (SELinux Permissive) atau perangkat Root, klik 'Aktifkan ADB' di atas untuk langsung membuka port 5555 tanpa PC.\nJika diblokir SELinux Enforcing non-root, jalankan sekali lewat USB: adb tcpip 5555."
                textSize = 12f
                setTextColor(Color.parseColor("#94A3B8"))
            }
            legacyCard.addView(infoText)
            adbTabContainer.addView(legacyCard, marginBottom(dp(12)))
        }

        root.addView(adbTabContainer)

        // ── Shared Compact Live Log ──────────────────────────────────────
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
            text = "Siap. Pilih menu SSH Server atau ADB Wireless."
        }
        logScroll.addView(logView, MATCH_PARENT, WRAP_CONTENT)
        logCard.addView(logScroll, LinearLayout.LayoutParams(MATCH_PARENT, dp(135)).apply {
            topMargin = dp(8)
        })
        root.addView(logCard)

        setContentView(rootScroll)
        switchTab(0)
        toggleBtn.requestFocus()
    }

    override fun onStart() {
        super.onStart()
        SshForegroundService.addListener(stateListener)
        refreshStatusAsync()
        refreshUi()
    }

    override fun onStop() {
        SshForegroundService.removeListener(stateListener)
        saveInputs()
        super.onStop()
    }

    private fun switchTab(tabIndex: Int) {
        activeTab = tabIndex
        sshTabContainer.visibility = if (tabIndex == 0) View.VISIBLE else View.GONE
        adbTabContainer.visibility = if (tabIndex == 1) View.VISIBLE else View.GONE

        tabSshBtn.background = roundedRect(if (tabIndex == 0) "#2563EB" else "#1E293B", 9)
        tabSshBtn.setTextColor(if (tabIndex == 0) Color.WHITE else Color.parseColor("#94A3B8"))

        tabAdbBtn.background = roundedRect(if (tabIndex == 1) "#2563EB" else "#1E293B", 9)
        tabAdbBtn.setTextColor(if (tabIndex == 1) Color.WHITE else Color.parseColor("#94A3B8"))
    }

    private fun refreshStatusAsync() {
        Thread {
            SshForegroundService.lastAdbStatus = AdbWirelessHelper.getStatus(this)
            runOnUiThread { refreshUi() }
        }.start()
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
        statusBadge.text = if (running) "SSH ON" else "SSH OFF"
        statusBadge.background = roundedRect(if (running) "#16A34A" else "#475569", 10)

        toggleBtn.text = if (running) "STOP SSH SERVER" else "START SSH SERVER"
        toggleBtn.background = roundedRect(if (running) "#DC2626" else "#22C55E", 12)

        val adbSt = SshForegroundService.lastAdbStatus
        if (adbSt != null) {
            adbStatusBadge.text = when {
                adbSt.tcpPort > 0 -> "PORT ${adbSt.tcpPort}"
                adbSt.wifiDebuggingEnabled -> "WI-FI DBG"
                else -> "OFF"
            }
            adbStatusBadge.background = roundedRect(if (adbSt.isActive) "#16A34A" else "#475569", 10)
            adbStatusText.text = adbSt.summary()
            adbStatusText.setTextColor(
                if (adbSt.isActive) Color.parseColor("#4ADE80") else Color.parseColor("#94A3B8")
            )
        } else {
            adbStatusBadge.text = "..."
            adbStatusBadge.background = roundedRect("#475569", 10)
            adbStatusText.text = "Memeriksa status ADB..."
            adbStatusText.setTextColor(Color.parseColor("#94A3B8"))
        }

        pairingStatusText?.let { pStatus ->
            if (LocalAdbManager.isPaired(this)) {
                pStatus.text = "Status: SUDAH TER-PAIR (kunci tersimpan permanen, tidak perlu pair ulang)"
                pStatus.setTextColor(Color.parseColor("#4ADE80"))
            } else {
                pStatus.text = "Status: Belum pairing. Klik tombol biru di bawah -> Pair with pairing code -> balas kode di bar notifikasi!"
                pStatus.setTextColor(Color.parseColor("#FBBF24"))
            }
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
            sshConnectionInfo.text = "Belum terhubung ke Wi-Fi / LAN / VPN.\nPort: ${cfg.port} • User: ${cfg.user}"
            adbConnectionInfo.text = "Belum terhubung ke jaringan Wi-Fi / LAN."
        } else {
            val sshSb = StringBuilder()
            val adbSb = StringBuilder()
            val activeAdb = SshForegroundService.lastAdbStatus?.tcpPort?.takeIf { it > 0 } ?: cfg.adbPort
            for (item in ips) {
                sshSb.append("[${item.label}] ssh -o StrictHostKeyChecking=no -p ${cfg.port} ${cfg.user}@${item.ip}\n")
                adbSb.append("[${item.label}] adb connect ${item.ip}:$activeAdb\n")
            }
            sshConnectionInfo.text = sshSb.toString().trimEnd()
            adbConnectionInfo.text = adbSb.toString().trimEnd()
        }
    }

    private fun copyToClipboard(label: String, text: String) {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText(label, text))
        Toast.makeText(this, "Disalin: $text", Toast.LENGTH_SHORT).show()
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
                Toast.makeText(this, "Tap Build Number 7x untuk membuka Developer Options.", Toast.LENGTH_LONG).show()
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
                Toast.makeText(this, "Optimasi baterai sudah dinonaktifkan.", Toast.LENGTH_SHORT).show()
                return
            }
            val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                data = Uri.parse("package:$packageName")
            }
            startActivity(intent)
        } catch (_: Exception) {
            Toast.makeText(this, "Buka Pengaturan Baterai secara manual.", Toast.LENGTH_SHORT).show()
        }
    }

    private fun makeCard(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = roundedRect("#1E293B", 12)
        setPadding(dp(14), dp(14), dp(14), dp(14))
    }

    private fun sectionLabel(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 13.5f
        setTypeface(null, Typeface.BOLD)
        setTextColor(Color.parseColor("#F8FAFC"))
        setPadding(0, 0, 0, dp(6))
    }

    private fun fieldLabel(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 11.5f
        setTextColor(Color.parseColor("#94A3B8"))
        setPadding(0, 0, 0, dp(4))
    }

    private fun makeInput(hintText: String, value: String, inputTypeFlag: Int): EditText = EditText(this).apply {
        hint = hintText
        setText(value)
        inputType = inputTypeFlag
        textSize = 14f
        setTextColor(Color.WHITE)
        setHintTextColor(Color.parseColor("#64748B"))
        background = roundedRect("#0F172A", 8)
        setPadding(dp(12), dp(9), dp(12), dp(9))
    }

    private fun makeSecondaryButton(label: String, onClick: () -> Unit): Button = Button(this).apply {
        text = label
        textSize = 12f
        isAllCaps = false
        setTextColor(Color.WHITE)
        background = roundedRect("#334155", 8)
        setPadding(dp(10), dp(9), dp(10), dp(9))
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
