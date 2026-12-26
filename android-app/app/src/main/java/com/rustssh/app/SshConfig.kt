package com.rustssh.app

import android.content.Context

data class SshConfig(
    val port: Int = 2222,
    val user: String = "admin",
    val pass: String = "rahasia123",
    val autoStart: Boolean = false,
    val keepAwake: Boolean = true,
    val useRoot: Boolean = false,
    val adbWireless: Boolean = true,
    val adbPort: Int = 5555
) {
    companion object {
        private const val PREF_NAME = "rust_ssh_prefs"

        fun load(context: Context): SshConfig {
            val prefs = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
            return SshConfig(
                port = prefs.getInt("port", 2222).coerceIn(1025, 65535),
                user = prefs.getString("user", "admin").orEmpty().ifBlank { "admin" },
                pass = prefs.getString("pass", "rahasia123").orEmpty(),
                autoStart = prefs.getBoolean("auto_start", false),
                keepAwake = prefs.getBoolean("keep_awake", true),
                useRoot = prefs.getBoolean("use_root", false),
                adbWireless = prefs.getBoolean("adb_wireless", true),
                adbPort = prefs.getInt("adb_port", 5555).coerceIn(1025, 65535)
            )
        }

        fun save(context: Context, cfg: SshConfig) {
            context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE).edit()
                .putInt("port", cfg.port.coerceIn(1025, 65535))
                .putString("user", cfg.user.ifBlank { "admin" })
                .putString("pass", cfg.pass)
                .putBoolean("auto_start", cfg.autoStart)
                .putBoolean("keep_awake", cfg.keepAwake)
                .putBoolean("use_root", cfg.useRoot)
                .putBoolean("adb_wireless", cfg.adbWireless)
                .putInt("adb_port", cfg.adbPort.coerceIn(1025, 65535))
                .apply()
        }
    }
}
