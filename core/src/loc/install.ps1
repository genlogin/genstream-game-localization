# Bộ cài Việt hoá tạo bởi Genstream Studio. Chỉ chép file vào thư mục game, có sao lưu file gốc.
param([switch]$Uninstall)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$m = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $here 'manifest.json') | ConvertFrom-Json

function Test-Game($dir) {
    return ($dir -and (Test-Path -LiteralPath (Join-Path $dir $m.marker)))
}

function Find-Game {
    $steam = @()
    foreach ($key in 'HKCU:\Software\Valve\Steam', 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam', 'HKLM:\SOFTWARE\Valve\Steam') {
        try {
            $p = Get-ItemProperty -Path $key -ErrorAction Stop
            if ($p.SteamPath) { $steam += $p.SteamPath }
            if ($p.InstallPath) { $steam += $p.InstallPath }
        } catch {}
    }
    $libs = @()
    foreach ($s in $steam) {
        $libs += $s
        $vdf = Join-Path $s 'steamapps\libraryfolders.vdf'
        if (Test-Path -LiteralPath $vdf) {
            foreach ($line in Get-Content -LiteralPath $vdf) {
                if ($line -match '"path"\s+"(.+)"') { $libs += $Matches[1].Replace('\\', '\') }
            }
        }
    }
    foreach ($l in ($libs | Select-Object -Unique)) {
        $dir = Join-Path $l (Join-Path 'steamapps\common' $m.folder)
        if (Test-Game $dir) { return $dir }
    }
    Write-Host "Không tự tìm thấy game. Hãy chọn thư mục cài $($m.name) trong cửa sổ vừa mở."
    Add-Type -AssemblyName System.Windows.Forms
    while ($true) {
        $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
        $dlg.Description = "Chọn thư mục cài game $($m.name)"
        if ($dlg.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) { return $null }
        if (Test-Game $dlg.SelectedPath) { return $dlg.SelectedPath }
        Write-Host "Thư mục này không phải game $($m.name) (thiếu $($m.marker)). Chọn lại."
    }
}

function Read-Backup($file) {
    if (Test-Path -LiteralPath $file) {
        $b = Get-Content -Raw -Encoding UTF8 -LiteralPath $file | ConvertFrom-Json
        return @($b.files)
    }
    return @()
}

try {
    Write-Host "Việt hoá $($m.name)"
    $game = Find-Game
    if (-not $game) { Write-Host 'Đã huỷ.'; exit 1 }
    Write-Host "Thư mục game: $game"
    $backup = Join-Path $game '_gentrans_backup'
    $bfile = Join-Path $backup 'manifest.json'
    $entries = @(Read-Backup $bfile)

    if ($Uninstall) {
        if ($entries.Count -eq 0) { Write-Host 'Game này chưa cài bản Việt hoá.'; exit 0 }
        foreach ($e in $entries) {
            $rel = $e.rel.Replace('/', '\')
            $dst = Join-Path $game $rel
            if ($e.existed) {
                Copy-Item -LiteralPath (Join-Path $backup $rel) -Destination $dst -Force
            } else {
                if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force }
                if ($rel.EndsWith('.rpy') -and (Test-Path -LiteralPath ($dst + 'c'))) { Remove-Item -LiteralPath ($dst + 'c') -Force }
            }
        }
        Remove-Item -LiteralPath $backup -Recurse -Force
        Write-Host 'Đã gỡ bản Việt hoá, game trở về như cũ.'
        exit 0
    }

    New-Item -ItemType Directory -Force -Path $backup | Out-Null
    $list = New-Object System.Collections.ArrayList
    foreach ($e in $entries) { [void]$list.Add(@{ rel = $e.rel; existed = [bool]$e.existed }) }
    $n = 0
    foreach ($f in $m.files) {
        $rel = $f.Replace('/', '\')
        $src = Join-Path (Join-Path $here 'files') $rel
        $dst = Join-Path $game $rel
        if (-not ($list | Where-Object { $_.rel -eq $f })) {
            $existed = Test-Path -LiteralPath $dst
            if ($existed) {
                $keep = Join-Path $backup $rel
                New-Item -ItemType Directory -Force -Path (Split-Path -Parent $keep) | Out-Null
                Copy-Item -LiteralPath $dst -Destination $keep -Force
            }
            [void]$list.Add(@{ rel = $f; existed = [bool]$existed })
            (@{ name = $m.name; files = @($list) } | ConvertTo-Json -Depth 4) | Set-Content -LiteralPath $bfile -Encoding UTF8
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null
        Copy-Item -LiteralPath $src -Destination $dst -Force
        $n++
    }
    Write-Host "Xong: đã cài $n file. Mở game để chơi bản tiếng Việt."
    Write-Host 'Muốn gỡ: chạy file Go-Viet-hoa.bat trong bộ cài này.'
} catch {
    Write-Host "Lỗi: $($_.Exception.Message)"
    exit 1
}
