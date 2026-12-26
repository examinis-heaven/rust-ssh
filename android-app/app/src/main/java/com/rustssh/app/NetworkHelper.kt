package com.rustssh.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.net.Inet4Address
import java.net.NetworkInterface

object NetworkHelper {
    data class InterfaceIp(val name: String, val label: String, val ip: String)

    fun getLocalIps(context: Context): List<InterfaceIp> {
        val result = mutableListOf<InterfaceIp>()
        val seen = mutableSetOf<String>()

        // Primary: ConnectivityManager (works reliably on Android 11-15 / SDK 30-35 where netlink is restricted)
        try {
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            if (cm != null) {
                @Suppress("DEPRECATION")
                val networks = cm.allNetworks.ifEmpty {
                    listOfNotNull(cm.activeNetwork).toTypedArray()
                }
                for (net in networks) {
                    val caps = cm.getNetworkCapabilities(net)
                    val lp = cm.getLinkProperties(net) ?: continue
                    val ifaceName = lp.interfaceName ?: "net"
                    val label = when {
                        caps?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true -> "VPN"
                        caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true -> "Wi-Fi"
                        caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true -> "LAN"
                        caps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true -> "Mobile"
                        ifaceName.startsWith("wlan") -> "Wi-Fi"
                        ifaceName.startsWith("eth") -> "LAN"
                        ifaceName.startsWith("tun") || ifaceName.startsWith("wg") -> "VPN"
                        else -> ifaceName
                    }
                    for (linkAddr in lp.linkAddresses) {
                        val addr = linkAddr.address
                        if (addr is Inet4Address && !addr.isLoopbackAddress) {
                            val ip = addr.hostAddress ?: continue
                            if (seen.add(ip)) {
                                result.add(InterfaceIp(ifaceName, label, ip))
                            }
                        }
                    }
                }
            }
        } catch (_: Exception) {
        }

        // Fallback: NetworkInterface enumeration (for older Android / custom ROMs)
        if (result.isEmpty()) {
            try {
                val ifaces = NetworkInterface.getNetworkInterfaces()
                if (ifaces != null) {
                    for (iface in ifaces) {
                        if (!iface.isUp || iface.isLoopback) continue
                        val name = iface.name.lowercase()
                        val label = when {
                            name.startsWith("wlan") || name.startsWith("swlan") -> "Wi-Fi"
                            name.startsWith("eth") || name.startsWith("en") -> "LAN"
                            name.startsWith("tun") || name.startsWith("wg") || name.contains("vpn") || name.contains("tailscale") -> "VPN"
                            else -> iface.name
                        }
                        for (addr in iface.inetAddresses) {
                            if (addr is Inet4Address && !addr.isLoopbackAddress) {
                                val ip = addr.hostAddress ?: continue
                                if (seen.add(ip)) {
                                    result.add(InterfaceIp(iface.name, label, ip))
                                }
                            }
                        }
                    }
                }
            } catch (_: Exception) {
            }
        }

        return result
    }
}
