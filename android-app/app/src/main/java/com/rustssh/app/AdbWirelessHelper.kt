package com.rustssh.app

import java.io.BufferedReader
import java.io.InputStreamReader

object AdbWirelessHelper {

    data class AdbResult(
        val success: Boolean,
        val activePort: Int,
        val message: String
    )

    fun getCurrentPort(): Int {
        val out = runShell("getprop service.adb.tcp.port", useSu = false).second.trim()
        return out.toIntOrNull() ?: 0
    }

    fun enable(port: Int, preferRoot: Boolean): AdbResult {
        val safePort = port.coerceIn(1025, 65535)
        val script = """
            setprop service.adb.tcp.port $safePort
            setprop persist.adb.tcp.port $safePort
            setprop ctl.restart adbd
        """.trimIndent()

        // Try direct first (works on userdebug / SELinux Permissive TV boxes like Amlogic p291)
        // or via su first if user enabled Root mode and su is available.
        val hasSu = SshForegroundService.findSuBinary() != null
        val firstUseSu = preferRoot && hasSu
        val (_, out1) = runShell(script, useSu = firstUseSu)
        Thread.sleep(300)
        var current = getCurrentPort()

        if (current != safePort && hasSu && !firstUseSu) {
            runShell(script, useSu = true)
            Thread.sleep(300)
            current = getCurrentPort()
        }

        return if (current == safePort) {
            AdbResult(
                success = true,
                activePort = current,
                message = "ADB Wireless aktif di port $current (service.adb.tcp.port=$current)"
            )
        } else {
            val detail = out1.trim().ifBlank { "dibatasi SELinux Enforcing / non-root" }
            AdbResult(
                success = false,
                activePort = current,
                message = "Gagal set ADB port $safePort ($detail)"
            )
        }
    }

    fun disable(preferRoot: Boolean): AdbResult {
        val script = """
            setprop service.adb.tcp.port 0
            setprop persist.adb.tcp.port 0
            setprop ctl.restart adbd
        """.trimIndent()

        val hasSu = SshForegroundService.findSuBinary() != null
        val firstUseSu = preferRoot && hasSu
        val (_, out1) = runShell(script, useSu = firstUseSu)
        Thread.sleep(300)
        var current = getCurrentPort()

        if (current > 0 && hasSu && !firstUseSu) {
            runShell(script, useSu = true)
            Thread.sleep(300)
            current = getCurrentPort()
        }

        return if (current <= 0) {
            AdbResult(
                success = true,
                activePort = 0,
                message = "ADB Wireless dimatikan (adbd kembali ke mode USB)"
            )
        } else {
            val detail = out1.trim().ifBlank { "dibatasi SELinux / non-root" }
            AdbResult(
                success = false,
                activePort = current,
                message = "Gagal mematikan ADB Wireless ($detail)"
            )
        }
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
