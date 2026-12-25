param([ValidateSet("install", "restore")] [string] $Action)
$ErrorActionPreference = "Stop"
$patch = $PSScriptRoot
$folder = (Get-Content -LiteralPath "$patch\folder.txt" -Encoding UTF8 -TotalCount 1).Trim()
$remembered = "$patch\game.txt"
$backup = "$patch\backup"
$manifest = "$patch\files.tsv"
$installed = "$patch\installed.tsv"

function Get-Sha256($path) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return "" }
    (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLower()
}

function Find-Data {
    $next = Join-Path (Split-Path $patch) $folder
    if (Test-Path -LiteralPath $next -PathType Container) { return $next }
    $saved = if (Test-Path -LiteralPath $remembered) { "$(Get-Content -LiteralPath $remembered -Encoding UTF8 -TotalCount 1)".Trim() }
    if ($saved -and (Test-Path -LiteralPath $saved -PathType Container)) { return $saved }
    Write-Host "Cannot find the game folder next to this file."
    Write-Host "Drag the game folder, the one that has $folder inside, into this window, then press Enter."
    $answer = (Read-Host "Game folder").Trim().Trim('"')
    foreach ($candidate in @((Join-Path $answer $folder), $answer)) {
        if ((Split-Path $candidate -Leaf) -eq $folder -and (Test-Path -LiteralPath $candidate -PathType Container)) {
            return $candidate
        }
    }
    throw "There is no $folder in $answer. Choose the folder of the game this patch is for."
}

function Read-Files($list, $data) {
    Get-Content -LiteralPath $list -Encoding UTF8 | Where-Object { $_ } | ForEach-Object {
        $original, $patched, $delta, $file = $_ -split "`t", 4
        $game = Join-Path $data $file
        $name = [System.IO.Path]::GetFileNameWithoutExtension($delta)
        [pscustomobject]@{
            Line = $_; Path = $file; Original = $original; Patched = $patched; Game = $game
            Delta = Join-Path $patch $delta; Backup = Join-Path $backup $name; Partial = "$game.ufk-partial"
            Current = Get-Sha256 $game
        }
    }
}

function Write-Checked($f, $hash, [scriptblock] $write) {
    & $write $f.Partial
    if ((Get-Sha256 $f.Partial) -ne $hash) {
        Remove-Item -LiteralPath $f.Partial -ErrorAction SilentlyContinue
        throw "Could not write $($f.Game)."
    }
    [System.IO.File]::Replace($f.Partial, $f.Game, [NullString]::Value)
}

function Test-Restorable($f) {
    $f.Current -eq $f.Patched -and (Get-Sha256 $f.Backup) -eq $f.Original
}

function Restore-Originals($files) {
    $files = @($files)
    [array]::Reverse($files)
    foreach ($f in $files) {
        Write-Checked $f $f.Original { param($out) Copy-Item -LiteralPath $f.Backup -Destination $out -Force }
        Write-Host "Restored $($f.Path)"
    }
}

function Remove-Backups($files) {
    foreach ($f in $files | Where-Object { Test-Path -LiteralPath $_.Backup }) { Remove-Item -LiteralPath $f.Backup -Force }
}

function Find-Replaced($data) {
    if (-not (Test-Path -LiteralPath $installed)) { return }
    $now = @(Get-Content -LiteralPath $manifest -Encoding UTF8)
    Read-Files $installed $data | Where-Object { $now -cnotcontains $_.Line -and (Test-Restorable $_) }
}

function Install-Fonts {
    $data = Find-Data
    $replaced = @(Find-Replaced $data)
    $originals = @($replaced | ForEach-Object { "$($_.Path)`t$($_.Original)" })
    $wrong = @(Read-Files $manifest $data | Where-Object {
        $_.Current -ne $_.Original -and $_.Current -ne $_.Patched -and $originals -cnotcontains "$($_.Path)`t$($_.Original)"
    })
    if ($wrong) {
        Write-Host "These game files are not the version this patch is for:"
        $wrong | ForEach-Object { Write-Host "  $($_.Path)" }
        throw "Nothing was changed. Ask the author of the patch which game version it is for."
    }
    Set-Content -LiteralPath $remembered -Value $data -Encoding UTF8
    New-Item -ItemType Directory -Force -Path $backup | Out-Null
    Restore-Originals $replaced
    Remove-Backups $replaced
    Copy-Item -LiteralPath $manifest -Destination $installed -Force
    $files = @(Read-Files $manifest $data)
    foreach ($f in $files | Where-Object { $_.Current -eq $_.Original }) {
        Copy-Item -LiteralPath $f.Game -Destination $f.Backup -Force
        Write-Checked $f $f.Patched {
            param($out)
            & "$patch\xdelta3decode.exe" -d -f -s $f.Game $f.Delta $out
        }
        Write-Host "Patched $($f.Path)"
    }
    $unsaved = @($files | Where-Object { $_.Current -eq $_.Patched -and (Get-Sha256 $_.Backup) -ne $_.Original })
    if ($unsaved) {
        Write-Host "These files were already patched, and ufk-patch has no copy of their originals:"
        $unsaved | ForEach-Object { Write-Host "  $($_.Path)" }
        Write-Host "Restore cannot put them back. To undo, let Steam or your game launcher check the game files."
    }
    Write-Host "Done. Start the game and check the text."
}

function Restore-Files {
    if (-not (Test-Path -LiteralPath $remembered)) { throw "The fonts are not installed, nothing to restore." }
    $data = Find-Data
    $list = if (Test-Path -LiteralPath $installed) { $installed } else { $manifest }
    $files = @(Read-Files $list $data)
    $changed = @($files | Where-Object { $_.Current -ne $_.Original -and -not (Test-Restorable $_) })
    if ($changed) {
        Write-Host "These game files were changed after the install, for example by a game update:"
        $changed | ForEach-Object { Write-Host "  $($_.Path)" }
        throw "Nothing was changed. Let Steam or your game launcher check the game files instead."
    }
    $patched = @($files | Where-Object { $_.Current -eq $_.Patched })
    if (-not $patched) {
        Write-Host "Nothing to restore: the files in $data are the original ones."
        return
    }
    Restore-Originals $patched
    Remove-Backups $files
    Remove-Item -LiteralPath $remembered
    Remove-Item -LiteralPath $installed -ErrorAction SilentlyContinue
    if (Get-ChildItem -LiteralPath $backup) {
        Write-Host "Done, but ufk-patch\backup still holds original files of an older patch. To undo that patch too, let Steam or your game launcher check the game files."
        return
    }
    Remove-Item -LiteralPath $backup
    Write-Host "Done. The game has its original files again."
}

try {
    if ($Action -eq "install") { Install-Fonts } else { Restore-Files }
} catch [System.UnauthorizedAccessException] {
    Write-Host "Windows does not let this script change the game files. Close the game and try again."
    Write-Host "If the game is in Program Files, right-click the .bat file and choose Run as administrator."
    exit 1
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
