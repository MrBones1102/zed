<#
.SYNOPSIS
    Builds and packages a lab release of Zed, and optionally publishes it on GitHub.

.DESCRIPTION
    Builds zed.exe and the zed CLI in release mode as the "preview" channel with
    auto-update disabled, so the build can run next to official Zed and never replaces
    itself with an official release. Packages them into
    target\lab-release\zed-<tag>-windows-x64.zip.

    With -Publish, creates the GitHub release <tag> on the fork and uploads the zip.
    Run from the repo root in a normal PowerShell window; the script sets up the Visual
    Studio build environment itself.

.EXAMPLE
    .\script\lab-release.ps1 -Tag lab-v1.32.0-1
    .\script\lab-release.ps1 -Tag lab-v1.32.0-1 -SkipBuild -Publish
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^lab-v\d+\.\d+\.\d+-\d+$')]
    [string]$Tag,
    [switch]$SkipBuild,
    [switch]$Publish
)

$ErrorActionPreference = 'Stop'
$repo = 'MrBones1102/zed'
$repoRoot = Resolve-Path "$PSScriptRoot\.."
Set-Location $repoRoot

$branch = git branch --show-current
if ($branch -ne 'lab/main') {
    throw "Releases are built from lab/main, but the current branch is '$branch'."
}
if (git status --porcelain --untracked-files=no) {
    throw 'There are uncommitted changes. Commit or stash them first.'
}

if (-not $SkipBuild) {
    $vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools'
    Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $vs -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
    Set-Location $repoRoot
    $env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path

    # Preview channel: its own app identity and history, so it coexists with official Zed.
    $env:ZED_RELEASE_CHANNEL = 'preview'
    # Compiled in: disables auto-update, which would otherwise install official Zed over this build.
    $env:ZED_UPDATE_EXPLANATION = "This is the lab build of Zed. Get new versions from https://github.com/$repo/releases"

    cargo build --release -p zed -p cli
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
}

$staging = Join-Path $repoRoot 'target\lab-release\Zed'
$zip = Join-Path $repoRoot "target\lab-release\zed-$Tag-windows-x64.zip"
Remove-Item -Recurse -Force $staging -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$staging\bin" | Out-Null
Copy-Item 'target\release\zed.exe' "$staging\Zed.exe"
Copy-Item 'target\release\cli.exe' "$staging\bin\zed.exe"
Copy-Item 'LAB_BASE.md' "$staging\LAB_BASE.md"
Copy-Item 'script\lab-register.ps1' "$staging\lab-register.ps1"
Compress-Archive -Path "$staging\*" -DestinationPath $zip -Force
Write-Output "Packaged $zip ($([math]::Round((Get-Item $zip).Length / 1MB)) MB)"

if ($Publish) {
    $gh = 'C:\Program Files\GitHub CLI\gh.exe'
    $commit = git rev-parse HEAD
    $notesFile = Join-Path $repoRoot "target\lab-release\notes-$Tag.md"
    if (-not (Test-Path $notesFile)) {
        throw "Write the release notes to $notesFile first."
    }
    & $gh release create $Tag $zip --repo $repo --target $commit --title "Zed lab build $Tag" --notes-file $notesFile
    if ($LASTEXITCODE -ne 0) { throw 'gh release create failed.' }
}
