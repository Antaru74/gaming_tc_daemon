//! gaming_tc_daemon: otomatis terapkan traffic control saat game berjalan.
//! Polling ps -A untuk deteksi proses game, terapkan/hapus aturan tc.
//! Update module.prop agar status terlihat real-time di Magisk Manager.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CONF: &str = "/data/adb/gaming_tc.conf";
const STATUS: &str = "/data/adb/gaming_tc.status";
const LOG: &str = "/data/adb/gaming_tc.log";
const DEFAULT_MODDIR: &str = "/data/adb/modules/gaming_tc_daemon";

struct Config {
    enabled: bool,
    interface: String,
    packages: Vec<String>,
    subnets: Vec<String>,
    interval: u64,
}

impl Config {
    fn load() -> Self {
        let mut c = Config {
            enabled: true,
            interface: "wlan0".into(),
            packages: vec![
                "com.tencent.ig".into(),
                "com.riotgames.league.wildrift".into(),
                "com.levelinfinite.hokglobal".into(),
                "com.tongyi.intl".into(),
                "com.pubg.imobile".into(),
                "com.mobile.legends".into(),
            ],
            subnets: vec![
                "47.246.0.0/16".into(),
                "8.219.0.0/16".into(),
                "8.222.0.0/16".into(),
                "140.205.0.0/16".into(),
                "174.138.0.0/16".into(),
                "185.151.0.0/16".into(),
            ],
            interval: 3,
        };

        for line in fs::read_to_string(CONF).unwrap_or_default().lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "enabled" => c.enabled = v != "0",
                "interface" => c.interface = v.into(),
                "interval" => c.interval = v.parse().unwrap_or(3).clamp(1, 60),
                "packages" => {
                    c.packages = v
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                "subnets" => {
                    c.subnets = v
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
        c
    }
}

fn now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

fn log(msg: &str) {
    let line = format!("[{}] {}\n", now(), msg);
    let f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG)
        .ok();
    if let Some(mut f) = f {
        let _ = f.write_all(line.as_bytes());
    }
    eprintln!("{}", line.trim());
}

/// Tulis status ke file + update module.prop agar terlihat di Magisk Manager
fn report(moddir: &PathBuf, line: &str) {
    let _ = fs::write(STATUS, line);

    let prop_path = moddir.join("module.prop");
    if let Ok(old) = fs::read_to_string(&prop_path) {
        let new: String = old
            .lines()
            .map(|l| {
                if l.starts_with("description=") {
                    format!("description={}\n", line)
                } else {
                    format!("{}\n", l)
                }
            })
            .collect();
        if new != old {
            let _ = fs::write(&prop_path, new);
        }
    }
}

fn su(args: &str) -> std::io::Result<std::process::Output> {
    Command::new("su").arg("-c").arg(args).output()
}

fn apply_tc(iface: &str, subnets: &[String]) -> std::io::Result<()> {
    su(&format!("tc qdisc del dev {iface} root 2>/dev/null"))?;
    su(&format!("tc qdisc add dev {iface} root handle 1: htb default 30"))?;
    su(&format!(
        "tc class add dev {iface} parent 1: classid 1:10 htb rate 5mbit ceil 5mbit prio 0"
    ))?;
    su(&format!(
        "tc class add dev {iface} parent 1: classid 1:30 htb rate 1mbit ceil 5mbit prio 1"
    ))?;
    for s in subnets {
        su(&format!(
            "tc filter add dev {iface} protocol ip parent 1:0 prio 0 u32 match ip dst {s} flowid 1:10"
        ))?;
    }
    Ok(())
}

fn remove_tc(iface: &str) -> std::io::Result<()> {
    su(&format!("tc qdisc del dev {iface} root 2>/dev/null"))?;
    Ok(())
}

fn is_tc_applied(iface: &str) -> bool {
    su(&format!("tc qdisc show dev {iface}"))
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("htb 1: root"))
        .unwrap_or(false)
}

fn is_game_running(packages: &[String]) -> Option<String> {
    let out = su("ps -A").ok()?;
    let ps = String::from_utf8_lossy(&out.stdout);
    for pkg in packages {
        if ps.contains(pkg.as_str()) {
            return Some(pkg.clone());
        }
    }
    None
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    let moddir = PathBuf::from(DEFAULT_MODDIR);

    if arg == "reset" {
        let cfg = Config::load();
        let _ = remove_tc(&cfg.interface);
        report(&moddir, "Reset");
        println!("TC rules removed");
        return;
    }

    let mut cfg = Config::load();
    log("Daemon started");
    report(&moddir, "[Waiting] belum berjalan");

    // Hapus aturan lama jika ada
    let _ = remove_tc(&cfg.interface);

    let mut last_game: Option<String> = None;

    loop {
        // Reload config setiap loop — perubahan conf langsung berlaku tanpa restart
        cfg = Config::load();

        if !cfg.enabled {
            if is_tc_applied(&cfg.interface) {
                let _ = remove_tc(&cfg.interface);
                log("Disabled — TC removed");
                report(&moddir, "[Disabled] dimatikan");
            }
            last_game = None;
            sleep(Duration::from_secs(cfg.interval));
            continue;
        }

        let current = is_game_running(&cfg.packages);

        match (&current, &last_game) {
            (Some(game), None) => {
                log(&format!("Game detected: {}", game));
                if !is_tc_applied(&cfg.interface) {
                    match apply_tc(&cfg.interface, &cfg.subnets) {
                        Ok(_) => {
                            log("TC applied");
                            report(&moddir, &format!("[Active] {}", game));
                        }
                        Err(e) => {
                            log(&format!("TC apply failed: {}", e));
                            report(&moddir, &format!("[Error] {}", e));
                        }
                    }
                }
                last_game = current;
            }
            (None, Some(game)) => {
                log(&format!("Game closed: {}", game));
                if is_tc_applied(&cfg.interface) {
                    let _ = remove_tc(&cfg.interface);
                    log("TC removed");
                    report(&moddir, "[Inactive] tidak ada game");
                }
                last_game = None;
            }
            (Some(g1), Some(g2)) if g1 != g2 => {
                log(&format!("Game switch: {} -> {}", g2, g1));
                report(&moddir, &format!("[Active] {}", g1));
                last_game = current;
            }
            _ => {}
        }

        sleep(Duration::from_secs(cfg.interval));
    }
}
