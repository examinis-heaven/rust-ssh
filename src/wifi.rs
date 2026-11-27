use qrcode::render::unicode;
use qrcode::{EcLevel, QrCode};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiAuth {
    Wpa,
    Wep,
    NoPass,
}

impl WifiAuth {
    fn qr_type(self) -> &'static str {
        match self {
            WifiAuth::Wpa => "WPA",
            WifiAuth::Wep => "WEP",
            WifiAuth::NoPass => "nopass",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WifiInfo {
    pub ssid: String,
    pub password: Option<String>,
    pub auth: WifiAuth,
}

impl WifiInfo {
    pub fn to_qr_payload(&self) -> String {
        let ssid = escape_wifi_field(&self.ssid);
        match (&self.password, self.auth) {
            (Some(pass), auth) if !pass.is_empty() && auth != WifiAuth::NoPass => {
                format!("WIFI:T:{};S:{};P:{};;", auth.qr_type(), ssid, escape_wifi_field(pass))
            }
            _ => format!("WIFI:T:nopass;S:{};;", ssid),
        }
    }
}

fn escape_wifi_field(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Prints the active Wi-Fi SSID, password (if available), and a scannable terminal QR code.
pub fn print_wifi_banner(show_qr: bool) {
    match detect_current_wifi() {
        Some(info) => {
            println!("========================================================");
            println!("  Wi-Fi Aktif Saat Ini");
            println!("========================================================");
            println!("  SSID     : {}", info.ssid);
            match (&info.password, info.auth) {
                (Some(pass), _) if !pass.is_empty() => {
                    println!("  Password : {pass}");
                }
                (_, WifiAuth::NoPass) => {
                    println!("  Password : (tanpa password / Open Wi-Fi)");
                }
                _ => {
                    println!("  Password : (tidak tersedia / dilindungi sistem)");
                }
            }

            if show_qr {
                let can_build_qr = info.auth == WifiAuth::NoPass
                    || info.password.as_deref().is_some_and(|p| !p.is_empty());
                if can_build_qr {
                    let payload = info.to_qr_payload();
                    if let Ok(code) = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::L) {
                        let rendered = code
                            .render::<unicode::Dense1x2>()
                            .dark_color(unicode::Dense1x2::Light)
                            .light_color(unicode::Dense1x2::Dark)
                            .quiet_zone(true)
                            .build();
                        println!();
                        println!("  Scan QR Code ini untuk langsung terhubung ke Wi-Fi:");
                        for line in rendered.lines() {
                            println!("  {line}");
                        }
                    }
                }
            }
            println!("========================================================");
            println!();
        }
        None => {
            println!("  Wi-Fi    : (tidak terhubung Wi-Fi / menggunakan LAN)");
        }
    }
}

#[cfg(windows)]
pub fn detect_current_wifi() -> Option<WifiInfo> {
    use std::process::Command;

    let out = Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut connected = false;
    let mut ssid: Option<String> = None;
    let mut profile: Option<String> = None;
    let mut auth = WifiAuth::Wpa;

    for line in text.lines() {
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = raw_val.trim();

        if key == "state" || key == "status" {
            let lower = val.to_ascii_lowercase();
            if lower == "connected" || lower == "terhubung" {
                connected = true;
            }
        } else if key == "ssid" && !val.is_empty() {
            ssid = Some(val.to_string());
        } else if (key == "profile" || key == "profil") && !val.is_empty() {
            profile = Some(val.to_string());
        } else if key == "authentication" || key == "autentikasi" {
            let lower = val.to_ascii_lowercase();
            if lower.contains("open") || lower.contains("terbuka") {
                auth = WifiAuth::NoPass;
            } else if lower.contains("wep") {
                auth = WifiAuth::Wep;
            } else {
                auth = WifiAuth::Wpa;
            }
        }
    }

    if !connected {
        return None;
    }
    let ssid = ssid?;
    let profile_name = profile.unwrap_or_else(|| ssid.clone());

    let password = if auth == WifiAuth::NoPass {
        None
    } else {
        fetch_windows_wifi_password(&profile_name)
    };

    Some(WifiInfo {
        ssid,
        password,
        auth,
    })
}

#[cfg(windows)]
fn fetch_windows_wifi_password(profile_name: &str) -> Option<String> {
    use std::process::Command;

    let arg_name = format!("name={profile_name}");
    let out = Command::new("netsh")
        .args(["wlan", "show", "profile", &arg_name, "key=clear"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        if key == "key content" || key == "konten kunci" {
            let val = raw_val.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn detect_current_wifi() -> Option<WifiInfo> {
    use std::process::Command;

    // Try NetworkManager (`nmcli`) first
    if let Ok(out) = Command::new("nmcli")
        .args(["-t", "-f", "active,ssid,security", "dev", "wifi"])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("yes:") {
                let mut parts = rest.rsplitn(2, ':');
                let sec = parts.next().unwrap_or("");
                let ssid = parts.next().unwrap_or(rest).trim();
                if ssid.is_empty() {
                    continue;
                }
                let auth = if sec.is_empty() || sec == "--" {
                    WifiAuth::NoPass
                } else if sec.to_ascii_uppercase().contains("WEP") {
                    WifiAuth::Wep
                } else {
                    WifiAuth::Wpa
                };
                let password = if auth == WifiAuth::NoPass {
                    None
                } else {
                    Command::new("nmcli")
                        .args(["-s", "-g", "802-11-wireless-security.psk", "connection", "show", ssid])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .filter(|s| !s.is_empty())
                };
                return Some(WifiInfo {
                    ssid: ssid.to_string(),
                    password,
                    auth,
                });
            }
        }
    }

    // Fallback: `iwgetid -r`
    if let Ok(out) = Command::new("iwgetid").arg("-r").output()
        && out.status.success()
    {
        let ssid = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !ssid.is_empty() {
            return Some(WifiInfo {
                ssid,
                password: None,
                auth: WifiAuth::Wpa,
            });
        }
    }

    None
}

#[cfg(target_os = "macos")]
pub fn detect_current_wifi() -> Option<WifiInfo> {
    use std::process::Command;

    for iface in ["en0", "en1"] {
        if let Ok(out) = Command::new("networksetup")
            .args(["-getairportnetwork", iface])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some((_, ssid)) = text.split_once(':') {
                let ssid = ssid.trim();
                if !ssid.is_empty() && !ssid.contains("not associated") {
                    return Some(WifiInfo {
                        ssid: ssid.to_string(),
                        password: None,
                        auth: WifiAuth::Wpa,
                    });
                }
            }
        }
    }
    None
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn detect_current_wifi() -> Option<WifiInfo> {
    None
}
