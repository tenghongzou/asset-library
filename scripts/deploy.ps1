# 建置桌面版並安裝到 %LOCALAPPDATA%\asset-library\bin，設定登入時自動啟動。
#   .\scripts\deploy.ps1             建置、測試、安裝、啟動
#   .\scripts\deploy.ps1 -Rollback   退回前一版（程式與資料庫）
#   .\scripts\deploy.ps1 -Uninstall  停止並取消自動啟動（保留資料）
param([switch]$Rollback, [switch]$Uninstall)
$ErrorActionPreference = 'Stop'

$repo = Split-Path $PSScriptRoot
$data = Join-Path $env:LOCALAPPDATA 'asset-library'
$bin = Join-Path $data 'bin'
$exe = Join-Path $bin 'asset-library-desktop.exe'
$prev = "$exe.prev"
$snapshot = Join-Path $data 'backups\before-update'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$url = 'http://127.0.0.1:8097'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) '素材庫.lnk'
# 桌面版推出前的背景程式，更新時由桌面版取代
$legacy = Join-Path $bin 'asset-library-bg.exe'

function Stop-Library {
    Get-Process asset-library-desktop, asset-library-bg -ErrorAction SilentlyContinue | Where-Object Path -in $exe, $legacy | ForEach-Object {
        Stop-Process -Id $_.Id -Force
        $_.WaitForExit(10000) | Out-Null
    }
}
function Start-Library {
    # 透過 WMI 啟動，關閉目前的終端機時不會一起被結束
    $r = Invoke-CimMethod Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$exe`""; CurrentDirectory = $bin }
    if ($r.ReturnValue -ne 0) { throw "無法啟動（代碼 $($r.ReturnValue)）" }
    foreach ($i in 1..40) {
        Start-Sleep -Milliseconds 500
        try { return Invoke-RestMethod "$url/api/health" -TimeoutSec 3 } catch { }
    }
    throw "啟動後沒有回應，請看 $data\logs"
}
function Restore-Previous {
    Stop-Library
    if (-not (Test-Path $prev)) { throw '沒有前一版可以退回' }
    Copy-Item $prev $exe -Force
    if (Test-Path "$snapshot\library.db") {
        Remove-Item "$data\library.db*" -Force
        Copy-Item "$snapshot\library.db*" $data
    }
}
function Invoke-Checked([string]$name, [scriptblock]$block) {
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$name 失敗" }
}

if ($Uninstall) {
    Stop-Library
    Remove-ItemProperty $runKey -Name AssetLibrary -ErrorAction SilentlyContinue
    Remove-Item $shortcut -ErrorAction SilentlyContinue
    "已停止並取消自動啟動。資料仍在 $data"
    return
}
if ($Rollback) {
    Restore-Previous
    "已退回前一版：$((Start-Library).version)"
    return
}

Push-Location $repo
try {
    Push-Location web
    try {
        if (-not (Test-Path node_modules)) { Invoke-Checked 'npm ci' { npm ci --no-audit --no-fund } }
        Invoke-Checked '前端型別檢查' { npm run check }
        Invoke-Checked '前端建置' { npm run build }
    } finally { Pop-Location }
    New-Item web\dist\.gitkeep -ItemType File -Force | Out-Null
    Invoke-Checked '測試' { cargo test --quiet }
    Invoke-Checked '建置' { cargo build --release --workspace }
} finally { Pop-Location }

New-Item $bin -ItemType Directory -Force | Out-Null
$update = Test-Path $exe
Stop-Library
if ($update) {
    Copy-Item $exe $prev -Force
    if (Test-Path "$data\library.db") {
        New-Item $snapshot -ItemType Directory -Force | Out-Null
        Remove-Item "$snapshot\library.db*" -Force
        Copy-Item "$data\library.db*" $snapshot
    }
}
Copy-Item "$repo\target\release\asset-library-desktop.exe" $exe -Force
try {
    $h = Start-Library
} catch {
    if ($update) {
        Restore-Previous
        Start-Library | Out-Null
        throw "新版啟動失敗，已退回前一版：$_"
    }
    if (Test-Path $legacy) { Start-Process $legacy }
    throw
}
Set-ItemProperty $runKey -Name AssetLibrary -Value "`"$exe`" --hidden"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $exe
$link.WorkingDirectory = $bin
$link.Save()
Remove-Item $legacy, "$legacy.prev" -ErrorAction SilentlyContinue
"已啟動 $($h.version)：$url"
