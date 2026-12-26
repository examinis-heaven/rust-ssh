package com.rustssh.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean

class SshForegroundService : Service() {

    companion object {
        const val ACTION_START = "com.rustssh.app.ACTION_START"
        const val ACTION_STOP = "com.rustssh.app.ACTION_STOP"
        private const val CHANNEL_ID = "rust_ssh_server_channel"
        private const val NOTIF_ID = 1022

        val isRunning = AtomicBoolean(false)
        @Volatile
        var lastAdbStatus: AdbWirelessHelper.AdbStatus? = null
        private val logBuffer = CopyOnWriteArrayList<String>()
        private val listeners = CopyOnWriteArrayList<() -> Unit>()

        fun getLogs(): String = logBuffer.joinToString("\n")

        fun clearLogs() {
            logBuffer.clear()
            notifyListeners()
        }

        fun appendLog(line: String) {
            logBuffer.add(line)
            while (logBuffer.size > 200) {
                logBuffer.removeAt(0)
            }
            notifyListeners()
        }

        fun addListener(listener: () -> Unit) {
            listeners.add(listener)
        }

        fun removeListener(listener: () -> Unit) {
            listeners.remove(listener)
        }

        private fun notifyListeners() {
            for (l in listeners) {
                try {
                    l()
                } catch (_: Exception) {
                }
            }
        }

        fun findSuBinary(): String? {
            val candidates = listOf(
                "/system/bin/su",
                "/system/xbin/su",
                "/sbin/su",
                "/su/bin/su",
                "/vendor/bin/su",
                "/data/local/xbin/su",
                "/data/local/bin/su"
            )
            return candidates.firstOrNull { File(it).exists() }
        }

        private fun shQuote(s: String): String = "'" + s.replace("'", "'\\''") + "'"

        fun startService(context: Context) {
            val intent = Intent(context, SshForegroundService::class.java).apply {
                action = ACTION_START
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stopService(context: Context) {
            val intent = Intent(context, SshForegroundService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }

    private var sshProcess: Process? = null
    private var startedAsRoot: Boolean = false
    private var readerThread: Thread? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ensureNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopSshProcess()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            else -> {
                val cfg = SshConfig.load(this)
                startForeground(NOTIF_ID, buildNotification(cfg))
                startSshProcess(cfg)
                if (cfg.adbWireless) {
                    Thread {
                        appendLog("[INFO] Mengaktifkan ADB Wireless di port ${cfg.adbPort}...")
                        val res = AdbWirelessHelper.enable(this, cfg.adbPort, cfg.useRoot)
                        lastAdbStatus = res.status
                        if (res.success) {
                            appendLog("[OK] ${res.message}")
                        } else {
                            appendLog("[WARN] ${res.message}")
                        }
                        notifyListeners()
                    }.apply {
                        isDaemon = true
                        start()
                    }
                }
                return START_STICKY
            }
        }
    }

    override fun onDestroy() {
        stopSshProcess()
        super.onDestroy()
    }

    private fun startSshProcess(cfg: SshConfig) {
        stopSshProcess()

        val exeFile = File(applicationInfo.nativeLibraryDir, "librust_sshd.so")
        if (!exeFile.exists()) {
            appendLog("[ERROR] Binary native tidak ditemukan: ${exeFile.absolutePath}")
            isRunning.set(false)
            notifyListeners()
            return
        }

        if (cfg.keepAwake) {
            acquireLocks()
        }

        val hostKey = File(filesDir, "host_key_ed25519").absolutePath
        val baseArgs = listOf(
            exeFile.absolutePath,
            "-H", "0.0.0.0",
            "-p", cfg.port.toString(),
            "-u", "${cfg.user}:${cfg.pass}",
            "-k", hostKey,
            "--no-qr",
            "--no-firewall"
        )

        val suBin = if (cfg.useRoot) findSuBinary() else null
        val launchArgs = if (cfg.useRoot && suBin != null) {
            val cmdLine = baseArgs.joinToString(" ") { shQuote(it) }
            startedAsRoot = true
            appendLog("[INFO] Memulai rust-sshd dalam MODE ROOT ($suBin -> uid=0) di port ${cfg.port}...")
            listOf(suBin, "-c", "exec $cmdLine")
        } else {
            if (cfg.useRoot && suBin == null) {
                appendLog("[WARN] Binary 'su' tidak ditemukan di perangkat ini — otomatis beralih ke mode normal.")
            }
            startedAsRoot = false
            appendLog("[INFO] Memulai rust-sshd di port ${cfg.port} (user=${cfg.user})...")
            baseArgs
        }

        try {
            val pb = ProcessBuilder(launchArgs)
                .directory(filesDir)
                .redirectErrorStream(true)
            pb.environment()["HOME"] = "/sdcard"
            val proc = pb.start()
            sshProcess = proc
            isRunning.set(true)
            notifyListeners()

            readerThread = Thread {
                try {
                    BufferedReader(InputStreamReader(proc.inputStream)).use { reader ->
                        var line: String?
                        while (reader.readLine().also { line = it } != null) {
                            appendLog(line!!)
                        }
                    }
                } catch (_: Exception) {
                } finally {
                    val exitCode = try {
                        proc.waitFor()
                    } catch (_: Exception) {
                        -1
                    }
                    if (sshProcess === proc) {
                        isRunning.set(false)
                        appendLog("[INFO] rust-sshd berhenti (exit=$exitCode).")
                        notifyListeners()
                    }
                }
            }.apply {
                isDaemon = true
                start()
            }
        } catch (e: Exception) {
            appendLog("[ERROR] Gagal menjalankan rust-sshd: ${e.message}")
            isRunning.set(false)
            notifyListeners()
        }
    }

    private fun stopSshProcess() {
        val proc = sshProcess
        val wasRoot = startedAsRoot
        sshProcess = null
        startedAsRoot = false
        if (proc != null) {
            try {
                proc.destroy()
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    proc.destroyForcibly()
                }
            } catch (_: Exception) {
            }
        }
        if (wasRoot) {
            try {
                val suBin = findSuBinary() ?: "su"
                ProcessBuilder(suBin, "-c", "pkill -f librust_sshd.so || killall librust_sshd.so").start()
            } catch (_: Exception) {
            }
        }
        readerThread = null
        releaseLocks()
        if (isRunning.getAndSet(false)) {
            appendLog("[INFO] Server SSH dihentikan.")
            notifyListeners()
        }
    }

    private fun acquireLocks() {
        try {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "RustSSH::WakeLock").apply {
                setReferenceCounted(false)
                acquire()
            }
            val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            @Suppress("DEPRECATION")
            wifiLock = wm.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "RustSSH::WifiLock").apply {
                setReferenceCounted(false)
                acquire()
            }
        } catch (_: Exception) {
        }
    }

    private fun releaseLocks() {
        try {
            wakeLock?.let { if (it.isHeld) it.release() }
        } catch (_: Exception) {
        }
        wakeLock = null
        try {
            wifiLock?.let { if (it.isHeld) it.release() }
        } catch (_: Exception) {
        }
        wifiLock = null
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Rust SSH Server",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Menjaga Rust SSH & SFTP server tetap berjalan di background"
            }
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(cfg: SshConfig): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val stopIntent = PendingIntent.getService(
            this,
            1,
            Intent(this, SshForegroundService::class.java).apply { action = ACTION_STOP },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val ips = NetworkHelper.getLocalIps(this)
        val ipText = ips.firstOrNull()?.ip ?: "0.0.0.0"
        val adbNote = if (cfg.adbWireless) " | ADB :${cfg.adbPort}" else ""

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_launcher)
            .setContentTitle("Rust SSH Server Aktif")
            .setContentText("ssh -p ${cfg.port} ${cfg.user}@$ipText$adbNote")
            .setOngoing(true)
            .setContentIntent(openIntent)
            .addAction(0, "STOP", stopIntent)
            .build()
    }
}
