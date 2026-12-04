param(
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"

function Get-InstallDirectory {
    if ($env:FLYER_CHECK_INSTALL_DIR) {
        return [System.IO.Path]::GetFullPath($env:FLYER_CHECK_INSTALL_DIR)
    }
    return Join-Path $env:LOCALAPPDATA "Programs\OpenDataLoader Flyer Check"
}

function Assert-SafeDirectory([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path).TrimEnd('\')
    $root = [System.IO.Path]::GetPathRoot($full).TrimEnd('\')
    if (-not $full -or $full -eq $root -or $full.Length -lt 10) {
        throw "Unsafe installation directory: $Path"
    }
}

function New-Shortcut(
    [string]$Path,
    [string]$Target,
    [string]$Arguments,
    [string]$WorkingDirectory,
    [string]$Icon
) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($Path)
    $shortcut.TargetPath = $Target
    $shortcut.Arguments = $Arguments
    $shortcut.WorkingDirectory = $WorkingDirectory
    $shortcut.IconLocation = $Icon
    $shortcut.Save()
}

function Remove-DirectoryIfPresent([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
}

$payload = Join-Path $PSScriptRoot "payload.zip"
$uninstallScript = Join-Path $PSScriptRoot "uninstall-installer.ps1"
$uninstallLauncher = Join-Path $PSScriptRoot "uninstall-installer.cmd"
$versionFile = Join-Path $PSScriptRoot "version.txt"
$installDir = Get-InstallDirectory
Assert-SafeDirectory $installDir

foreach ($required in @($payload, $uninstallScript, $uninstallLauncher, $versionFile)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "Installer payload is incomplete: $required"
    }
}

$version = (Get-Content -LiteralPath $versionFile -Raw).Trim()
$parent = Split-Path -Parent $installDir
$leaf = Split-Path -Leaf $installDir
New-Item -ItemType Directory -Path $parent -Force | Out-Null
$stage = Join-Path $parent (".{0}.install-{1}" -f $leaf, [guid]::NewGuid().ToString("N"))
$backup = Join-Path $parent (".{0}.backup-{1}" -f $leaf, [guid]::NewGuid().ToString("N"))

Write-Host "Installing OpenDataLoader + Flyer Check $version..."
Write-Host "Destination: $installDir"

try {
    Expand-Archive -LiteralPath $payload -DestinationPath $stage -Force

    $requiredPayload = @(
        "app\flyer-check\flyer-check.exe",
        "runtime\java\bin\java.exe",
        "lib\opendataloader-pdf-cli.jar",
        "flyer-check.cmd",
        "check-environment.cmd",
        "README_VI.txt"
    )
    foreach ($relative in $requiredPayload) {
        if (-not (Test-Path -LiteralPath (Join-Path $stage $relative) -PathType Leaf)) {
            throw "The embedded client is incomplete: $relative"
        }
    }

    Copy-Item -LiteralPath $uninstallScript -Destination (Join-Path $stage "uninstall.ps1") -Force
    Copy-Item -LiteralPath $uninstallLauncher -Destination (Join-Path $stage "Uninstall.cmd") -Force
    Copy-Item -LiteralPath $versionFile -Destination (Join-Path $stage "version.txt") -Force

    if (Test-Path -LiteralPath $installDir) {
        Move-Item -LiteralPath $installDir -Destination $backup
    }
    Move-Item -LiteralPath $stage -Destination $installDir

    Write-Host "Checking bundled Java, OpenDataLoader and Flyer Check..."
    $check = Join-Path $installDir "check-environment.cmd"
    # Java writes its version to stderr even on success. With Stop as the global
    # preference, Windows PowerShell 5 turns that native stderr into a terminating
    # ErrorRecord before we can inspect the real process exit code.
    $savedErrorPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $checkOutput = & $env:ComSpec /d /c "`"$check`"" 2>&1
        $checkExit = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $savedErrorPreference
    }
    $checkOutput | ForEach-Object { Write-Host $_ }
    if ($checkExit -ne 0) {
        throw "Environment self-test failed with exit code $checkExit."
    }

    $skipShortcuts = $env:FLYER_CHECK_SKIP_SHORTCUTS -eq "1"
    if (-not $skipShortcuts) {
        $startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\OpenDataLoader Flyer Check"
        New-Item -ItemType Directory -Path $startMenu -Force | Out-Null

        $commandArgs = "/k `"`"{0}`" --help`"" -f (Join-Path $installDir "flyer-check.cmd")
        $icon = (Join-Path $installDir "app\flyer-check\flyer-check.exe") + ",0"
        $workingDir = [Environment]::GetFolderPath("MyDocuments")
        New-Shortcut `
            -Path (Join-Path $startMenu "Flyer Check.lnk") `
            -Target $env:ComSpec `
            -Arguments $commandArgs `
            -WorkingDirectory $workingDir `
            -Icon $icon
        New-Shortcut `
            -Path (Join-Path $startMenu "Huong dan su dung.lnk") `
            -Target "$env:SystemRoot\System32\notepad.exe" `
            -Arguments ("`"{0}`"" -f (Join-Path $installDir "README_VI.txt")) `
            -WorkingDirectory $installDir `
            -Icon "$env:SystemRoot\System32\notepad.exe,0"
        New-Shortcut `
            -Path (Join-Path $startMenu "Go cai dat.lnk") `
            -Target (Join-Path $installDir "Uninstall.cmd") `
            -Arguments "" `
            -WorkingDirectory $installDir `
            -Icon "$env:SystemRoot\System32\shell32.dll,131"

        $desktop = [Environment]::GetFolderPath("Desktop")
        if ($desktop) {
            New-Shortcut `
                -Path (Join-Path $desktop "Flyer Check.lnk") `
                -Target $env:ComSpec `
                -Arguments $commandArgs `
                -WorkingDirectory $workingDir `
                -Icon $icon
        }
    }

    $uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenDataLoaderFlyerCheck"
    New-Item -Path $uninstallKey -Force | Out-Null
    $estimatedSize = [int]((Get-ChildItem -LiteralPath $installDir -Recurse -File | Measure-Object Length -Sum).Sum / 1KB)
    New-ItemProperty -Path $uninstallKey -Name DisplayName -Value "OpenDataLoader + Flyer Check" -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayVersion -Value $version -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name Publisher -Value "dathavan" -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name InstallLocation -Value $installDir -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayIcon -Value (Join-Path $installDir "app\flyer-check\flyer-check.exe") -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name UninstallString -Value ("`"{0}`"" -f (Join-Path $installDir "Uninstall.cmd")) -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name EstimatedSize -Value $estimatedSize -PropertyType DWord -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name NoModify -Value 1 -PropertyType DWord -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name NoRepair -Value 1 -PropertyType DWord -Force | Out-Null

    Remove-DirectoryIfPresent $backup
    Write-Host "Installation completed successfully."

    if (-not $Quiet -and $env:FLYER_CHECK_SKIP_LAUNCH -ne "1") {
        Start-Process -FilePath "$env:SystemRoot\System32\notepad.exe" -ArgumentList (Join-Path $installDir "README_VI.txt")
        Add-Type -AssemblyName System.Windows.Forms
        [System.Windows.Forms.MessageBox]::Show(
            "Da cai dat va kiem tra thanh cong.`n`n$installDir",
            "OpenDataLoader + Flyer Check",
            [System.Windows.Forms.MessageBoxButtons]::OK,
            [System.Windows.Forms.MessageBoxIcon]::Information
        ) | Out-Null
    }
}
catch {
    $failure = $_
    Write-Error $failure

    if (Test-Path -LiteralPath $installDir) {
        Remove-DirectoryIfPresent $installDir
    }
    if (Test-Path -LiteralPath $backup) {
        Move-Item -LiteralPath $backup -Destination $installDir
    }
    Remove-DirectoryIfPresent $stage
    exit 1
}
finally {
    Remove-DirectoryIfPresent $stage
}

exit 0
