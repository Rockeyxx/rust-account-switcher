# Automated installer and uninstaller check for a CLEAN Windows machine only.
# Refuses to run if RASwitcher is already installed or if its data folder exists.
param(
    [Parameter(Mandatory = $true)]
    [string]$InstallerPath,
    [Parameter(Mandatory = $true)]
    [string]$ExpectedVersion,
    [Parameter(Mandatory = $false)]
    [string]$IsccPath = '',
    [Parameter(Mandatory = $false)]
    [string]$AboutHtmlPath = ''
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
$BusyMessage = 'RASwitcher is still busy. Close it and try again.'
$BundledFiles = @('raswitcher.exe', 'about.html', 'LICENSE', 'NOTICE.md', 'Archivo-OFL.txt', 'Doto-OFL.txt', 'unins000.exe')

# Refuse to touch an existing installation or user data folder.
# This check MUST happen before try/finally so nothing pre-existing can ever be deleted.
$Existing = @()
if (Test-Path -LiteralPath $DataDir) { $Existing += "data folder ($DataDir)" }
if (Test-Path -LiteralPath $InstallDir) { $Existing += "install folder ($InstallDir)" }
if (Test-Path -LiteralPath $ShortcutPath) { $Existing += "Start menu shortcut ($ShortcutPath)" }
if (Test-Path -LiteralPath $ProtocolKey) { $Existing += "protocol registry key ($ProtocolKey)" }
if (Test-Path -LiteralPath $UninstallKey) { $Existing += "uninstall registry key ($UninstallKey)" }
if ($Existing.Count -gt 0) {
    throw "check.ps1 must only run on a clean Windows machine. Already present: $($Existing -join ', ')"
}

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
            if (pv.vt == 8 && pv.ptrVal != IntPtr.Zero) {
                return Marshal.PtrToStringBSTR(pv.ptrVal);
            }
            return "<vt=" + pv.vt + ">";
        } finally {
            PropVariantClear(ref pv);
            Marshal.FinalReleaseComObject(link);
        }
    }
}
'@
    }
    return [ShortcutAppIdReader]::Read($LnkPath)
}

function Ensure-DialogHelper {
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
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hWnd);

    const uint BM_CLICK = 0x00F5;
    const uint DM_GETDEFID = 0x0400;
    const int DC_HASDEFID = 0x534B;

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

    public static string FindAndClick(string requiredText, int buttonId, out int defaultButtonId) {
        IntPtr foundDialog = IntPtr.Zero;
        string dialogText = "";
        IntPtr targetButton = IntPtr.Zero;
        defaultButtonId = 0;

        EnumWindows((hWnd, lParam) => {
            if (!IsWindowVisible(hWnd)) return true;
            if (ClassOf(hWnd) != "#32770") return true;

            var texts = new List<string>();
            IntPtr candidateButton = IntPtr.Zero;
            EnumChildWindows(hWnd, (child, cp) => {
                string cls = ClassOf(child);
                string txt = TextOf(child);
                if (cls == "Static" && !string.IsNullOrEmpty(txt)) {
                    texts.Add(txt);
                } else if (cls == "Button") {
                    int ctrlId = GetDlgCtrlID(child);
                    string cleanText = txt.Replace("&", "").Trim();
                    // Windows MB_OK message boxes assign IDCANCEL (2) to the single OK button.
                    if (ctrlId == buttonId || (buttonId == 1 && ctrlId == 2 && string.Equals(cleanText, "OK", StringComparison.OrdinalIgnoreCase))) {
                        candidateButton = child;
                    }
                }
                return true;
            }, IntPtr.Zero);

            string combined = string.Join(" ", texts);
            if (combined.IndexOf(requiredText, StringComparison.OrdinalIgnoreCase) >= 0 && candidateButton != IntPtr.Zero) {
                foundDialog = hWnd;
                dialogText = combined;
                targetButton = candidateButton;
                return false;
            }
            return true;
        }, IntPtr.Zero);

        if (foundDialog == IntPtr.Zero) {
            return null;
        }
        int defRes = SendMessage(foundDialog, DM_GETDEFID, IntPtr.Zero, IntPtr.Zero).ToInt32();
        if (((defRes >> 16) & 0xFFFF) == DC_HASDEFID) {
            defaultButtonId = defRes & 0xFFFF;
        }
        SendMessage(targetButton, BM_CLICK, IntPtr.Zero, IntPtr.Zero);
        return dialogText;
    }

    public static string DumpDialogs() {
        var sb = new StringBuilder();
        EnumWindows((hWnd, lParam) => {
            if (!IsWindowVisible(hWnd)) return true;
            if (ClassOf(hWnd) != "#32770") return true;
            sb.Append("Dialog '").Append(TextOf(hWnd)).Append("': ");
            EnumChildWindows(hWnd, (child, cp) => {
                sb.Append("[").Append(ClassOf(child)).Append(" id=").Append(GetDlgCtrlID(child)).Append(" '").Append(TextOf(child)).Append("'] ");
                return true;
            }, IntPtr.Zero);
            sb.AppendLine();
            return true;
        }, IntPtr.Zero);
        return sb.ToString();
    }
}
'@
    }
}

