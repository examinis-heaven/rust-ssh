$ErrorActionPreference = "Continue"

Write-Host "Building rust-sshd (native Windows release)..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE -ne 0) { exit 1 }

$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "windows-arm64" } else { "windows-amd64" }
$destDir = Join-Path $PSScriptRoot "bin\$arch"
New-Item -ItemType Directory -Force -Path $destDir | Out-Null
Copy-Item (Join-Path $PSScriptRoot "target\release\rust-sshd.exe") (Join-Path $destDir "rust-sshd.exe") -Force
Write-Host "[OK] Binary copied to bin\$arch\rust-sshd.exe" -ForegroundColor Green

# Auto-locate zig (system PATH or Python ziglang package)
if (-not (Get-Command zig -ErrorAction SilentlyContinue)) {
    if (Get-Command python -ErrorAction SilentlyContinue) {
        $zigDir = python -c "import ziglang, os; print(os.path.dirname(ziglang.__file__))" 2>$null
        if ($zigDir -and (Test-Path (Join-Path $zigDir "zig.exe"))) {
            $env:PATH = "$zigDir;$env:PATH"
        }
    }
}

if ((Get-Command cargo-zigbuild -ErrorAction SilentlyContinue) -and (Get-Command zig -ErrorAction SilentlyContinue)) {
    # Use a space-free cache dir for cargo-zigbuild wrappers and remove WinLibs from PATH for host build scripts
    $env:CARGO_ZIGBUILD_CACHE_DIR = Join-Path $PSScriptRoot "target\zigbuild-cache"
    $env:PATH = (($env:PATH -split ';' | Where-Object { $_ -notmatch 'WinLibs' }) -join ';')

    $targets = @(
        @{ Triple = "x86_64-unknown-linux-musl";      OutDir = "linux-amd64";   Bin = "rust-sshd" },
        @{ Triple = "aarch64-unknown-linux-musl";     OutDir = "linux-arm64";   Bin = "rust-sshd" },
        @{ Triple = "armv7-unknown-linux-musleabihf"; OutDir = "linux-armv7";   Bin = "rust-sshd" },
        @{ Triple = "arm-unknown-linux-musleabi";     OutDir = "linux-arm";     Bin = "rust-sshd" },
        @{ Triple = "i686-unknown-linux-musl";        OutDir = "linux-386";     Bin = "rust-sshd" },
        @{ Triple = "riscv64gc-unknown-linux-musl";   OutDir = "linux-riscv64"; Bin = "rust-sshd" },
        @{ Triple = "x86_64-apple-darwin";            OutDir = "macos-amd64";   Bin = "rust-sshd" },
        @{ Triple = "aarch64-apple-darwin";           OutDir = "macos-arm64";   Bin = "rust-sshd" },
        @{ Triple = "aarch64-pc-windows-gnullvm";     OutDir = "windows-arm64"; Bin = "rust-sshd.exe" },
        @{ Triple = "i686-pc-windows-gnu";            OutDir = "windows-386";   Bin = "rust-sshd.exe" },
        @{ Triple = "x86_64-unknown-freebsd";         OutDir = "freebsd-amd64"; Bin = "rust-sshd" }
    )

    $succeeded = @($arch)
    $failed = @()

    $ErrorActionPreference = "Continue"
    foreach ($t in $targets) {
        Write-Host "`n=== Cross-compiling $($t.Triple) -> bin\$($t.OutDir)\$($t.Bin) ===" -ForegroundColor Cyan
        & rustup target add $t.Triple 2>&1 | Out-Null
        & cargo zigbuild --release --target $t.Triple
        if ($LASTEXITCODE -eq 0) {
            $d = Join-Path $PSScriptRoot "bin\$($t.OutDir)"
            New-Item -ItemType Directory -Force -Path $d | Out-Null
            Copy-Item (Join-Path $PSScriptRoot "target\$($t.Triple)\release\$($t.Bin)") (Join-Path $d $t.Bin) -Force
            Write-Host "[OK] bin\$($t.OutDir)\$($t.Bin)" -ForegroundColor Green
            $succeeded += $t.OutDir
        } else {
            Write-Host "[WARN] Failed to cross-compile $($t.Triple)" -ForegroundColor Yellow
            $failed += $t.Triple
        }
    }

    Write-Host "`n=== BUILD SUMMARY ===" -ForegroundColor Cyan
    Write-Host "Succeeded ($($succeeded.Count)): $($succeeded -join ', ')" -ForegroundColor Green
    if ($failed.Count -gt 0) {
        Write-Host "Failed ($($failed.Count)): $($failed -join ', ')" -ForegroundColor Yellow
    }
} else {
    Write-Host "Tip: Install 'pip install ziglang' + 'cargo install cargo-zigbuild' (or push to GitHub Actions) to build all 12 platform binaries automatically." -ForegroundColor Yellow
}

# Always sync latest ready-to-use portable bundle into ssh-realese/
Write-Host "`n=== Syncing portable bundle to ssh-realese/ ===" -ForegroundColor Cyan
Get-Process -Name rust-sshd -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*ssh-realese*" } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 200
$releaseDir = Join-Path $PSScriptRoot "ssh-realese"
New-Item -ItemType Directory -Force -Path $releaseDir | Out-Null
Copy-Item -Recurse -Force (Join-Path $PSScriptRoot "bin") $releaseDir
foreach ($f in @("config.env", "setup-1click.cmd", "setup-macos.command", "start-windows.bat", "start-unix.sh", "install-service.cmd", "uninstall-service.cmd", "update.cmd", "README.md", "LICENSE-MIT", "LICENSE-APACHE")) {
    $srcFile = Join-Path $PSScriptRoot $f
    if (Test-Path $srcFile) {
        Copy-Item -Force $srcFile (Join-Path $releaseDir $f)
    }
}
Write-Host "[OK] ssh-realese/ updated with all latest binaries and launchers." -ForegroundColor Green
