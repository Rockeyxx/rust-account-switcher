param(
    [Parameter(Mandatory = $true)]
    [string]$InstallerPath,
    [Parameter(Mandatory = $true)]
    [string]$ExpectedVersion
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\RASwitcher'
$ExePath = Join-Path $InstallDir 'raswitcher.exe'
$AboutPath = Join-Path $InstallDir 'about.html'
$UninstExe = Join-Path $InstallDir 'unins000.exe'
$DataDir = Join-Path $env:LOCALAPPDATA 'RASwitcher'
$StartMenuDir = [Environment]::GetFolderPath('Programs')
$ShortcutPath = Join-Path $StartMenuDir 'RASwitcher.lnk'
$ProtocolKey = 'HKCU:\Software\Classes\raswitcher'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D6F8F3E1-9B4C-4F52-8A1E-7C3B2E9D4F10}_is1'
$ExpectedAppId = 'Rockeyxx.RASwitcher'
$ExpectedCommand = "`"$ExePath`" --link `"%1`""

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        throw "Check failed: $Message"
    }
}

function Get-ShortcutAppUserModelId {
    param([string]$LnkPath)
    if (-not ('ShortcutAppIdReader' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

[ComImport, Guid("00021401-0000-0000-C000-000000000046")]
class ShellLink {}

[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("0000010b-0000-0000-C000-000000000046")]
interface IPersistFile {
    void GetClassID(out Guid pClassID);
    [PreserveSig] int IsDirty();
    void Load([MarshalAs(UnmanagedType.LPWStr)] string pszFileName, uint dwMode);
    void Save([MarshalAs(UnmanagedType.LPWStr)] string pszFileName, bool fRemember);
    void SaveCompleted([MarshalAs(UnmanagedType.LPWStr)] string pszFileName);
    void GetCurFile([MarshalAs(UnmanagedType.LPWStr)] out string ppszFileName);
}

[StructLayout(LayoutKind.Sequential, Pack = 4)]
struct PropertyKey {
    public Guid fmtid;
    public uint pid;
}

[StructLayout(LayoutKind.Explicit, Size = 24)]
struct PropVariant {
    [FieldOffset(0)] public ushort vt;
    [FieldOffset(8)] public IntPtr ptrVal;
}

[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")]
interface IPropertyStore {
    void GetCount(out uint cProps);
    void GetAt(uint iProp, out PropertyKey pkey);
    void GetValue(ref PropertyKey key, out PropVariant pv);
}

public static class ShortcutAppIdReader {
    [DllImport("ole32.dll")]
    static extern int PropVariantClear(ref PropVariant pvar);

    public static string Read(string path) {
        var link = new ShellLink();
        var pf = (IPersistFile)link;
        pf.Load(path, 0);
        var store = (IPropertyStore)link;
        var key = new PropertyKey {
            fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"),
            pid = 5
        };
        PropVariant pv;
        store.GetValue(ref key, out pv);
        try {
            if (pv.vt == 31 && pv.ptrVal != IntPtr.Zero) {
                return Marshal.PtrToStringUni(pv.ptrVal);
            }
            return null;
        } finally {
            PropVariantClear(ref pv);
            Marshal.ReleaseComObject(store);
            Marshal.ReleaseComObject(pf);
            Marshal.ReleaseComObject(link);
        }
    }
}
'@
    }
    return [ShortcutAppIdReader]::Read($LnkPath)
}

function Get-OutsideSnapshot {
    $commonStart = [Environment]::GetFolderPath('CommonPrograms')
    $paths = @(
        (Join-Path $env:ProgramFiles 'RASwitcher'),
        (Join-Path ${env:ProgramFiles(x86)} 'RASwitcher'),
        (Join-Path $env:ProgramData 'RASwitcher'),
        (Join-Path $commonStart 'RASwitcher.lnk')
    )
    $regKeys = @(
        'HKLM:\Software\Classes\raswitcher',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D6F8F3E1-9B4C-4F52-8A1E-7C3B2E9D4F10}_is1',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{D6F8F3E1-9B4C-4F52-8A1E-7C3B2E9D4F10}_is1'
    )
    return @{
        Paths = ($paths | ForEach-Object { "$_=$(Test-Path -LiteralPath $_)" }) -join ';'
        RegKeys = ($regKeys | ForEach-Object { "$_=$(Test-Path -LiteralPath $_)" }) -join ';'
    }
}

function Assert-InstalledState {
    Assert-True (Test-Path -LiteralPath $ExePath -PathType Leaf) "raswitcher.exe missing at $ExePath"
    Assert-True (Test-Path -LiteralPath $AboutPath -PathType Leaf) "about.html missing at $AboutPath"
    $aboutText = Get-Content -LiteralPath $AboutPath -Raw
    Assert-True ($aboutText -match 'RASwitcher') 'about.html does not look like the generated license page'
    Assert-True (Test-Path -LiteralPath $UninstExe -PathType Leaf) "unins000.exe missing at $UninstExe"

    Assert-True (Test-Path -LiteralPath $ShortcutPath -PathType Leaf) "Start menu shortcut missing at $ShortcutPath"
    $actualAppId = Get-ShortcutAppUserModelId -LnkPath $ShortcutPath
    Assert-True ($actualAppId -eq $ExpectedAppId) "Shortcut AppUserModelID mismatch: expected '$ExpectedAppId', got '$actualAppId'"

    Assert-True (Test-Path -LiteralPath $ProtocolKey) "Protocol key missing at $ProtocolKey"
    $protocolProps = Get-ItemProperty -LiteralPath $ProtocolKey
    Assert-True ($null -ne $protocolProps.PSObject.Properties['URL Protocol']) 'URL Protocol value missing'
    $cmdKey = Join-Path $ProtocolKey 'shell\open\command'
    Assert-True (Test-Path -LiteralPath $cmdKey) "Protocol command key missing at $cmdKey"
    $actualCommand = (Get-ItemProperty -LiteralPath $cmdKey).'(default)'
    Assert-True ($actualCommand -eq $ExpectedCommand) "Protocol command mismatch: expected '$ExpectedCommand', got '$actualCommand'"

    Assert-True (Test-Path -LiteralPath $UninstallKey) "Uninstall registry key missing at $UninstallKey"
    $uninstProps = Get-ItemProperty -LiteralPath $UninstallKey
    Assert-True ($uninstProps.DisplayName -eq 'RASwitcher') "Uninstall DisplayName mismatch: '$($uninstProps.DisplayName)'"
    Assert-True ($uninstProps.DisplayVersion -eq $ExpectedVersion) "Uninstall DisplayVersion mismatch: expected '$ExpectedVersion', got '$($uninstProps.DisplayVersion)'"
}

function Assert-UninstalledState {
    Assert-True (-not (Test-Path -LiteralPath $InstallDir)) "Install folder still exists at $InstallDir"
    Assert-True (-not (Test-Path -LiteralPath $ShortcutPath)) "Start menu shortcut still exists at $ShortcutPath"
    Assert-True (-not (Test-Path -LiteralPath $ProtocolKey)) "Protocol key still exists at $ProtocolKey"
    Assert-True (-not (Test-Path -LiteralPath $UninstallKey)) "Uninstall registry key still exists at $UninstallKey"
}

function Invoke-SilentInstall {
    param([string]$Exe)
    $proc = Start-Process -FilePath $Exe -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/SP-', '/NORESTART' -Wait -PassThru
    Assert-True ($proc.ExitCode -eq 0) "Installer exited with code $($proc.ExitCode)"
}

function Invoke-SilentUninstall {
    Assert-True (Test-Path -LiteralPath $UninstExe -PathType Leaf) 'unins000.exe missing before uninstall'
    $proc = Start-Process -FilePath $UninstExe -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    Assert-True ($proc.ExitCode -eq 0) "Uninstaller exited with code $($proc.ExitCode)"
    # Inno Setup's uninstaller spawns a temporary copy to remove itself and the directory.
    $deadline = (Get-Date).AddSeconds(30)
    while ((Test-Path -LiteralPath $InstallDir) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
    }
}

function Click-UninstallDataDialogYes {
    param([string]$ExpectedDataDir)
    if (-not ('UninstallDialogHelper' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class UninstallDialogHelper {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hWndParent, EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    const uint BM_CLICK = 0x00F5;
    const int IDYES = 6;
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hWnd);

    static string TextOf(IntPtr hWnd) {
        var sb = new StringBuilder(1024);
        GetWindowText(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    static string ClassOf(IntPtr hWnd) {
        var sb = new StringBuilder(256);
        GetClassName(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static string FindAndClickYes(string expectedFolder) {
        IntPtr foundDialog = IntPtr.Zero;
        string dialogText = "";
        IntPtr yesButton = IntPtr.Zero;

        EnumWindows((hWnd, lParam) => {
            if (!IsWindowVisible(hWnd)) return true;
            if (ClassOf(hWnd) != "#32770") return true;

            var texts = new List<string>();
            IntPtr candidateYes = IntPtr.Zero;
            EnumChildWindows(hWnd, (child, cp) => {
                string cls = ClassOf(child);
                string txt = TextOf(child);
                if (cls == "Static" && !string.IsNullOrEmpty(txt)) {
                    texts.Add(txt);
                } else if (cls == "Button" && GetDlgCtrlID(child) == IDYES) {
                    candidateYes = child;
                }
                return true;
            }, IntPtr.Zero);

            string combined = string.Join(" ", texts);
            if (combined.IndexOf(expectedFolder, StringComparison.OrdinalIgnoreCase) >= 0 && candidateYes != IntPtr.Zero) {
                foundDialog = hWnd;
                dialogText = combined;
                yesButton = candidateYes;
                return false;
            }
            return true;
        }, IntPtr.Zero);

        if (foundDialog == IntPtr.Zero) {
            return null;
        }
        SendMessage(yesButton, BM_CLICK, IntPtr.Zero, IntPtr.Zero);
        return dialogText;
    }
}
'@
    }

    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        $text = [UninstallDialogHelper]::FindAndClickYes($ExpectedDataDir)
        if ($null -ne $text) {
            return $text
        }
        Start-Sleep -Milliseconds 250
    }
    return $null
}

$InstallerFullPath = (Resolve-Path -LiteralPath $InstallerPath).Path
$BeforeOutside = Get-OutsideSnapshot
$CanaryRoot = Join-Path $env:TEMP "raswitcher-installer-canary-$([Guid]::NewGuid().ToString('N'))"
$CanaryTargetDir = Join-Path $CanaryRoot 'outside-dir'
$CanaryTargetFile = Join-Path $CanaryTargetDir 'keep-me.txt'
$SavedFile = Join-Path $DataDir 'settings.json'
$JunctionPath = Join-Path $DataDir 'outside-link'

try {
    Write-Host '1. Clean install (silent)'
    Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-InstalledState
    Write-Host '   OK: files, Start menu shortcut with AppUserModelID, protocol, uninstall entry'

    Write-Host '2. Second install over existing install (silent)'
    Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-InstalledState
    Write-Host '   OK: reinstall succeeded and kept all entries'

    Write-Host '3. Check nothing was written outside user folders and HKCU'
    $AfterInstallOutside = Get-OutsideSnapshot
    Assert-True ($AfterInstallOutside.Paths -eq $BeforeOutside.Paths) "Write outside user folders detected: $($AfterInstallOutside.Paths)"
    Assert-True ($AfterInstallOutside.RegKeys -eq $BeforeOutside.RegKeys) "Write outside HKCU detected: $($AfterInstallOutside.RegKeys)"
    Write-Host '   OK: no machine-wide files or HKLM keys changed'

    Write-Host '4. Silent uninstall keeps saved data'
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    Set-Content -LiteralPath $SavedFile -Value '{"version":1}' -NoNewline
    Invoke-SilentUninstall
    Assert-UninstalledState
    Assert-True (Test-Path -LiteralPath $SavedFile -PathType Leaf) 'Silent uninstall deleted the saved data file'
    Write-Host '   OK: all app entries removed, saved data file preserved'

    Write-Host '5. Reinstall and uninstall answering Yes (verifying junction is not followed)'
    New-Item -ItemType Directory -Path $CanaryTargetDir -Force | Out-Null
    Set-Content -LiteralPath $CanaryTargetFile -Value 'do not delete' -NoNewline
    if (Test-Path -LiteralPath $JunctionPath) {
        cmd /c rmdir "$JunctionPath" | Out-Null
    }
    New-Item -ItemType Junction -Path $JunctionPath -Target $CanaryTargetDir | Out-Null

    Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-InstalledState

    $uninstProc = Start-Process -FilePath $UninstExe -ArgumentList '/SILENT', '/NORESTART' -PassThru
    $dialogText = Click-UninstallDataDialogYes -ExpectedDataDir $DataDir
    if ($null -eq $dialogText) {
        if (-not $uninstProc.HasExited) {
            Stop-Process -Id $uninstProc.Id -Force -ErrorAction SilentlyContinue
        }
        throw 'Could not find uninstall confirmation dialog mentioning the data folder'
    }
    Write-Host "   Dialog text: $dialogText"
    if (-not $uninstProc.WaitForExit(30000)) {
        Stop-Process -Id $uninstProc.Id -Force -ErrorAction SilentlyContinue
        throw 'Interactive uninstall did not finish within 30 seconds'
    }
    Assert-True ($uninstProc.ExitCode -eq 0) "Interactive uninstall exited with code $($uninstProc.ExitCode)"

    $deadline = (Get-Date).AddSeconds(30)
    while (((Test-Path -LiteralPath $InstallDir) -or (Test-Path -LiteralPath $DataDir)) -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
    }
    Assert-UninstalledState
    Assert-True (-not (Test-Path -LiteralPath $DataDir)) "Data folder still exists after answering Yes: $DataDir"
    Assert-True (Test-Path -LiteralPath $CanaryTargetFile -PathType Leaf) 'Uninstaller followed a junction and deleted a file outside the data folder!'
    Write-Host '   OK: Yes deleted the data folder and did not follow the junction'

    $AfterUninstallOutside = Get-OutsideSnapshot
    Assert-True ($AfterUninstallOutside.Paths -eq $BeforeOutside.Paths) "Outside paths changed after uninstall: $($AfterUninstallOutside.Paths)"
    Assert-True ($AfterUninstallOutside.RegKeys -eq $BeforeOutside.RegKeys) "Outside registry keys changed after uninstall: $($AfterUninstallOutside.RegKeys)"
    Write-Host 'All installer checks passed.'
} finally {
    if (Test-Path -LiteralPath $JunctionPath) {
        cmd /c rmdir "$JunctionPath" | Out-Null
    }
    if (Test-Path -LiteralPath $DataDir) {
        Remove-Item -LiteralPath $DataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $CanaryRoot) {
        Remove-Item -LiteralPath $CanaryRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
