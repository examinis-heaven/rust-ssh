package com.rustssh.app

import android.content.Context
import android.os.Build
import io.github.muntashirakon.adb.AbsAdbConnectionManager
import org.bouncycastle.asn1.x500.X500Name
import org.bouncycastle.cert.jcajce.JcaX509CertificateConverter
import org.bouncycastle.cert.jcajce.JcaX509v3CertificateBuilder
import org.bouncycastle.operator.jcajce.JcaContentSignerBuilder
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.cert.Certificate
import java.security.cert.CertificateFactory
import java.security.spec.PKCS8EncodedKeySpec
import java.util.Date

/**
 * Local Wireless ADB manager (Android 11-15+, zero PC, zero root).
 *
 * Uses a persistent RSA-2048 keypair + self-signed X.509 certificate stored in app filesDir.
 * Once the user pairs once via Wireless Debugging (6-digit pairing code + port),
 * future connections reuse the same certificate automatically without re-pairing
 * (survives app restarts and device reboots unless user revokes ADB authorizations).
 */
class LocalAdbManager private constructor(appContext: Context) : AbsAdbConnectionManager() {

    private val privateKey: PrivateKey
    private val certificate: Certificate

    init {
        api = Build.VERSION.SDK_INT
        val (key, cert) = loadOrCreateKeyPair(appContext)
        privateKey = key
        certificate = cert
    }

    override fun getPrivateKey(): PrivateKey = privateKey

    override fun getCertificate(): Certificate = certificate

    override fun getDeviceName(): String = "RustSSH-Android"

