# BMI Cloud Dekstop (Windows Virtual Drive)

Aplikasi desktop ringan (Tauri v2 + Rust + WinFsp + rclone VFS) untuk me-mount **BMI Cloud** (`https://cloud.bmigroup.co.id`) sebagai drive virtual (`B:\`) di Windows dengan cache lokal tersembunyi, auto-reconnect, dan pemantauan proses sinkronisasi real-time.

## Prasyarat
1. **WinFsp** (driver virtual filesystem Windows):
   ```powershell
   winget install WinFsp.WinFsp
   ```
2. **rclone.exe** (diunduh otomatis oleh skrip helper):
   ```powershell
   .\scripts\prepare-deps.ps1
   ```
3. **Node.js** dan **Rust (`cargo`)** untuk build lokal.

## Menjalankan & Build Installer `.exe`
```powershell
npm.cmd install
npm.cmd run dev      # jalankan mode development
npm.cmd run build    # hasilkan installer NSIS (.exe) di src-tauri/target/release/bundle/nsis/
```

## Menjalankan Unit Test (Rust)
```powershell
cd src-tauri
cargo test
```