function Wait-AndClickDialog {
    param(
        [string]$RequiredText,
        [int]$ButtonId,
        [int]$TimeoutSeconds = 30
    )
    Ensure-DialogHelper
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        [int]$defId = 0
        $text = [UninstallDialogHelper]::FindAndClick($RequiredText, $ButtonId, [ref]$defId)
        if ($null -ne $text) {
            return [pscustomobject]@{ Text = $text; DefaultButtonId = $defId }
        }
        Start-Sleep -Milliseconds 150
    }
    $dump = [UninstallDialogHelper]::DumpDialogs()
    if ($dump) { Write-Host "   Visible dialogs on timeout:`n$dump" }
    return $null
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
    param([string]$Version)
    foreach ($file in $BundledFiles) {
        $path = Join-Path $InstallDir $file
        Assert-True (Test-Path -LiteralPath $path -PathType Leaf) "$file missing at $path"
    }
    $aboutText = Get-Content -LiteralPath $AboutPath -Raw
    Assert-True ($aboutText -match 'RASwitcher') 'about.html does not look like the generated license page'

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
    Assert-True ($uninstProps.DisplayVersion -eq $Version) "Uninstall DisplayVersion mismatch: expected '$Version', got '$($uninstProps.DisplayVersion)'"
}

function Assert-UninstalledState {
    Assert-True (-not (Test-Path -LiteralPath $InstallDir)) "Install folder still exists at $InstallDir"
    Assert-True (-not (Test-Path -LiteralPath $ShortcutPath)) "Start menu shortcut still exists at $ShortcutPath"
    Assert-True (-not (Test-Path -LiteralPath $ProtocolKey)) "Protocol key still exists at $ProtocolKey"
    Assert-True (-not (Test-Path -LiteralPath $UninstallKey)) "Uninstall registry key still exists at $UninstallKey"
}

function Wait-UntilGone {
    param([string[]]$Paths, [int]$TimeoutSeconds = 30)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $remaining = $Paths | Where-Object { Test-Path -LiteralPath $_ }
        if (-not $remaining) { return }
        Start-Sleep -Milliseconds 200
    }
}

function Invoke-SilentInstall {
    param([string]$Exe, [string[]]$ExtraArgs = @())
    $argsList = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/SP-', '/NORESTART') + $ExtraArgs
    $proc = Start-Process -FilePath $Exe -ArgumentList $argsList -Wait -PassThru
    return $proc.ExitCode
}

