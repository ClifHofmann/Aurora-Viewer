<# : Aurora Viewer with the local chat translation - batch part, the PowerShell script is below
@echo off
setlocal
title Aurora Viewer with translation
set "AURORA_SELF=%~f0"
set "AURORA_ARGS=%*"
set "PS=pwsh"
where pwsh >nul 2>nul || set "PS=powershell"
if "%PS%"=="powershell" set "PSModulePath="
%PS% -NoProfile -ExecutionPolicy Bypass -Command "try { & ([scriptblock]::Create([IO.File]::ReadAllText($env:AURORA_SELF))); exit 0 } catch { Write-Host $_ -ForegroundColor Red; exit 1 }"
set "AURORA_EXIT=%errorlevel%"
if not "%AURORA_EXIT%"=="0" pause
exit /b %AURORA_EXIT%
#>

# Builds Aurora Viewer with the local chat translation on Windows, or updates
# it. This file is all you need: it checks the tools, downloads the source
# into "aurora-translate" beside it, builds and starts the viewer. Run it
# again to update. The Linux one is aurora-translate.sh: change both together.
#
#   aurora-translate.bat             build or update, then start
#   aurora-translate.bat --check     only say which tools are missing
#   aurora-translate.bat --no-run    build without starting the viewer
$ErrorActionPreference = 'Continue'   # git, cargo and winget are judged by their exit code
$repo = 'https://github.com/ClifHofmann/Aurora-Viewer'
$branch = 'feat/local-translate'
$upstream = 'https://github.com/Aurora-Viewer/Aurora-Viewer'

function Show-Step([string]$Text) { Write-Host "`n== $Text" -ForegroundColor Cyan }
function Test-Tool([string]$Name) { [bool](Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue) }
# What an installer just added is only in the PATH of new windows.
function Update-SessionPath {
    $dirs = @("$([Environment]::GetEnvironmentVariable('Path', 'Machine'));$([Environment]::GetEnvironmentVariable('Path', 'User'))" -split ';') +
        (Join-Path $env:USERPROFILE '.cargo\bin') + (Join-Path $env:ProgramFiles 'Git\cmd') + (Join-Path $env:ProgramFiles 'CMake\bin')
    foreach ($dir in $dirs) {
        if ($dir -and (@($env:Path -split ';') -notcontains $dir) -and (Test-Path -LiteralPath $dir)) { $env:Path += ";$dir" }
    }
}
function Test-Msvc {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere)) { return $false }
    [bool](& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
}
function Get-Missing {
    Update-SessionPath
    if (-not (Test-Tool git)) { @{ Name = 'Git'; Id = 'Git.Git'; Extra = @() } }
    if (-not (Test-Msvc)) {
        @{ Name = 'Visual Studio C++ Build Tools (several GB)'; Id = 'Microsoft.VisualStudio.BuildTools'
            Extra = @('--override', '--passive --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended') }
    }
    if (-not (Test-Tool rustup)) { @{ Name = 'Rust (rustup)'; Id = 'Rustlang.Rustup'; Extra = @() } }
}

$check = $false; $run = $true
foreach ($arg in @("$env:AURORA_ARGS" -split '\s+' | Where-Object { $_ })) {
    switch ($arg) {
        '--check' { $check = $true }
        '--no-run' { $run = $false }
        default { throw "Unknown option: $arg (there are --check and --no-run)" }
    }
}
$src = Join-Path ([IO.Path]::GetDirectoryName($env:AURORA_SELF)) 'aurora-translate'

Show-Step 'Checking the tools'
$missing = @(Get-Missing)
Write-Host "Missing: $(if ($missing) { ($missing | ForEach-Object { $_.Name }) -join ', ' } else { 'none' })"
if ($check) { return }
if ($missing) {
    if (-not (Test-Tool winget)) { throw 'winget is missing too: install these tools by hand, then run this again.' }
    $answer = Read-Host 'Install them with winget? Yes also accepts their licences. [y/N]'
    if ($answer -notmatch '^[yY]') { throw 'Stopped: these tools are needed.' }
    foreach ($tool in $missing) {
        $extra = $tool.Extra
        & winget install --id $tool.Id --exact --source winget --accept-package-agreements --accept-source-agreements @extra
    }
    $missing = @(Get-Missing)
    if ($missing) { throw "Still missing: $(($missing | ForEach-Object { $_.Name }) -join ', '). Restart the PC or install them by hand, then run this again." }
}

if (Test-Path -LiteralPath (Join-Path $src '.git')) {
    Show-Step 'Updating the source'
    if (git -C $src status --porcelain --untracked-files=no) { throw "You changed files in $src. Save or undo your changes, then run this again." }
    git -C $src fetch origin "+refs/heads/${branch}:refs/remotes/origin/$branch"
} else {
    if (Test-Path -LiteralPath $src) { throw "$src exists and is not the source. Move it away, then run this again." }
    Show-Step 'Downloading the source'
    git clone -c core.longpaths=true --filter=blob:none --no-checkout --single-branch --branch $branch $repo $src
}
if ($LASTEXITCODE) { throw 'Downloading the source failed: the reason is above.' }
# (only for the version number that the viewer shows)
git -C $src fetch --quiet --filter=blob:none $upstream 'refs/tags/v*:refs/tags/v*'
if ($LASTEXITCODE) { Write-Host 'No version tags: the version number will be a simple one.' }
git -C $src checkout --quiet --detach "origin/$branch"
if ($LASTEXITCODE) { throw 'The source could not be brought up to date: the reason is above. Is the viewer still open?' }
git -C $src log -1 --format='Version of %cs: %s'

Show-Step 'Building (the first time takes long)'
$env:CARGO_TARGET_DIR = Join-Path $src 'target'
$exe = Join-Path $env:CARGO_TARGET_DIR 'release\aurora-viewer.exe'
Push-Location -LiteralPath $src
try { cargo build --release --locked -p aurora-viewer --features aurora-viewer/translate } finally { Pop-Location }
if ($LASTEXITCODE) { throw 'The build failed: the reason is above. If the viewer is open, close it and run this again.' }

Show-Step 'Done'
Write-Host "The viewer: $exe"
Write-Host 'The translation: Preferences > Chat > Translation > Download a model...'
if ($run) { Start-Process -FilePath $exe }
