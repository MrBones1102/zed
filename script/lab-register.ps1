<#
.SYNOPSIS
    Registers an unzipped lab build of Zed with Windows, the way the official installer would.

.DESCRIPTION
    Run once after unzipping a lab release (and again if you move the folder). It adds, for the
    current user only (no admin needed):

      - a "Zed Preview" Start Menu shortcut, so Windows Search finds it
      - an entry in Settings > Apps / "Add or remove programs" that undoes all of this
      - "Open with" entries for the file types the official installer registers
      - "Open with Zed Preview" in the Explorer right-click menu for files and folders
      - the zed:// link handler and the `zed` command in the Run dialog
      - the folder's bin\ directory on your PATH, so `zed` works in new terminals

    Settings, extensions and history in %APPDATA%\Zed and %LOCALAPPDATA%\Zed are never touched.

    If the official Zed is still installed, the zed:// handler and the shared "Zed.exe" Open-with
    entry are left pointing at it. Uninstall the official Zed, then run this script again to take
    them over.

.PARAMETER InstallDir
    Folder that contains Zed.exe. Defaults to the folder this script is in.

.PARAMETER Unregister
    Removes everything this script added. The Zed folder itself is left in place.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File E:\ZedLab\lab-register.ps1
#>
[CmdletBinding()]
param(
    [string]$InstallDir = $PSScriptRoot,
    [switch]$Unregister
)

$ErrorActionPreference = 'Stop'

# Same identity the preview channel build uses at runtime (release_channel::app_identifier) and
# the official preview installer uses for its registry names (script/bundle-windows.ps1).
$AppName = 'Zed Preview'
$AppUserModelId = 'ZedIndustries.Zed.Preview'
$ProgIdPrefix = 'ZedPreview'
$UninstallKeyName = 'ZedLabPreview'
$OfficialStableUninstallKey = '{2DB0DA96-CA55-49BB-AF4F-64AF36A86712}_is1'
$ReleasesUrl = 'https://github.com/MrBones1102/zed/releases'