    companion object {
        private const val PREF_NAME = "rust_ssh_prefs"
        private const val KEY_PAIRED = "local_adb_paired"
        private const val KEY_FILE = "adb_key.pk8"
        private const val CERT_FILE = "adb_cert.der"

        @Volatile
        private var instance: LocalAdbManager? = null

        fun getInstance(context: Context): LocalAdbManager {
            return instance ?: synchronized(this) {
                instance ?: LocalAdbManager(context.applicationContext).also { instance = it }
            }
        }

        fun isSupported(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R

        fun isPaired(context: Context): Boolean {
            val prefs = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
            val keyExists = File(context.filesDir, KEY_FILE).exists() &&
                File(context.filesDir, CERT_FILE).exists()
            return keyExists && prefs.getBoolean(KEY_PAIRED, false)
        }

        private fun markPaired(context: Context, paired: Boolean) {
            context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
                .edit()
                .putBoolean(KEY_PAIRED, paired)
                .apply()
        }

        /**
         * One-time local pairing with Android 11+ Wireless Debugging (127.0.0.1:<pairingPort>).
         */
        @Synchronized
        fun pairLocal(context: Context, pairingPort: Int, pairingCode: String): Pair<Boolean, String> {
            if (!isSupported()) {
                return false to "Pairing Wireless Debugging lokal hanya tersedia di Android 11+ (API 30+)."
            }
            val cleanCode = pairingCode.trim()
            if (pairingPort !in 1025..65535) {
                return false to "Port pairing tidak valid (harus 1025-65535)."
            }
            if (cleanCode.length != 6 || cleanCode.any { !it.isDigit() }) {
                return false to "Kode pairing harus 6 digit angka."
            }
            return try {
                val mgr = getInstance(context)
                val ok = mgr.pair("127.0.0.1", pairingPort, cleanCode)
                if (ok) {
                    markPaired(context, true)
                    true to "Pairing berhasil & kunci disimpan permanen! Selanjutnya tidak perlu pairing ulang."
                } else {
                    false to "Pairing gagal. Pastikan Wireless Debugging aktif, port & kode 6 digit benar (jangan tutup dialog pairing sebelum klik tombol)."
                }
            } catch (e: Exception) {
                false to "Error pairing: ${e.message ?: e.javaClass.simpleName}"
            }
        }

        /**
         * Connects to local Wireless Debugging via mDNS (`_adb-tls-connect._tcp`) using the saved
         * RSA certificate and instructs `adbd` itself (`u:r:adbd:s0`) to switch to `tcpip:<targetPort>`.
         */
        @Synchronized
        fun enableTcpIpViaLocalAdb(
            context: Context,
            targetPort: Int,
            timeoutMs: Long = 5000L
        ): Pair<Boolean, String> {
            if (!isSupported()) {
                return false to "Auto-connect Wireless Debugging hanya tersedia di Android 11+."
            }
            val safePort = targetPort.coerceIn(1025, 65535)
            return try {
                val mgr = getInstance(context)
                val connected = try {
                    if (mgr.isConnected) true else mgr.autoConnect(context.applicationContext, timeoutMs)
                } catch (_: Exception) {
                    runCatching { mgr.disconnect() }
                    mgr.autoConnect(context.applicationContext, timeoutMs)
                }

                if (!connected) {
                    return false to "Tidak bisa auto-connect ke Wireless Debugging lokal. Pastikan Wireless Debugging ON (dan sudah pernah Pairing 1x)."
                }

                // If autoConnect succeeded, this key is definitely trusted/paired
                markPaired(context, true)

                val response = StringBuilder()
                mgr.openStream("tcpip:$safePort").use { stream ->
                    try {
                        BufferedReader(InputStreamReader(stream.openInputStream())).use { reader ->
                            val line = reader.readLine()
                            if (line != null) response.append(line.trim())
                        }
                    } catch (_: Exception) {
                        // adbd restarts immediately after acknowledging tcpip:<port>
                    }
                }
                runCatching { mgr.disconnect() }
                Thread.sleep(450)

                val activePort = AdbWirelessHelper.getCurrentPort()
                val respText = response.toString()
                if (activePort == safePort || respText.contains("restarting", ignoreCase = true)) {
                    true to "ADB TCP port $safePort aktif via Local Wireless ADB (tanpa root/PC)!"
                } else {
                    true to "Perintah tcpip:$safePort terkirim ke adbd (${respText.ifBlank { "restarting" }}). Coba: adb connect <IP>:$safePort"
                }
            } catch (e: Exception) {
                false to "Gagal konek Local ADB: ${e.message ?: e.javaClass.simpleName}"
            }
        }

        private fun loadOrCreateKeyPair(context: Context): Pair<PrivateKey, Certificate> {
            val keyFile = File(context.filesDir, KEY_FILE)
            val certFile = File(context.filesDir, CERT_FILE)

            if (keyFile.exists() && certFile.exists()) {
                try {
                    val keyBytes = keyFile.readBytes()
                    val kf = KeyFactory.getInstance("RSA")
                    val privKey = kf.generatePrivate(PKCS8EncodedKeySpec(keyBytes))
                    val cf = CertificateFactory.getInstance("X.509")
                    val cert = certFile.inputStream().use { cf.generateCertificate(it) }
                    return privKey to cert
                } catch (_: Exception) {
                    // Corrupted files; regenerate below
                }
            }

            val kpg = KeyPairGenerator.getInstance("RSA")
            kpg.initialize(2048, SecureRandom())
            val kp = kpg.generateKeyPair()

            val now = System.currentTimeMillis()
            val notBefore = Date(now - 86_400_000L) // -1 day clock skew safety
            val notAfter = Date(now + 25L * 365L * 86_400_000L) // +25 years
            val subject = X500Name("CN=RustSSH-Android, O=RustSSH, C=ID")
            val serial = BigInteger(64, SecureRandom())

            val builder = JcaX509v3CertificateBuilder(
                subject,
                serial,
                notBefore,
                notAfter,
                subject,
                kp.public
            )
            val signer = JcaContentSignerBuilder("SHA256withRSA").build(kp.private)
            val holder = builder.build(signer)
            val cert = JcaX509CertificateConverter().getCertificate(holder)

            keyFile.writeBytes(kp.private.encoded)
            certFile.writeBytes(cert.encoded)

            return kp.private to cert
        }
    }
}
