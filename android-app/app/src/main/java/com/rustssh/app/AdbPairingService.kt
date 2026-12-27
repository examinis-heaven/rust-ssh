package com.rustssh.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.RemoteInput
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Shizuku-style Wireless Debugging Pairing Service for Android 11-15+.
 *
 * Keeps an ongoing notification with Direct Reply (RemoteInput) and listens via mDNS
 * (`_adb-tls-pairing._tcp.`) to auto-detect the dynamic pairing port while the user stays
 * on the Settings -> Developer Options -> Wireless Debugging pairing dialog.
 */
class AdbPairingService : Service() {

    companion object {
        private const val CHANNEL_ID = "rust_ssh_adb_pairing"
        private const val NOTIF_ID = 2002
        private const val NOTIF_RESULT_ID = 2003
        private const val KEY_PAIRING_INPUT = "key_pairing_code"

        const val ACTION_START = "com.rustssh.app.ACTION_PAIRING_START"
        const val ACTION_REPLY = "com.rustssh.app.ACTION_PAIRING_REPLY"
        const val ACTION_STOP = "com.rustssh.app.ACTION_PAIRING_STOP"

        private const val SERVICE_TYPE = "_adb-tls-pairing._tcp."

        val isSearching = AtomicBoolean(false)

        fun startPairing(context: Context) {
            val intent = Intent(context, AdbPairingService::class.java).apply {
                action = ACTION_START
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stopPairing(context: Context) {
            val intent = Intent(context, AdbPairingService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }
    }

    private var nsdManager: NsdManager? = null
    private var discoveryListener: NsdManager.DiscoveryListener? = null
    private val detectedPort = AtomicInteger(0)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureChannel()
        when (intent?.action) {
            ACTION_STOP -> {
                stopDiscovery()
                isSearching.set(false)
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_REPLY -> {
                val inputText = RemoteInput.getResultsFromIntent(intent)
                    ?.getCharSequence(KEY_PAIRING_INPUT)
                    ?.toString()
                    ?.trim()
                    .orEmpty()
                handlePairingReply(inputText)
                return START_NOT_STICKY
            }
            else -> {
                isSearching.set(true)
                detectedPort.set(0)
                val notif = buildPairingNotification(
                    title = "Menunggu Dialog Pairing ADB...",
                    body = "Buka Wireless Debugging -> Pair device with pairing code. Port akan terdeteksi otomatis, lalu balas 6 digit kode di sini."
                )
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
                } else {
                    startForeground(NOTIF_ID, notif)
                }
                startDiscovery()
                SshForegroundService.appendLog("[INFO] Mode Pairing via Notifikasi aktif (mendengarkan mDNS _adb-tls-pairing._tcp)...")
                return START_NOT_STICKY
            }
        }
    }

    override fun onDestroy() {
        stopDiscovery()
        isSearching.set(false)
        super.onDestroy()
    }

    private fun startDiscovery() {
        stopDiscovery()
        try {
            val mgr = getSystemService(Context.NSD_SERVICE) as NsdManager
            nsdManager = mgr
            val listener = object : NsdManager.DiscoveryListener {
                override fun onDiscoveryStarted(regType: String) {}
                override fun onDiscoveryStopped(serviceType: String) {}
                override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                    SshForegroundService.appendLog("[WARN] mDNS pairing start gagal (code=$errorCode). Anda tetap bisa ketik: PORT KODE di notifikasi.")
                }
                override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}

                override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                    if (!serviceInfo.serviceType.contains("adb-tls-pairing")) return
                    @Suppress("DEPRECATION")
                    try {
                        mgr.resolveService(serviceInfo, object : NsdManager.ResolveListener {
                            override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {}
                            override fun onServiceResolved(info: NsdServiceInfo) {
                                val port = info.port
                                if (port in 1025..65535) {
                                    detectedPort.set(port)
                                    SshForegroundService.appendLog("[OK] Port Pairing ADB terdeteksi otomatis via mDNS: $port")
                                    updateNotification(
                                        title = "Port Pairing $port Terdeteksi!",
                                        body = "Klik 'Masukkan Kode' di bawah lalu ketik 6 digit kode pairing (tidak perlu ketik port)."
                                    )
                                }
                            }
                        })
                    } catch (_: Exception) {
                    }
                }

                override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                    // Keep last detectedPort until a new one appears or pairing finishes
                }
            }
            discoveryListener = listener
            mgr.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (e: Exception) {
            SshForegroundService.appendLog("[WARN] Gagal memulai mDNS pairing: ${e.message}")
        }
    }

    private fun stopDiscovery() {
        try {
            discoveryListener?.let { listener ->
                nsdManager?.stopServiceDiscovery(listener)
            }
        } catch (_: Exception) {
        }
        discoveryListener = null
    }

    private fun handlePairingReply(rawInput: String) {
        val (port, code) = parsePortAndCode(rawInput, detectedPort.get())
        if (port !in 1025..65535 || code.length != 6) {
            val errMsg = if (detectedPort.get() <= 0) {
                "Port belum terdeteksi mDNS. Balas dengan format: PORT KODE (contoh: 41235 123456)."
            } else {
                "Kode pairing harus 6 digit angka (port terdeteksi: ${detectedPort.get()})."
            }
            SshForegroundService.appendLog("[WARN] $errMsg")
            updateNotification("Pairing Perlu Diulang", errMsg)
            return
        }

        updateNotification("Memproses Pairing...", "Menghubungkan ke 127.0.0.1:$port...")

        Thread {
            SshForegroundService.appendLog("[INFO] Pairing via Notifikasi -> 127.0.0.1:$port...")
            val (pairOk, pairMsg) = LocalAdbManager.pairLocal(this, port, code)
            SshForegroundService.appendLog(if (pairOk) "[OK] $pairMsg" else "[WARN] $pairMsg")

            if (!pairOk) {
                updateNotification("Pairing Gagal — Coba Lagi", pairMsg)
                return@Thread
            }

            // Pairing succeeded! Immediately switch adbd to configured TCP port (default 5555)
            val cfg = SshConfig.load(this)
            Thread.sleep(350)
            SshForegroundService.appendLog("[INFO] Pairing sukses! Mengaktifkan ADB port ${cfg.adbPort}...")
            val (tcpOk, tcpMsg) = LocalAdbManager.enableTcpIpViaLocalAdb(this, cfg.adbPort)
            SshForegroundService.appendLog(if (tcpOk) "[OK] $tcpMsg" else "[WARN] $tcpMsg")
            SshForegroundService.lastAdbStatus = AdbWirelessHelper.getStatus(this)

            stopDiscovery()
            isSearching.set(false)
            postResultNotification(
                title = if (tcpOk) "Pairing Sukses & ADB Port ${cfg.adbPort} Aktif!" else "Pairing Sukses (Kunci Tersimpan)",
                body = tcpMsg
            )
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }.start()
    }

    private fun parsePortAndCode(raw: String, autoPort: Int): Pair<Int, String> {
        val tokens = raw.split(Regex("[\\s:,;-]+")).filter { it.isNotBlank() }
        return when {
            tokens.size >= 2 -> {
                val a = tokens[0]
                val b = tokens[1]
                // Support both "PORT CODE" and "CODE PORT"
                if (a.length == 6 && a.all { it.isDigit() } && (b.toIntOrNull() ?: 0) in 1025..65535 && b.length != 6) {
                    (b.toIntOrNull() ?: 0) to a
                } else {
                    (a.toIntOrNull() ?: 0) to b
                }
            }
            tokens.size == 1 -> {
                val only = tokens[0]
                autoPort to only
            }
            else -> 0 to ""
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java)
            val ch = NotificationChannel(
                CHANNEL_ID,
                "Rust SSH — Pairing ADB Wireless",
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Input kode pairing Wireless Debugging langsung dari bar notifikasi"
            }
            nm.createNotificationChannel(ch)
        }
    }

    private fun updateNotification(title: String, body: String) {
        val nm = getSystemService(NotificationManager::class.java)
        nm.notify(NOTIF_ID, buildPairingNotification(title, body))
    }

    private fun buildPairingNotification(title: String, body: String): Notification {
        val port = detectedPort.get()
        val hintLabel = if (port > 0) {
            "Masukkan 6 digit kode (Port $port)"
        } else {
            "Ketik 6 digit kode (atau PORT KODE)"
        }

        val remoteInput = RemoteInput.Builder(KEY_PAIRING_INPUT)
            .setLabel(hintLabel)
            .build()

        val replyIntent = Intent(this, AdbPairingService::class.java).apply {
            action = ACTION_REPLY
        }
        val replyFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val replyPi = PendingIntent.getService(this, 10, replyIntent, replyFlags)

        val replyAction = NotificationCompat.Action.Builder(
            android.R.drawable.ic_menu_send,
            "Masukkan Kode",
            replyPi
        )
            .addRemoteInput(remoteInput)
            .setAllowGeneratedReplies(false)
            .build()

        val stopIntent = Intent(this, AdbPairingService::class.java).apply {
            action = ACTION_STOP
        }
        val stopPi = PendingIntent.getService(
            this,
            11,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val openAppPi = PendingIntent.getActivity(
            this,
            12,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setOngoing(true)
            .setContentIntent(openAppPi)
            .addAction(replyAction)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Batal", stopPi)
            .build()
    }

    private fun postResultNotification(title: String, body: String) {
        val openAppPi = PendingIntent.getActivity(
            this,
            13,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val notif = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_upload_done)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .setContentIntent(openAppPi)
            .build()
        val nm = getSystemService(NotificationManager::class.java)
        nm.notify(NOTIF_RESULT_ID, notif)
    }
}