function Invoke-SilentUninstall {
    param([switch]$NoSuppressMsgBoxes)
    Assert-True (Test-Path -LiteralPath $UninstExe -PathType Leaf) 'unins000.exe missing before uninstall'
    $argsList = if ($NoSuppressMsgBoxes) {
        @('/SILENT', '/NORESTART')
    } else {
        @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
    }
    $proc = Start-Process -FilePath $UninstExe -ArgumentList $argsList -PassThru
    if (-not $proc.WaitForExit(30000)) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        throw "Silent uninstaller ($($argsList -join ' ')) timed out (it may have shown a dialog)"
    }
    Assert-True ($proc.ExitCode -eq 0) "Uninstaller exited with code $($proc.ExitCode)"
    Wait-UntilGone -Paths @($InstallDir)
}

function Build-StandInSetup {
    param([string]$WorkRoot, [string]$IssPath, [string]$Compiler, [string]$AboutFile)
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    Assert-True (Test-Path -LiteralPath $csc -PathType Leaf) "csc.exe not found at $csc"
    Assert-True (Test-Path -LiteralPath $Compiler -PathType Leaf) "ISCC.exe not found at $Compiler"

    $escapedRoot = $WorkRoot.Replace('\', '\\')
    $v1Cs = Join-Path $WorkRoot 'standin-v1.cs'
    $v2Cs = Join-Path $WorkRoot 'standin-v2.cs'
    $v1Exe = Join-Path $WorkRoot 'standin-v1.exe'
    $v2Exe = Join-Path $WorkRoot 'standin-v2.exe'
    $outDir = Join-Path $WorkRoot 'setups'
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null

    $sourceTemplate = @'
using System;
using System.IO;
using System.Threading;

static class StandIn {
    const string Version = "__VERSION__";
    const string TestDir = "__DIR__";

    static void AppendLine(string file, string line) {
        string path = Path.Combine(TestDir, file);
        for (int i = 0; i < 40; i++) {
            try {
                File.AppendAllText(path, line + Environment.NewLine);
                return;
            } catch (IOException) {
                Thread.Sleep(25);
            }
        }
    }

    static int Main(string[] args) {
        string joined = args.Length == 0 ? "<none>" : string.Join(" ", args);
        AppendLine("args.log", Version + ":" + joined);

        string busyFlag = Path.Combine(TestDir, "busy.flag");
        string stopQuitFlag = Path.Combine(TestDir, "stop-quit.flag");
        string stopUninstFlag = Path.Combine(TestDir, "stop-uninstall.flag");

        if (args.Length == 1 && args[0] == "--serve") {
            AppendLine("served.log", Version);
            while (!File.Exists(stopQuitFlag) && !File.Exists(stopUninstFlag)) {
                Thread.Sleep(50);
            }
            return 0;
        }
        if (args.Length == 1 && args[0] == "--quit") {
            if (!File.Exists(busyFlag)) File.WriteAllText(stopQuitFlag, "1");
            return 0;
        }
        if (args.Length == 1 && args[0] == "--uninstall") {
            if (!File.Exists(busyFlag)) File.WriteAllText(stopUninstFlag, "1");
            return 0;
        }
        if (args.Length == 0) {
            AppendLine("relaunch.log", Version);
            return 0;
        }
        return 0;
    }
}
'@

    Set-Content -LiteralPath $v1Cs -Value ($sourceTemplate.Replace('__VERSION__', 'v1').Replace('__DIR__', $escapedRoot)) -Encoding UTF8
    Set-Content -LiteralPath $v2Cs -Value ($sourceTemplate.Replace('__VERSION__', 'v2').Replace('__DIR__', $escapedRoot)) -Encoding UTF8

    & $csc /nologo /target:winexe "/out:$v1Exe" $v1Cs
    Assert-True ($LASTEXITCODE -eq 0) 'Compiling standin-v1.exe failed'
    & $csc /nologo /target:winexe "/out:$v2Exe" $v2Cs
    Assert-True ($LASTEXITCODE -eq 0) 'Compiling standin-v2.exe failed'

    $aboutArg = if ($AboutFile) { (Resolve-Path -LiteralPath $AboutFile).Path } else {
        $stubAbout = Join-Path $WorkRoot 'about.html'
        Set-Content -LiteralPath $stubAbout -Value '<html><body>RASwitcher</body></html>' -Encoding UTF8
        $stubAbout
    }

    & $Compiler /Q '/DAppVersion=0.1.0' "/DAppExe=$v1Exe" "/DAboutHtml=$aboutArg" "/DOutputDir=$outDir" '/DQuitWaitTimeoutMs=3000' $IssPath
    Assert-True ($LASTEXITCODE -eq 0) 'Compiling stand-in setup v1 failed'
    & $Compiler /Q '/DAppVersion=0.1.1' "/DAppExe=$v2Exe" "/DAboutHtml=$aboutArg" "/DOutputDir=$outDir" '/DQuitWaitTimeoutMs=3000' $IssPath
    Assert-True ($LASTEXITCODE -eq 0) 'Compiling stand-in setup v2 failed'

    return [pscustomobject]@{
        V1Exe = $v1Exe
        V2Exe = $v2Exe
        SetupV1 = (Join-Path $outDir 'RASwitcher-0.1.0-setup.exe')
        SetupV2 = (Join-Path $outDir 'RASwitcher-0.1.1-setup.exe')
    }
}

function Clear-StandInState {
    param([string]$WorkRoot)
    foreach ($name in @('args.log', 'served.log', 'relaunch.log', 'busy.flag', 'stop-quit.flag', 'stop-uninstall.flag')) {
        $p = Join-Path $WorkRoot $name
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
}

function Wait-ForFile {
    param([string]$Path, [int]$TimeoutSeconds = 15)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while (-not (Test-Path -LiteralPath $Path)) {
        if ((Get-Date) -ge $deadline) { throw "Timed out waiting for $Path" }
        Start-Sleep -Milliseconds 50
    }
}

$InstallerFullPath = (Resolve-Path -LiteralPath $InstallerPath).Path
$IssFullPath = Join-Path $PSScriptRoot 'raswitcher.iss'
$BeforeOutside = Get-OutsideSnapshot
$WorkRoot = Join-Path $env:TEMP "raswitcher-installer-check-$([Guid]::NewGuid().ToString('N'))"
$CanaryTargetDir = Join-Path $WorkRoot 'outside-dir'
$CanaryTargetFile = Join-Path $CanaryTargetDir 'keep-me.txt'
$SavedFile = Join-Path $DataDir 'settings.json'
$JunctionPath = Join-Path $DataDir 'outside-link'

# Win32 dialog button IDs.
$IDOK = 1
$IDYES = 6
$IDNO = 7

try {
    New-Item -ItemType Directory -Path $WorkRoot -Force | Out-Null

    Write-Host '1. Clean install (silent)'
    $rc = Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-True ($rc -eq 0) "Installer exited with code $rc"
    Assert-InstalledState -Version $ExpectedVersion
    Write-Host '   OK: all files (including LICENSE, NOTICE.md, font OFLs), Start menu shortcut with AppUserModelID, protocol, uninstall entry'

    Write-Host '2. Second install over existing install (silent)'
    $rc = Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-True ($rc -eq 0) "Reinstall exited with code $rc"
    Assert-InstalledState -Version $ExpectedVersion
    Write-Host '   OK: reinstall succeeded and kept all entries'

    Write-Host '3. Check nothing was written outside user folders and HKCU'
    $AfterInstallOutside = Get-OutsideSnapshot
    Assert-True ($AfterInstallOutside.Paths -eq $BeforeOutside.Paths) "Write outside user folders detected: $($AfterInstallOutside.Paths)"
    Assert-True ($AfterInstallOutside.RegKeys -eq $BeforeOutside.RegKeys) "Write outside HKCU detected: $($AfterInstallOutside.RegKeys)"
    Write-Host '   OK: no machine-wide files or HKLM keys changed'

    Write-Host '4. Silent uninstall (/SILENT without /SUPPRESSMSGBOXES) asks nothing and keeps saved data'
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    Set-Content -LiteralPath $SavedFile -Value '{"version":1}' -NoNewline
    Invoke-SilentUninstall -NoSuppressMsgBoxes
    Assert-UninstalledState
    Assert-True (Test-Path -LiteralPath $SavedFile -PathType Leaf) 'Silent uninstall deleted the saved data file'
    Write-Host '   OK: /SILENT showed no prompt, removed app entries, and preserved saved data'

    Write-Host '5. Normal uninstall answering Yes to both prompts (verifying default No and junction safety)'
    New-Item -ItemType Directory -Path $CanaryTargetDir -Force | Out-Null
    Set-Content -LiteralPath $CanaryTargetFile -Value 'do not delete' -NoNewline
    New-Item -ItemType Junction -Path $JunctionPath -Target $CanaryTargetDir | Out-Null

    $rc = Invoke-SilentInstall -Exe $InstallerFullPath
    Assert-True ($rc -eq 0) "Reinstall for Yes check exited with code $rc"
    Assert-InstalledState -Version $ExpectedVersion

    $uninstProc = Start-Process -FilePath $UninstExe -ArgumentList '/NORESTART' -PassThru
    $confirm = Wait-AndClickDialog -RequiredText 'Are you sure you want to completely remove' -ButtonId $IDYES
    Assert-True ($null -ne $confirm) 'Could not find "Are you sure?" uninstall dialog'
    $dataDialog = Wait-AndClickDialog -RequiredText $DataDir -ButtonId $IDYES
    Assert-True ($null -ne $dataDialog) 'Could not find delete-data confirmation dialog mentioning the data folder'
    Assert-True ($dataDialog.DefaultButtonId -eq $IDNO) "Delete-data dialog default button should be No ($IDNO), got $($dataDialog.DefaultButtonId)"
    Write-Host "   Dialog text: $($dataDialog.Text)"
    if (-not $uninstProc.WaitForExit(30000)) {
        Stop-Process -Id $uninstProc.Id -Force -ErrorAction SilentlyContinue
        throw 'Normal uninstall did not finish within 30 seconds'
    }
    Assert-True ($uninstProc.ExitCode -eq 0) "Normal uninstall exited with code $($uninstProc.ExitCode)"
    Wait-UntilGone -Paths @($InstallDir, $DataDir)
    Assert-UninstalledState
    Assert-True (-not (Test-Path -LiteralPath $DataDir)) "Data folder still exists after answering Yes: $DataDir"
    Assert-True (Test-Path -LiteralPath $CanaryTargetFile -PathType Leaf) 'Uninstaller followed a junction and deleted a file outside the data folder!'
    Write-Host '   OK: default was No, Yes removed the data folder, and junction target survived'

    if ($IsccPath) {
        Write-Host '6. Stand-in tests for --quit, --uninstall, /UPDATE=1, and timeout'
        $standIn = Build-StandInSetup -WorkRoot $WorkRoot -IssPath $IssFullPath -Compiler $IsccPath -AboutFile $AboutHtmlPath
        $v1Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $standIn.V1Exe).Hash
        $v2Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $standIn.V2Exe).Hash
        $argsLog = Join-Path $WorkRoot 'args.log'
        $servedLog = Join-Path $WorkRoot 'served.log'
        $relaunchLog = Join-Path $WorkRoot 'relaunch.log'
        $busyFlag = Join-Path $WorkRoot 'busy.flag'
        $stopQuitFlag = Join-Path $WorkRoot 'stop-quit.flag'

        # 6a. Fresh silent install of v1 does not launch the app.
        Clear-StandInState -WorkRoot $WorkRoot
        $rc = Invoke-SilentInstall -Exe $standIn.SetupV1
        Assert-True ($rc -eq 0) "Stand-in v1 install exited with code $rc"
        Assert-InstalledState -Version '0.1.0'
        Assert-True ((Get-FileHash -Algorithm SHA256 -LiteralPath $ExePath).Hash -eq $v1Hash) 'Installed exe does not match standin-v1'
        Assert-True (-not (Test-Path -LiteralPath $relaunchLog)) 'Fresh silent install should not launch the app'

        # 6b. Update while running WITHOUT /UPDATE=1 sends --quit, replaces exe, does not relaunch.
        Clear-StandInState -WorkRoot $WorkRoot
        $serveProc = Start-Process -FilePath $ExePath -ArgumentList '--serve' -PassThru
        Wait-ForFile -Path $servedLog
        $rc = Invoke-SilentInstall -Exe $standIn.SetupV2
        Assert-True ($rc -eq 0) "Stand-in v2 update exited with code $rc"
        Assert-True ($serveProc.WaitForExit(5000)) 'Running stand-in v1 did not exit on --quit'
        Assert-True ((Get-Content -LiteralPath $argsLog -Raw) -match 'v1:--quit') 'Update did not invoke --quit'
        Assert-True ((Get-FileHash -Algorithm SHA256 -LiteralPath $ExePath).Hash -eq $v2Hash) 'Updated exe does not match standin-v2'
        Assert-True (-not (Test-Path -LiteralPath $relaunchLog)) 'Silent update without /UPDATE=1 should not relaunch'

        # 6c. Update while running WITH /UPDATE=1 sends --quit, replaces exe, and relaunches.
        Clear-StandInState -WorkRoot $WorkRoot
        $serveProc = Start-Process -FilePath $ExePath -ArgumentList '--serve' -PassThru
        Wait-ForFile -Path $servedLog
        $rc = Invoke-SilentInstall -Exe $standIn.SetupV1 -ExtraArgs @('/UPDATE=1')
        Assert-True ($rc -eq 0) "Stand-in /UPDATE=1 exited with code $rc"
        Assert-True ($serveProc.WaitForExit(5000)) 'Running stand-in v2 did not exit on --quit'
        Assert-True ((Get-Content -LiteralPath $argsLog -Raw) -match 'v2:--quit') '/UPDATE=1 did not invoke --quit'
        Assert-True ((Get-FileHash -Algorithm SHA256 -LiteralPath $ExePath).Hash -eq $v1Hash) 'Updated exe does not match standin-v1'
        Wait-ForFile -Path $relaunchLog
        Assert-True ((Get-Content -LiteralPath $relaunchLog -Raw) -match 'v1') 'Update with /UPDATE=1 did not relaunch the new app'

        # 6d. Update while running and busy times out, fails, and changes nothing.
        Clear-StandInState -WorkRoot $WorkRoot
        Set-Content -LiteralPath $busyFlag -Value '1' -NoNewline
        $serveProc = Start-Process -FilePath $ExePath -ArgumentList '--serve' -PassThru
        Wait-ForFile -Path $servedLog
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $rc = Invoke-SilentInstall -Exe $standIn.SetupV2 -ExtraArgs @('/UPDATE=1')
        $sw.Stop()
        Assert-True ($rc -ne 0) 'Busy update should have failed with non-zero exit code'
        Assert-True ($sw.Elapsed.TotalSeconds -ge 2.5 -and $sw.Elapsed.TotalSeconds -lt 15) "Busy update timeout out of range: $($sw.Elapsed.TotalSeconds)s"
        Assert-True (-not $serveProc.HasExited) 'Busy update should not have terminated the running app'
        Assert-True ((Get-Content -LiteralPath $argsLog -Raw) -match 'v1:--quit') 'Busy update did not try --quit'
        Assert-True ((Get-FileHash -Algorithm SHA256 -LiteralPath $ExePath).Hash -eq $v1Hash) 'Busy update replaced the installed exe'
        Assert-InstalledState -Version '0.1.0'
        Remove-Item -LiteralPath $busyFlag -Force
        Set-Content -LiteralPath $stopQuitFlag -Value '1' -NoNewline
        $serveProc.WaitForExit(5000) | Out-Null

        # 6e. Refusing "Are you sure?" during normal uninstall must not send --uninstall.
        Clear-StandInState -WorkRoot $WorkRoot
        $uninstProc = Start-Process -FilePath $UninstExe -ArgumentList '/NORESTART' -PassThru
        $refuse = Wait-AndClickDialog -RequiredText 'Are you sure you want to completely remove' -ButtonId $IDNO
        Assert-True ($null -ne $refuse) 'Could not find "Are you sure?" dialog to refuse'
        $uninstProc.WaitForExit(15000) | Out-Null
        Assert-True (-not (Test-Path -LiteralPath $argsLog)) 'Refused uninstall must not send --uninstall'
        Assert-InstalledState -Version '0.1.0'

        # 6f. Uninstall while busy sends --uninstall, times out, shows busy message, and changes nothing.
        Clear-StandInState -WorkRoot $WorkRoot
        Set-Content -LiteralPath $busyFlag -Value '1' -NoNewline
        $serveProc = Start-Process -FilePath $ExePath -ArgumentList '--serve' -PassThru
        Wait-ForFile -Path $servedLog
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $uninstProc = Start-Process -FilePath $UninstExe -ArgumentList '/NORESTART' -PassThru
        $confirm = Wait-AndClickDialog -RequiredText 'Are you sure you want to completely remove' -ButtonId $IDYES
        Assert-True ($null -ne $confirm) 'Could not find "Are you sure?" dialog for busy uninstall'
        $busyDlg = Wait-AndClickDialog -RequiredText $BusyMessage -ButtonId $IDOK -TimeoutSeconds 20
        $sw.Stop()
        Assert-True ($null -ne $busyDlg) 'Busy uninstall did not show the busy message'
        Assert-True ($sw.Elapsed.TotalSeconds -ge 2.5 -and $sw.Elapsed.TotalSeconds -lt 15) "Busy uninstall timeout out of range: $($sw.Elapsed.TotalSeconds)s"
        $uninstProc.WaitForExit(15000) | Out-Null
        Assert-True (-not $serveProc.HasExited) 'Busy uninstall should not have terminated the running app'
        Assert-True ((Get-Content -LiteralPath $argsLog -Raw) -match 'v1:--uninstall') 'Busy uninstall did not send --uninstall'
        Assert-InstalledState -Version '0.1.0'
        Remove-Item -LiteralPath $busyFlag -Force
        Set-Content -LiteralPath $stopQuitFlag -Value '1' -NoNewline
        $serveProc.WaitForExit(5000) | Out-Null

        # 6g. Normal uninstall with idle stand-in sends --uninstall and removes everything.
        Clear-StandInState -WorkRoot $WorkRoot
        $serveProc = Start-Process -FilePath $ExePath -ArgumentList '--serve' -PassThru
        Wait-ForFile -Path $servedLog
        Invoke-SilentUninstall
        Assert-True ($serveProc.WaitForExit(5000)) 'Running stand-in v1 did not exit on --uninstall'
        Assert-True ((Get-Content -LiteralPath $argsLog -Raw) -match 'v1:--uninstall') 'Silent uninstall did not send --uninstall'
        Assert-UninstalledState
        Write-Host '   OK: --quit, --uninstall, /UPDATE=1, busy timeouts, and refused uninstall all verified'
    }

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
    if (Test-Path -LiteralPath $WorkRoot) {
        Remove-Item -LiteralPath $WorkRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
