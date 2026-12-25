# Gaming Traffic Control Daemon

Daemon otomatis untuk menerapkan traffic control (QoS) pada aplikasi gaming di Android. Terapkan aturan `tc HTB` saat game berjalan, hapus saat game ditutup.

## Cara Kerja

1. Polling `ps -A` setiap N detik untuk mendeteksi proses game.
2. Saat game terdeteksi → terapkan aturan `tc` (prioritas tinggi untuk subnet server game).
3. Saat game ditutup → hapus aturan `tc`, network kembali normal.
4. Konfigurasi dibaca ulang setiap polling — perubahan file `.conf` langsung berlaku tanpa restart daemon.

## Instalasi

Install module ZIP via Magisk / KernelSU / APatch. Reboot.

## Konfigurasi

Edit `/data/adb/gaming_tc.conf`:

```ini
# enabled: 1 = on, 0 = off
enabled=1

# interface: wlan0 (WiFi) atau rmnet_data0 (seluler)
interface=wlan0

# interval polling dalam detik (1-60)
interval=3

# package name game (dipisah koma)
packages=com.tencent.ig,com.riotgames.league.wildrift,com.levelinfinite.hokglobal,com.tongyi.intl

# subnet server game (dipisah koma)
subnets=47.246.0.0/16,8.219.0.0/16,8.222.0.0/16,140.205.0.0/16,174.138.0.0/16,185.151.0.0/16
```

## Command

```bash
# Reset aturan TC (hapus semua)
gaming_tc_daemon reset

# Cek status
cat /data/adb/gaming_tc.status

# Lihat log
cat /data/adb/gaming_tc.log
```

## Toggle via Magisk Action Button

Tekan tombol aksi di Magisk Manager untuk toggle enable/disable tanpa edit file conf.

## Build dari Source

```bash
rustup target add aarch64-linux-android
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ANDROID_NDK_LATEST_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android30-clang"
cargo build --release --target aarch64-linux-android
```

## Lisensi

MIT
