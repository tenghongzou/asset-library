# 產生可散布的壓縮檔：dist\asset-library-<版本>-windows-x64.zip 與 SHA256。
#   .\scripts\package.ps1
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content "$repo\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$name = "asset-library-$version-windows-x64"
$stage = "$repo\dist\$name"

function Invoke-Checked([string]$what, [scriptblock]$block) {
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$what 失敗" }
}

Push-Location $repo
try {
    Push-Location web
    try {
        Invoke-Checked 'npm ci' { npm ci --no-audit --no-fund }
        Invoke-Checked '前端建置' { npm run build }
    } finally { Pop-Location }
    New-Item web\dist\.gitkeep -ItemType File -Force | Out-Null

    # 錯誤訊息會記錄原始碼路徑，把使用者資料夾換掉，執行檔才不會帶著建置者的使用者名稱。
    # 使用獨立的 target，避免和平常的建置互相清掉快取
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$HOME=~"
    try {
        Invoke-Checked '建置' { cargo build --release --locked -p asset-library-desktop --target-dir target\package }
    } finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }

    $exe = "$repo\target\package\release\asset-library-desktop.exe"
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
    if ($text.IndexOf($HOME, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "執行檔仍含有使用者資料夾路徑 $HOME" }

    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    New-Item $stage -ItemType Directory -Force | Out-Null
    Copy-Item $exe, LICENSE $stage
    Copy-Item scripts\使用說明.txt $stage
    Invoke-Checked '彙整授權' { python scripts\licenses.py "$stage\THIRD-PARTY-LICENSES.txt" }
    Compress-Archive $stage "$stage.zip" -Force
    $hash = (Get-FileHash "$stage.zip" -Algorithm SHA256).Hash.ToLower()
    # 用 LF 結尾，sha256sum -c 才讀得到檔名
    "$hash  $name.zip`n" | Set-Content "$stage.zip.sha256" -Encoding ascii -NoNewline
    Get-Item "$stage.zip" | Select-Object Name, Length
    $hash
} finally { Pop-Location }