# File types the official installer offers "Open with" for (crates/zed/resources/windows/zed.iss).
$Extensions = @(
    '.ascx', '.asp', '.aspx', '.bash', '.bash_login', '.bash_logout', '.bash_profile', '.bashrc',
    '.bib', '.bowerrc', '.c', '.c++', '.cc', '.cfg', '.cjs', '.clj', '.cljs', '.cljx', '.clojure',
    '.cls', '.cmake', '.code-workspace', '.coffee', '.config', '.containerfile', '.cpp', '.cs',
    '.cshtml', '.csproj', '.css', '.csv', '.csx', '.ctp', '.cxx', '.dart', '.diff', '.dockerfile',
    '.dot', '.dtd', '.editorconfig', '.edn', '.erb', '.eyaml', '.eyml', '.fs', '.fsi', '.fsscript',
    '.fsx', '.gemspec', '.gitattributes', '.gitconfig', '.gitignore', '.go', '.gradle', '.groovy',
    '.h', '.h++', '.handlebars', '.hbs', '.hh', '.hpp', '.htm', '.html', '.hxx', '.ini', '.ipynb',
    '.jade', '.jav', '.java', '.js', '.jscsrc', '.jshintrc', '.jshtm', '.json', '.jsp', '.jsx',
    '.less', '.log', '.lua', '.m', '.makefile', '.markdown', '.md', '.mdoc', '.mdown', '.mdtext',
    '.mdtxt', '.mdwn', '.mjs', '.mk', '.mkd', '.mkdn', '.ml', '.mli', '.npmignore', '.php',
    '.phtml', '.pl', '.pl6', '.plist', '.pm', '.pm6', '.pod', '.pp', '.profile', '.properties',
    '.ps1', '.psd1', '.psgi', '.psm1', '.py', '.pyi', '.r', '.rb', '.rhistory', '.rprofile', '.rs',
    '.rst', '.rt', '.sass', '.scss', '.sh', '.shtml', '.sql', '.svg', '.t', '.tex', '.toml', '.ts',
    '.tsx', '.txt', '.vb', '.vue', '.wxi', '.wxl', '.wxs', '.xaml', '.xhtml', '.xml', '.yaml',
    '.yml', '.zsh'
)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class ZedLabShell
{
    [StructLayout(LayoutKind.Sequential)]
    struct PropertyKey { public Guid FormatId; public uint PropertyId; }

    [StructLayout(LayoutKind.Sequential)]
    struct PropVariant { public ushort Type; ushort R1, R2, R3; public IntPtr Value; IntPtr Value2; }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHGetPropertyStoreFromParsingName(string path, IntPtr bindContext, int flags, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IPropertyStore store);

    [DllImport("shell32.dll")]
    static extern void SHChangeNotify(int eventId, uint flags, IntPtr item1, IntPtr item2);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr wParam, string lParam, uint flags, uint timeout, out UIntPtr result);

    static PropertyKey AppUserModelIdKey = new PropertyKey { FormatId = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), PropertyId = 5 };

    static IPropertyStore Open(string path, int flags)
    {
        Guid iid = typeof(IPropertyStore).GUID;
        IPropertyStore store;
        SHGetPropertyStoreFromParsingName(path, IntPtr.Zero, flags, ref iid, out store);
        return store;
    }

    public static void SetAppUserModelId(string shortcutPath, string id)
    {
        IPropertyStore store = Open(shortcutPath, 2 /* GPS_READWRITE */);
        PropVariant value = new PropVariant { Type = 31 /* VT_LPWSTR */, Value = Marshal.StringToCoTaskMemUni(id) };
        try
        {
            PropertyKey key = AppUserModelIdKey;
            store.SetValue(ref key, ref value);
            store.Commit();
        }
        finally
        {
            Marshal.FreeCoTaskMem(value.Value);
            Marshal.ReleaseComObject(store);
        }
    }

    public static string GetAppUserModelId(string shortcutPath)
    {
        IPropertyStore store = Open(shortcutPath, 0 /* GPS_DEFAULT */);
        try
        {
            PropertyKey key = AppUserModelIdKey;
            PropVariant value;
            store.GetValue(ref key, out value);
            return value.Type == 31 ? Marshal.PtrToStringUni(value.Value) : null;
        }
        finally
        {
            Marshal.ReleaseComObject(store);
        }
    }

    public static void NotifyAssociationsChanged()
    {
        SHChangeNotify(0x08000000 /* SHCNE_ASSOCCHANGED */, 0, IntPtr.Zero, IntPtr.Zero);
    }

    public static void NotifyEnvironmentChanged()
    {
        UIntPtr result;
        SendMessageTimeout(new IntPtr(0xFFFF) /* HWND_BROADCAST */, 0x001A /* WM_SETTINGCHANGE */, UIntPtr.Zero, "Environment", 0x0002 /* SMTO_ABORTIFHUNG */, 5000, out result);
    }
}
'@

$hkcu = [Microsoft.Win32.Registry]::CurrentUser

# The .NET registry API is used instead of the HKCU: drive because "*" (all files) is a literal
# key name here, not a wildcard.
function Set-RegValue([string]$Key, [string]$Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind = 'String') {
    $k = $hkcu.CreateSubKey($Key)
    try { $k.SetValue($Name, $Value, $Kind) } finally { $k.Close() }
}

function Remove-RegKey([string]$Key) {
    $hkcu.DeleteSubKeyTree($Key, $false)
}

function Remove-RegValue([string]$Key, [string]$Name) {
    $k = $hkcu.OpenSubKey($Key, $true)
    if ($k) { try { $k.DeleteValue($Name, $false) } finally { $k.Close() } }
}

function Get-RegValue([string]$Key, [string]$Name) {
    $k = $hkcu.OpenSubKey($Key)
    if (-not $k) { return $null }
    try { return $k.GetValue($Name, $null, 'DoNotExpandEnvironmentNames') } finally { $k.Close() }
}

