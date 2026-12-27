package com.rustssh.app

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import java.io.BufferedReader
import java.io.InputStreamReader

object AdbWirelessHelper {

    data class AdbStatus(
        val tcpPort: Int,
        val wifiDebuggingEnabled: Boolean,
        val usbDebuggingEnabled: Boolean,
        val selinuxMode: String,
        val hasWriteSecureSettings: Boolean,
        val hasSu: Boolean
    ) {
        val isActive: Boolean
            get() = tcpPort > 0 || wifiDebuggingEnabled

        fun summary(): String {
            return when {
                tcpPort > 0 -> "AKTIF — TCP port $tcpPort (adb connect <IP>:$tcpPort)"
                wifiDebuggingEnabled -> "AKTIF — Wireless Debugging (Android ${Build.VERSION.RELEASE} / port dinamis di Developer Options)"
                else -> "MATI (mode USB) • Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) • SELinux: $selinuxMode"
            }
        }
    }

    data class AdbResult(
        val success: Boolean,
        val status: AdbStatus,
        val message: String
    )

    fun hasWriteSecureSettings(context: Context): Boolean {
        return context.checkSelfPermission("android.permission.WRITE_SECURE_SETTINGS") ==
            PackageManager.PERMISSION_GRANTED
    }

    fun getStatus(context: Context): AdbStatus {
        val tcpPort = getCurrentPort()
        val usbEnabled = try {
            Settings.Global.getInt(context.contentResolver, Settings.Global.ADB_ENABLED, 0) == 1
        } catch (_: Exception) {
            false
        }
        val wifiDbg = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            try {
                Settings.Global.getInt(context.contentResolver, "adb_wifi_enabled", 0) == 1
            } catch (_: Exception) {
                false
            }
        } else {
            false
        }
        val selinux = runShell("getenforce 2>/dev/null || echo unknown", useSu = false)
            .second.trim().ifBlank { "unknown" }
        return AdbStatus(
            tcpPort = tcpPort,
            wifiDebuggingEnabled = wifiDbg,
            usbDebuggingEnabled = usbEnabled,
            selinuxMode = selinux,
            hasWriteSecureSettings = hasWriteSecureSettings(context),
            hasSu = SshForegroundService.findSuBinary() != null
        )
    }

    fun getCurrentPort(): Int {
        val out = runShell("getprop service.adb.tcp.port", useSu = false).second.trim()
        val p = out.toIntOrNull() ?: 0
        if (p > 0) return p
        val persist = runShell("getprop persist.adb.tcp.port", useSu = false).second.trim()
        return persist.toIntOrNull()?.takeIf { it > 0 && isPortListening(it) } ?: 0
    }

    private fun isPortListening(port: Int): Boolean {
        val out = runShell(
            "netstat -ltn 2>/dev/null | grep -E ':$port[[:space:]]' || ss -ltn 2>/dev/null | grep -E ':$port[[:space:]]'",
            useSu = false
        ).second
        return out.isNotBlank()
    }

    /**
     * Multi-strategy ADB Wireless activation covering Android 7 through Android 15+:
     * 1. Direct setprop + ctl.restart adbd + stop/start adbd (works on userdebug / SELinux Permissive TV Boxes, e.g. Amlogic p291).
     * 2. Root (`su`) setprop + settings put global adb_enabled/adb_wifi_enabled + restart adbd (works on any rooted Android 7-15+).
     * 3. Android 11-15+ Local Wireless ADB (`LocalAdbManager`): connects to local adbd via mDNS using
     *    the persisted RSA certificate (1-time pairing) and sends `tcpip:<port>` directly to `adbd` (zero root, zero PC).
     * 4. WRITE_SECURE_SETTINGS via ContentResolver (works on non-root Android 7-15+ after one-time `adb shell pm grant`):
     *    - Android 11+ (API 30+): enables official `adb_wifi_enabled=1`
     *    - Custom ROMs (LineageOS/etc.): sets `adb_port=<port>` & `adb_enabled=1`
     */
    fun enable(context: Context, port: Int, preferRoot: Boolean): AdbResult {
        val safePort = port.coerceIn(1025, 65535)
        val hasSu = SshForegroundService.findSuBinary() != null
        val canWriteSecure = hasWriteSecureSettings(context)

        // Strategy 1 & 2: Shell setprop + adbd restart (direct for Permissive/userdebug, and/or via su)
        val propScript = buildEnableScript(safePort, includeGlobalSettings = false)
        val rootScript = buildEnableScript(safePort, includeGlobalSettings = true)

        val firstUseSu = preferRoot && hasSu
        val (_, out1) = runShell(if (firstUseSu) rootScript else propScript, useSu = firstUseSu)
        Thread.sleep(350)
        var status = getStatus(context)

        if (status.tcpPort != safePort && hasSu && !firstUseSu) {
            runShell(rootScript, useSu = true)
            Thread.sleep(350)
            status = getStatus(context)
        }

        if (status.tcpPort == safePort) {
            return AdbResult(
                success = true,
                status = status,
                message = "ADB Wireless aktif di port $safePort (adb connect <IP>:$safePort)"
            )
        }

        // If WRITE_SECURE_SETTINGS is granted on Android 11+, ensure Wireless Debugging is ON before LocalAdbManager connects
        if (canWriteSecure) {
            try {
                Settings.Global.putInt(context.contentResolver, Settings.Global.DEVELOPMENT_SETTINGS_ENABLED, 1)
                Settings.Global.putInt(context.contentResolver, Settings.Global.ADB_ENABLED, 1)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    Settings.Global.putInt(context.contentResolver, "adb_wifi_enabled", 1)
                } else {
                    // LineageOS / AOSP custom ROMs (Android 7-10)
                    Settings.Global.putInt(context.contentResolver, "adb_port", safePort)
                }
                Thread.sleep(300)
                status = getStatus(context)
                if (status.tcpPort == safePort) {
                    return AdbResult(
                        success = true,
                        status = status,
                        message = "ADB Wireless aktif di port ${status.tcpPort} (via WRITE_SECURE_SETTINGS)"
                    )
                }
            } catch (_: Exception) {
            }
        }

        // Strategy 3: Android 11-15+ Local Wireless ADB (1-time paired RSA key -> autoConnect -> tcpip:<port>)
        if (LocalAdbManager.isSupported() && (LocalAdbManager.isPaired(context) || status.wifiDebuggingEnabled)) {
            val (ok, localMsg) = LocalAdbManager.enableTcpIpViaLocalAdb(context, safePort, timeoutMs = 4500L)
            status = getStatus(context)
            if (ok) {
                return AdbResult(
                    success = true,
                    status = status,
                    message = localMsg
                )
            }
        }

        // Already enabled by user via Android 11+ Wireless Debugging (even if not yet paired for tcpip:5555)?
        if (status.wifiDebuggingEnabled) {
            return AdbResult(
                success = true,
                status = status,
                message = "Wireless Debugging aktif. Untuk pindah ke port $safePort permanen tanpa PC, lakukan Pairing 1x di panel ADB."
            )
        }

        val hint = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            "Perangkat Android ${Build.VERSION.RELEASE} non-root (${status.selinuxMode}): klik 'Dev / Wireless ADB', nyalakan Wireless Debugging, lalu lakukan Pairing 1x di panel ADB untuk pindah ke port $safePort."
        } else {
            val errDetail = out1.trim().take(80).ifBlank { "SELinux ${status.selinuxMode}, non-root" }
            "Android ${Build.VERSION.RELEASE} memblokir setprop ($errDetail). Aktifkan lewat USB sekali: adb tcpip $safePort"
        }

        return AdbResult(
            success = false,
            status = status,
            message = hint
        )
    }

    fun disable(context: Context, preferRoot: Boolean): AdbResult {
        val hasSu = SshForegroundService.findSuBinary() != null
        val canWriteSecure = hasWriteSecureSettings(context)

        val script = """
            setprop service.adb.tcp.port 0
            setprop persist.adb.tcp.port 0
            setprop ctl.restart adbd 2>/dev/null || (stop adbd; start adbd) 2>/dev/null
        """.trimIndent()

        val rootScript = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            "$script\nsettings put global adb_wifi_enabled 0 2>/dev/null"
        } else {
            script
        }

        val firstUseSu = preferRoot && hasSu
        runShell(if (firstUseSu) rootScript else script, useSu = firstUseSu)
        Thread.sleep(300)
        var status = getStatus(context)

        if (status.isActive && hasSu && !firstUseSu) {
            runShell(rootScript, useSu = true)
            Thread.sleep(300)
            status = getStatus(context)
        }

        if (status.isActive && canWriteSecure) {
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    Settings.Global.putInt(context.contentResolver, "adb_wifi_enabled", 0)
                } else {
                    Settings.Global.putInt(context.contentResolver, "adb_port", -1)
                }
                Thread.sleep(250)
                status = getStatus(context)
            } catch (_: Exception) {
            }
        }

        return if (!status.isActive) {
            AdbResult(
                success = true,
                status = status,
                message = "ADB Wireless dimatikan (adbd kembali ke mode USB)"
            )
        } else {
            AdbResult(
                success = false,
                status = status,
                message = "Tidak bisa mematikan ADB otomatis (SELinux ${status.selinuxMode}, non-root). Matikan dari Developer Options."
            )
        }
    }

    private fun buildEnableScript(port: Int, includeGlobalSettings: Boolean): String {
        val sb = StringBuilder()
        if (includeGlobalSettings) {
            sb.append("settings put global development_settings_enabled 1 2>/dev/null\n")
            sb.append("settings put global adb_enabled 1 2>/dev/null\n")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                sb.append("settings put global adb_wifi_enabled 1 2>/dev/null\n")
            }
        }
        sb.append("setprop service.adb.tcp.port $port\n")
        sb.append("setprop persist.adb.tcp.port $port\n")
        sb.append("setprop ctl.restart adbd 2>/dev/null || (stop adbd; start adbd) 2>/dev/null\n")
        return sb.toString()
    }

    private fun runShell(script: String, useSu: Boolean): Pair<Int, String> {
        return try {
            val cmd = if (useSu) {
                val suBin = SshForegroundService.findSuBinary() ?: "su"
                listOf(suBin, "-c", script)
            } else {
                listOf("/system/bin/sh", "-c", script)
            }
            val proc = ProcessBuilder(cmd)
                .redirectErrorStream(true)
                .start()
            val output = BufferedReader(InputStreamReader(proc.inputStream)).use { it.readText() }
            val rc = proc.waitFor()
            rc to output
        } catch (e: Exception) {
            -1 to (e.message ?: "error")
        }
    }
}