function Update-UserPath([string]$Dir, [bool]$Add) {
    $current = Get-RegValue 'Environment' 'Path'
    $parts = @()
    if ($current) { $parts = @($current -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ne $Dir.TrimEnd('\')) }) }
    if ($Add) { $parts += $Dir }
    Set-RegValue 'Environment' 'Path' ($parts -join ';') 'ExpandString'
}

$classes = 'Software\Classes'
$uninstallKey = "Software\Microsoft\Windows\CurrentVersion\Uninstall\$UninstallKeyName"
$appPathsKey = 'Software\Microsoft\Windows\CurrentVersion\App Paths\zed.exe'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) "$AppName.lnk"
$contextMenuKeys = @(
    "$classes\*\shell\$ProgIdPrefix",
    "$classes\directory\shell\$ProgIdPrefix",
    "$classes\directory\background\shell\$ProgIdPrefix",
    "$classes\Drive\shell\$ProgIdPrefix"
)
$officialInstalled = [bool](Get-RegValue "Software\Microsoft\Windows\CurrentVersion\Uninstall\$OfficialStableUninstallKey" 'DisplayName')

function Test-OwnedByThisBuild([string]$Key, [string]$Exe) {
    $command = Get-RegValue "$Key\shell\open\command" ''
    return ($command -and $command.StartsWith("`"$Exe`"", [StringComparison]::OrdinalIgnoreCase))
}

if ($Unregister) {
    # Where the registered build lives, so shared keys are only removed if they still point at it.
    $registeredDir = Get-RegValue $uninstallKey 'InstallLocation'
    if (-not $registeredDir) { $registeredDir = $InstallDir }
    $registeredExe = Join-Path $registeredDir 'Zed.exe'

    foreach ($ext in $Extensions) {
        Remove-RegValue "$classes\$ext\OpenWithProgids" "$ProgIdPrefix$ext"
        Remove-RegKey "$classes\$ProgIdPrefix$ext"
    }
    Remove-RegKey "$classes\${ProgIdPrefix}SourceFile"
    foreach ($key in $contextMenuKeys) { Remove-RegKey $key }
    foreach ($key in @("$classes\zed", "$classes\Applications\Zed.exe")) {
        if (Test-OwnedByThisBuild $key $registeredExe) { Remove-RegKey $key }
    }
    Remove-RegKey $appPathsKey
    if (Test-Path -LiteralPath $shortcut) { Remove-Item -LiteralPath $shortcut -Force }
    Update-UserPath (Join-Path $registeredDir 'bin') $false
    Remove-RegKey $uninstallKey

    [ZedLabShell]::NotifyAssociationsChanged()
    [ZedLabShell]::NotifyEnvironmentChanged()
    Write-Host "Removed the $AppName registration. Your settings were not touched."
    Write-Host "The program files are still in $registeredDir; delete that folder to remove them."
    exit 0
}

$InstallDir = (Resolve-Path -LiteralPath $InstallDir).Path.TrimEnd('\')
$exe = Join-Path $InstallDir 'Zed.exe'
$cli = Join-Path $InstallDir 'bin\zed.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "Zed.exe not found in $InstallDir. Pass -InstallDir <folder with Zed.exe>." }
if (-not (Test-Path -LiteralPath $cli)) { throw "bin\zed.exe not found in $InstallDir." }

# Keep a copy of this script next to Zed.exe so the Apps & features entry can call it.
$selfCopy = Join-Path $InstallDir 'lab-register.ps1'
if ($PSCommandPath -and ((Resolve-Path -LiteralPath $PSCommandPath).Path -ne $selfCopy)) {
    Copy-Item -LiteralPath $PSCommandPath -Destination $selfCopy -Force
}

# Moving the folder: drop the old PATH entry before adding the new one.
$previousDir = Get-RegValue $uninstallKey 'InstallLocation'
if ($previousDir -and ($previousDir.TrimEnd('\') -ne $InstallDir)) {
    Update-UserPath (Join-Path $previousDir 'bin') $false
}

$open = "`"$exe`" `"%1`""
$icon = "`"$exe`",0"

# Open with: one ProgId per file type, listed under that type's OpenWithProgids.
foreach ($ext in $Extensions) {
    $progId = "$classes\$ProgIdPrefix$ext"
    Set-RegValue $progId '' "$($ext.TrimStart('.').ToUpper()) source file"
    Set-RegValue $progId 'AppUserModelID' $AppUserModelId
    Set-RegValue "$progId\DefaultIcon" '' $icon
    Set-RegValue "$progId\shell\open\command" '' $open
    Set-RegValue "$classes\$ext\OpenWithProgids" "$ProgIdPrefix$ext" ''
}
Set-RegValue "$classes\${ProgIdPrefix}SourceFile" '' "$AppName source file"
Set-RegValue "$classes\${ProgIdPrefix}SourceFile\DefaultIcon" '' $icon
Set-RegValue "$classes\${ProgIdPrefix}SourceFile\shell\open\command" '' $open

# Right-click menu for files, folders, folder background and drives.
foreach ($key in $contextMenuKeys) {
    $target = if ($key -eq $contextMenuKeys[0]) { '%1' } else { '%V' }
    Set-RegValue $key '' "Open with $AppName"
    Set-RegValue $key 'Icon' $exe
    Set-RegValue "$key\command" '' "`"$exe`" `"$target`""
}

# Shared with the official stable install, so only taken over once it is gone.
if ($officialInstalled) {
    Write-Host 'The official Zed is still installed, so zed:// links and the "Zed.exe" Open-with entry stay with it.'
    Write-Host 'After uninstalling it, run this script again to take those over.'
} else {
    Set-RegValue "$classes\Applications\Zed.exe\DefaultIcon" '' $icon
    Set-RegValue "$classes\Applications\Zed.exe\shell\open\command" '' $open
    Set-RegValue "$classes\zed" '' 'URL:zed Protocol'
    Set-RegValue "$classes\zed" 'URL Protocol' ''
    Set-RegValue "$classes\zed\DefaultIcon" '' $icon
    Set-RegValue "$classes\zed\shell\open\command" '' $open
}

# Run dialog (Win+R "zed") and PATH (`zed` in a new terminal).
Set-RegValue $appPathsKey '' $exe
Set-RegValue $appPathsKey 'Path' $InstallDir
Update-UserPath (Join-Path $InstallDir 'bin') $true

# Start Menu shortcut, tagged with the app's ID so the taskbar groups it with the running window.
$wsh = New-Object -ComObject WScript.Shell
$link = $wsh.CreateShortcut($shortcut)
$link.TargetPath = $exe
$link.WorkingDirectory = $InstallDir
$link.IconLocation = "$exe,0"
$link.Description = "$AppName (lab build)"
$link.Save()
[ZedLabShell]::SetAppUserModelId($shortcut, $AppUserModelId)

# Apps & features / Add or remove programs.
$version = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
$sizeKb = [int]((Get-ChildItem -LiteralPath $InstallDir -Recurse -File | Measure-Object Length -Sum).Sum / 1KB)
$uninstallCommand = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$selfCopy`" -Unregister"
Set-RegValue $uninstallKey 'DisplayName' "$AppName (lab build)"
Set-RegValue $uninstallKey 'DisplayVersion' "$version"
Set-RegValue $uninstallKey 'Publisher' 'MrBones1102/zed lab fork'
Set-RegValue $uninstallKey 'DisplayIcon' $icon
Set-RegValue $uninstallKey 'InstallLocation' $InstallDir
Set-RegValue $uninstallKey 'URLInfoAbout' $ReleasesUrl
Set-RegValue $uninstallKey 'UninstallString' $uninstallCommand
Set-RegValue $uninstallKey 'QuietUninstallString' $uninstallCommand
Set-RegValue $uninstallKey 'EstimatedSize' $sizeKb 'DWord'
Set-RegValue $uninstallKey 'NoModify' 1 'DWord'
Set-RegValue $uninstallKey 'NoRepair' 1 'DWord'

[ZedLabShell]::NotifyAssociationsChanged()
[ZedLabShell]::NotifyEnvironmentChanged()

Write-Host "Registered $AppName $version from $InstallDir."
Write-Host "Start Menu shortcut: $shortcut (AppUserModelID $([ZedLabShell]::GetAppUserModelId($shortcut)))"
Write-Host 'Open a new terminal for `zed` on PATH. Remove it later from Settings > Apps.'
