<#
The final tests of RASwitcher on a real Windows PC. Start them with test.cmd. TESTS.md has the same
steps to read.

What this script does with the PC:
- It reads the log of RASwitcher, whether a program or an entry of RASwitcher is there, and how much
  RAM the app uses. It never opens accounts.json, the folder Vault or a file of a launcher.
- It starts RASwitcher and its installers. In the crash steps it ends the copy that it has started.
  It never ends a launcher, and it sends no keys and no mouse clicks.
- It writes two files next to itself: the results, and its notes to go on later.
- The variables for tests are given only to the copy of RASwitcher that it starts.

It runs in Windows PowerShell 5.1 without administrator rights. Only ASCII letters here, because
Windows PowerShell reads a file without a mark as an old code page.
#>
param(
    # The numbers of steps to do once more, such as "5,12".
    [string]$Repeat = '',
    # Prints the steps for TESTS.md.
    [switch]$List
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$TestVariables = 'RASWITCHER_DAYS', 'RASWITCHER_PAUSE', 'RASWITCHER_UPDATE_URL', 'RASWITCHER_UPDATE_KEY'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D6F8F3E1-9B4C-4F52-8A1E-7C3B2E9D4F10}_is1'
$SignInWords = 'This step can end with a new sign-in for {0}. Have the password and your phone ready.'
$WarningShown = 'The daily check has shown its notification'
$WarnFirst = 'In Settings, turn on "Warn me ... days before a login ends" first. Turn it off again at the end if it was off before.'
$DataWasThere = 'Saved data of RASwitcher was there before'
$BackWords = 'At the end of the step, the account from before has to be signed in again.'

# ---------------------------------------------------------------------------------------------------
# The log of RASwitcher. Samples of it are in test-logs, written by the tests of the app.

# One line, or nothing if it is not a line of the app.
function ConvertFrom-LogLine([string]$Line) {
    $form = '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3})Z ([a-z_]+)((?: [a-z]+=(?:"[^"]{0,60}"|-?\d+))*)$'
    $match = [regex]::Match($Line, $form)
    if (-not $match.Success) { return $null }
    $details = @{}
    foreach ($detail in [regex]::Matches($match.Groups[3].Value, ' ([a-z]+)=(?:"([^"]*)"|(-?\d+))')) {
        $value = $detail.Groups[2].Value + $detail.Groups[3].Value
        # The app writes only fixed words. Anything else does not get into the results.
        if ($value -cnotmatch '^[A-Za-z0-9 :()._-]*$') { $value = 'unreadable' }
        $details[$detail.Groups[1].Value] = $value
    }
    $culture = [Globalization.CultureInfo]::InvariantCulture
    $utc = [Globalization.DateTimeStyles]'AssumeUniversal, AdjustToUniversal'
    $time = [DateTime]::ParseExact($match.Groups[1].Value, "yyyy-MM-dd'T'HH:mm:ss.fff", $culture, $utc)
    [pscustomobject]@{ Time = $time; What = $match.Groups[2].Value; Details = $details }
}

# The jobs in these lines that began at this time or later. A job without an end has no Result.
function ConvertTo-Jobs([string[]]$Lines, [DateTime]$Since = [DateTime]::MinValue) {
    $jobs = New-Object System.Collections.Generic.List[object]
    $job = $null
    foreach ($text in $Lines) {
        $line = ConvertFrom-LogLine $text
        if ($null -eq $line) { continue }
        if ($line.What -eq 'job') {
            $job = [pscustomobject]@{
                Launcher = $line.Details['launcher']; Began = $line.Time; Ended = $null
                Steps = New-Object System.Collections.Generic.List[object]
                Failure = ''; Result = ''
            }
            if ($line.Time -ge $Since) { $jobs.Add($job) }
        } elseif ($null -eq $job) {
            continue
        } elseif ($line.What -eq 'step') {
            $job.Steps.Add([pscustomobject]@{ Name = $line.Details['step']; Time = $line.Time })
        } elseif ($line.What -eq 'failed') {
            $job.Failure = $line.Details['code']
        } elseif ($line.What -eq 'end') {
            $job.Ended = $line.Time
            $job.Result = $line.Details['result']
            $job = $null
        }
    }
    , $jobs.ToArray()
}

# The log does not name the kind of a job. It follows from the steps.
function Get-JobKind($Job) {
    $steps = @($Job.Steps | ForEach-Object { $_.Name })
    if ($Job.Result -eq 'Cancelled') { return 'cancelled' }
    if ($steps.Count -eq 0) { return 'other' }
    if ($steps[0] -eq 'GoingBack') { return 'put back' }
    if ($steps[0] -eq 'Starting') { return 'start' }
    if ($steps -contains 'WaitingForSignIn') {
        if ($steps -contains 'Confirming') { return 'refused' }
        return 'add'
    }
    if ($steps -contains 'WaitingForSignOut') { return 'add' }
    $rounds = @($steps | Where-Object { $_ -eq 'Writing' }).Count
    if ($rounds -gt 1 -or ($Job.Result -eq 'ok' -and $steps -contains 'GoingBack')) { return 'renewal' }
    'switch'
}

# How long the job was in these steps.
function Get-StepSeconds($Job, [string[]]$Names) {
    $sum = 0.0
    for ($i = 0; $i -lt $Job.Steps.Count; $i++) {
        $end = $Job.Ended
        if ($i + 1 -lt $Job.Steps.Count) { $end = $Job.Steps[$i + 1].Time }
        if ($null -ne $end -and $Names -contains $Job.Steps[$i].Name) {
            $sum += ($end - $Job.Steps[$i].Time).TotalSeconds
        }
    }
    $sum
}

function Format-Seconds([double]$Seconds) {
    $Seconds.ToString('0.0', [Globalization.CultureInfo]::InvariantCulture) + ' s'
}

function Format-Job($Job) {
    if ($null -eq $Job.Ended) { return "$($Job.Launcher): $(Get-JobKind $Job), without an end" }
    $all = Format-Seconds ($Job.Ended - $Job.Began).TotalSeconds
    $own = Format-Seconds (Get-StepSeconds $Job 'Checking', 'Saving', 'Writing')
    $closing = Format-Seconds (Get-StepSeconds $Job 'Closing')
    $result = $Job.Result
    if ($Job.Failure -and $Job.Failure -ne $Job.Result) { $result += ", because of $($Job.Failure)" }
    "$($Job.Launcher): $(Get-JobKind $Job), $result, $all (closing $closing, the app's own part $own)"
}

# How many jobs of this kind ended well.
function Get-GoodCount([object[]]$Jobs, [string]$Launcher, [string]$Kind) {
    @($Jobs | Where-Object {
        $_.Launcher -eq $Launcher -and (Get-JobKind $_) -eq $Kind -and
        ($_.Result -eq 'ok' -or $Kind -eq 'cancelled')
    }).Count
}

# The other lines of the log, such as something small that failed. Equal ones are counted.
function Get-Notices([string[]]$Lines, [DateTime]$Since) {
    $texts = foreach ($text in $Lines) {
        $line = ConvertFrom-LogLine $text
        if ($null -eq $line -or $line.Time -lt $Since -or 'job', 'step', 'failed', 'end' -contains $line.What) { continue }
        "$($line.What) $((@($line.Details.Keys | Sort-Object -Descending | ForEach-Object { "$($_) $($line.Details[$_])" })) -join ', ')"
    }
    @($texts | Group-Object | ForEach-Object { "In the log $($_.Count) times: $($_.Name)" })
}

function Test-JobsDone([object[]]$Jobs, [string]$Launcher, [hashtable]$Want) {
    foreach ($kind in $Want.Keys) {
        if ((Get-GoodCount $Jobs $Launcher $kind) -lt $Want[$kind]) { return $false }
    }
    $true
}

# How long the app waits for a sign of the account. At the end of it, the account is not confirmed.
function Get-ConfirmLimit([string]$Launcher) {
    if ($Launcher -eq 'Steam') { return 60 }
    if ($Launcher -eq 'Xbox') { return 30 }
    15
}

# ---------------------------------------------------------------------------------------------------
# What a step has found. The marks: ok, bad, open (not checked, and why) and info.

function New-Report {
    [pscustomobject]@{ Facts = New-Object System.Collections.Generic.List[object]; Sentence = '' }
}

function Add-Fact($Report, [string]$Mark, [string]$Text) {
    if ('ok', 'bad', 'open', 'info' -notcontains $Mark) { throw "not a mark: $Mark" }
    $Report.Facts.Add([pscustomobject]@{ Mark = $Mark; Text = $Text })
}

# Nothing counts as passed only because nobody has looked.
function Get-Verdict([object[]]$Facts) {
    $marks = @($Facts | ForEach-Object { $_.Mark })
    if ($marks -contains 'bad') { return 'did not work' }
    if ($marks -contains 'open' -or $marks -notcontains 'ok') { return 'not checked' }
    'passed'
}

# What the log says about the jobs of a step.
function Add-JobFacts($Report, [object[]]$Jobs, [string]$Launcher, [hashtable]$Want) {
    $Jobs = @($Jobs | Where-Object { $_.Launcher -eq $Launcher })
    foreach ($job in $Jobs) {
        Add-Fact $Report 'info' (Format-Job $job)
        if ((Get-JobKind $job) -ne 'switch' -or $job.Result -ne 'ok') { continue }
        if ((Get-StepSeconds $job 'Confirming') -ge (Get-ConfirmLimit $Launcher) - 0.5) {
            Add-Fact $Report 'open' 'The app did not see the account in time'
        }
        $own = Get-StepSeconds $job 'Checking', 'Saving', 'Writing'
        if ($Launcher -eq 'Steam' -and $own -ge 1) {
            Add-Fact $Report 'bad' "The app's own part took $(Format-Seconds $own). The limit is 1 s"
        }
        $all = ($job.Ended - $job.Began).TotalSeconds
        if ('Xbox', 'Microsoft Store' -contains $Launcher -and $all -gt 10) {
            Add-Fact $Report 'bad' "The switch took $(Format-Seconds $all). The limit is 10 s"
        }
    }
    foreach ($kind in @($Want.Keys | Sort-Object)) {
        $count = Get-GoodCount $Jobs $Launcher $kind
        $text = "In the log: $count of $($Want[$kind]) times `"$kind`" ended well"
        $failed = @($Jobs | Where-Object {
            (Get-JobKind $_) -eq 'refused' -or ($null -ne $_.Ended -and 'ok', 'Cancelled' -notcontains $_.Result)
        })
        if ($count -ge $Want[$kind]) { Add-Fact $Report 'ok' $text }
        elseif ($failed.Count -gt 0) { Add-Fact $Report 'bad' $text }
        else { Add-Fact $Report 'open' $text }
    }
}

# With this many days, the login that ends first has 19 left, and the app warns from 20 on.
function Get-DaysToMove([int]$DaysLeft) {
    [Math]::Max(0, $DaysLeft - 19)
}

# ---------------------------------------------------------------------------------------------------
# The launchers. Kind says where the launcher keeps its login. Look is what to try besides the switches.

function New-Launcher([string]$Key, [string]$Kind, [string[]]$Paths, [string]$Look, [string]$Name = $Key, [string]$Service = '') {
    [pscustomobject]@{ Key = $Key; Name = $Name; Kind = $Kind; Paths = $Paths; Look = $Look; Service = $Service }
}

# The paths are those of Platforms.json, and a second one for Epic, which its newer installers use.
# A path without a drive or variable is a package of the Store.
$Launchers = @(
    New-Launcher 'Albion Online' 'registry' '%ProgramFiles(x86)%\AlbionOnline\launcher\AlbionLauncher.exe' 'The second account is one that was never signed in on this PC.'
    New-Launcher 'Arena Breakout: Infinite' 'files' 'C:\Arena Breakout Infinite\launcher\arena_breakout_infinite_launcher.exe', 'C:\Program Files (x86)\Arena Breakout Infinite\launcher\arena_breakout_infinite_launcher.exe' 'The version from the website and the one from Steam both work. The folder launcher\Cache\TSF4G2 is below the folder with the program, and not beside it.'
    New-Launcher 'BattleNet' 'files' '%ProgramFiles(x86)%\Battle.net\Battle.net.exe' 'Add an account and press Cancel: the browser is still signed in. After a switch, only the right mail address is in the sign-in window. The name of the account is right.' 'Battle.net'
    New-Launcher 'Delta Force' 'files' 'C:\Delta Force\launcher\df_launcher_global.exe' 'The version from the website and the one from Steam both work. The folder launcher\Cache\TSF4G2 is below the folder with the program, and not beside it.'
    New-Launcher 'Discord' 'files' '%LocalAppData%\Discord\Update.exe' 'It closes from its window, and also if only its icon next to the clock is there, with another window in front. The name and the picture are right.'
    New-Launcher 'Discord Canary' 'files' '%LocalAppData%\DiscordCanary\Update.exe' 'The same as with Discord.'
    New-Launcher 'Discord PTB' 'files' '%LocalAppData%\DiscordPTB\Update.exe' 'The same as with Discord.'
    New-Launcher 'EA Desktop' 'files' '%ProgramFiles%\Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe' 'The name and the picture are right.' 'EA app' 'EABackgroundService.exe'
    New-Launcher 'Epic Games' 'credential' '%LocalAppData%\Epic Games\Launcher\EpicGamesLauncher.exe' 'Add an account and press Cancel. Do one switch while the PC has no internet. After that both logins still work.'
    New-Launcher 'Epic Games (Legacy)' 'registry' '%ProgramFiles(x86)%\Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe', '%ProgramFiles%\Epic Games\Launcher\Portal\Binaries\Win*\EpicGamesLauncher.exe' 'With both Epic launchers open, a switch in one leaves the other one open, with its EpicWebHelper.exe, and changes only its own accounts.'
    New-Launcher 'Escape from Tarkov' 'files' 'C:\Battlestate Games\BsgLauncher\BsgLauncher.exe' 'A switch works without the game.'
    New-Launcher 'GeForce Now' 'files' '%LocalAppData%\NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe' 'The name is right. In Task Manager, GeForceNOWContainer.exe ends too when RASwitcher closes the launcher.' 'GeForce NOW'
    New-Launcher 'GOG Galaxy' 'registry' '%ProgramFiles(x86)%\GOG Galaxy\GalaxyClient.exe' 'The picture of the account appears after a switch.' 'GOG Galaxy' 'GalaxyClientService.exe'
    New-Launcher 'Jagex' 'credential' '%ProgramFiles(x86)%\Jagex Launcher\JagexLauncher.exe' 'The login works after it was away.'
    New-Launcher 'Magic Arena' 'registry' '%ProgramFiles%\Wizards of the Coast\MTGA\MTGALauncher\MTGALauncher.exe' 'The launcher starts the game. A switch while only the launcher is open works.'
    New-Launcher 'Meta Horizon Link' 'files' '%ProgramFiles%\Meta Horizon\Support\oculus-client\Client.exe' 'A connected headset works after the switch. Oculus is nowhere in RASwitcher, also if the old program is still there.' 'Meta Horizon Link' 'OVRServiceLauncher.exe'
    New-Launcher 'OBS Studio' 'files' '%ProgramFiles%\obs-studio\bin\64bit\obs64.exe' 'Scenes and profiles come back. A new account begins with the scenes that are there.'
    New-Launcher 'Oculus' 'files' '%ProgramFiles%\Oculus\Support\oculus-client\OculusClient.exe' 'A connected headset works after the switch.' 'Oculus' 'OVRServiceLauncher.exe'
    New-Launcher 'Origin' 'files' '%ProgramFiles(x86)%\Origin\Origin.exe' 'The picture of the account appears after a switch.' 'Origin' 'OriginWebHelperService.exe'
    New-Launcher 'PS Remote Play' 'files' '%ProgramFiles(x86)%\Sony\PS Remote Play\RemotePlay.exe' 'Sign out inside the program, then switch: the saved login still works.'
    New-Launcher 'Riot Games' 'files' 'C:\Riot Games\Riot Client\RiotClientServices.exe' 'It works with League of Legends and with VALORANT, whose service Vanguard keeps running. The name and the picture are right.'
    New-Launcher 'Roblox' 'files' '%LocalAppData%\Roblox\Versions\*\RobloxPlayerBeta.exe', '%ProgramFiles(x86)%\Roblox\Versions\*\RobloxPlayerBeta.exe' 'It works with the player and with the app.'
    New-Launcher 'Rockstar' 'files' '%ProgramFiles%\Rockstar Games\Launcher\LauncherPatcher.exe' 'The name and the picture are right.' 'Rockstar' 'RockstarService.exe'
    New-Launcher 'Spotify (Windows Store)' 'Store app' 'SpotifyAB.SpotifyMusic' 'It closes from its window, and also if only its icon next to the clock is there, with another window in front.' 'Spotify'
    New-Launcher 'Telegram Desktop' 'files' '%AppData%\Telegram Desktop\Telegram.exe' 'It works with two accounts inside of one Telegram, and with Telegram in a folder of your own choice.'
    New-Launcher 'Ubisoft' 'files' '%ProgramFiles(x86)%\Ubisoft\Ubisoft Game launcher\upc.exe' 'Closing its window ends the program a little later. A game shows the right account. The name and the picture are right.' 'Ubisoft Connect' 'UplayService.exe'
    New-Launcher 'WhatsApp (Microsoft Store)' 'Store app' '5319275A.WhatsAppDesktop' 'The chats of the other account are not shown.' 'WhatsApp'
    New-Launcher 'Steam' 'Steam' '%ProgramFiles(x86)%\Steam\steam.exe' ''
    New-Launcher 'Xbox' 'Xbox' 'Microsoft.GamingApp' '' 'Xbox app'
    New-Launcher 'Microsoft Store' 'Store' 'Microsoft.WindowsStore' ''
)

# RASwitcher shows these only on the page Add launcher at first.
$HiddenAtFirst = 'Discord', 'Discord Canary', 'Discord PTB', 'GeForce Now', 'OBS Studio', 'PS Remote Play',
    'Spotify (Windows Store)', 'Telegram Desktop', 'WhatsApp (Microsoft Store)'

# For a launcher with this kind of login, the first one of these that is on the PC.
$Preferred = @{
    'files' = 'Riot Games', 'EA Desktop', 'Ubisoft', 'BattleNet', 'Rockstar', 'Roblox', 'Discord'
    'registry' = 'Albion Online', 'GOG Galaxy', 'Magic Arena', 'Epic Games (Legacy)'
    'credential' = 'Epic Games', 'Jagex'
    'Store app' = 'Spotify (Windows Store)', 'WhatsApp (Microsoft Store)'
}

function Get-Launcher([string]$Key) {
    $Launchers | Where-Object { $_.Key -eq $Key }
}

# Only asks whether the program is there.
function Test-Launcher($Launcher) {
    foreach ($path in $Launcher.Paths) {
        if ($path -notmatch '[\\%]') {
            if (Test-Package $path) { return $true }
        } elseif (Test-Path -Path ([Environment]::ExpandEnvironmentVariables($path))) {
            return $true
        }
    }
    $false
}

# The app shows Oculus only without the newer program.
function Get-FoundLaunchers {
    $found = @($Launchers | Where-Object { Test-Launcher $_ } | ForEach-Object { $_.Key })
    @($found | Where-Object { $_ -ne 'Oculus' -or $found -notcontains 'Meta Horizon Link' })
}

# The launchers of this kind that are on the PC, the best one for a test first.
function Get-LaunchersOfKind([string]$Kind, [string[]]$Found) {
    $all = @($Launchers | Where-Object { $_.Kind -eq $Kind } | ForEach-Object { $_.Key })
    $best = @($Preferred[$Kind])
    @(@($best) + @($all | Where-Object { $best -notcontains $_ }) | Where-Object { $Found -contains $_ })
}

# ---------------------------------------------------------------------------------------------------
# The steps. Do says what happens, and Ask are the questions afterwards. "Yes" is always the good answer.
# Run is a function of this script for the step, and Jobs are the jobs that the log has to show.

function New-Step {
    param(
        [string]$Id, [int]$Part, [string]$Title, [int]$Minutes, [int[]]$Checks = @(), [string]$Needs = '',
        [string]$SignIn = '', [string[]]$Do = @(), [string[]]$Ask = @(), [string]$Run = '',
        [string]$Launcher = '', [hashtable]$Jobs = @{}, [string]$Kind = ''
    )
    [pscustomobject]@{
        Number = 0; Id = $Id; Part = $Part; Title = $Title; Minutes = $Minutes; Checks = $Checks; Needs = $Needs
        SignIn = $SignIn; Do = $Do; Ask = $Ask; Run = $Run; Launcher = $Launcher; Jobs = $Jobs; Kind = $Kind
    }
}

$PartNames = @{
    1 = 'Must: what could lose a login or make the app useless'
    2 = 'Should: the other launchers, notifications, and how it looks'
    3 = 'Could: a second Windows account, a virtual machine, and rare cases'
}

function Get-Steps {
    $steps = @(Get-MustSteps) + @(Get-ShouldSteps) + @(Get-CouldSteps)
    for ($i = 0; $i -lt $steps.Count; $i++) { $steps[$i].Number = $i + 1 }
    $steps
}

function Get-MustSteps {
    New-Step 'install' 1 'Install the test version' 2 8 -Run 'Invoke-InstallStep' -Do @(
        'The script starts the installer of a test version with a lower number. A later step updates it to the version for users.'
        'Click through the installer. Take away the tick at "Open RASwitcher" on its last page.'
    ) -Ask 'Did the installer work without the question of Windows for administrator rights?'
    New-Step 'start' 1 'First start' 1 3, 10 'app' -Run 'Invoke-StartStep' -Do @(
        'The script opens RASwitcher and measures how long that takes. The limit is 2 seconds.'
        'Then it shows which launchers it has found itself.'
        'Do not press a button "Update to ..." yet. That comes in a later step.'
        'With the settings of a new installation there is no daily task yet. The script checks that.'
    ) -Ask @(
        'Are all these launchers in RASwitcher, on the left or on the page "Add launcher"?'
        'Does RASwitcher show the right signed-in account for each launcher that you know?'
    )
    New-Step 'steam-switch' 1 'Steam: switch to the other account and back' 3 1, 10 'launcher:Steam' 'Steam' -Do @(
        'Choose Steam in RASwitcher and switch to another account.'
        'Wait until Steam is open, and then switch back to the first account.'
    ) -Ask @(
        'Did Steam open with the right account both times, without a password?'
    ) -Launcher 'Steam' -Jobs @{ 'switch' = 2 }
    New-Step 'steam-cancel' 1 'Steam: add an account and cancel it' 1 1 'launcher:Steam' 'Steam' -Do @(
        'Press "Add account" for Steam. When Steam shows its sign-in window, press "Cancel" in RASwitcher.'
    ) -Ask @(
        'Is Steam open again with the account from before, without a password?'
    ) -Launcher 'Steam' -Jobs @{ 'cancelled' = 1 }
    New-Step 'steam-renew' 1 'Steam: the warning, and a renewal from its button' 5 4 'launcher:Steam' 'Steam' -Run 'Invoke-RenewStep' -Do @(
        'The warning is off at first. The script asks you to turn it on in Settings, and at the end to turn it off again.'
        'The script asks for the smallest number of days in the column "Login lasts".'
        'Then it lets the daily check of the app believe that the login ends soon. Only this one start of the app gets the changed days.'
        'Windows shows a notification. Press its button "Renew now" (or "Renew both", "Renew all").'
        'Steam opens for about 30 seconds as each account and then goes back.'
    ) -Ask 'Is Steam signed in to the account from before?'
    foreach ($kind in 'files', 'registry', 'credential', 'Store app') {
        $where = @{
            'files' = 'in files'; 'registry' = 'in the registry'
            'credential' = "in Windows' credentials"; 'Store app' = 'as an app from the Microsoft Store'
        }[$kind]
        New-Step "kind-$($kind.ToLower().Replace(' ', '-'))" 1 "A launcher with its login $where" 4 3 "kind:$kind" 'this launcher' -Do @(
            'Choose the launcher in RASwitcher, press "Add account" and sign in with your second account. If two accounts are there already, leave this out.'
            'Switch to the first account, then to the second one, and then to the first one again.'
        ) -Ask @(
            'Did the launcher open with the right account each time, without a password?'
        ) -Kind $kind -Jobs @{ 'switch' = 3 }
    }
    New-Step 'crash' 1 'RASwitcher is ended in the middle of a switch' 2 2 'app' 'the launcher of this step' -Run 'Invoke-CrashStep' -Do @(
        'The script takes a launcher from an earlier step and starts RASwitcher so that it waits in the middle of a switch.'
        'Switch to the other account. The script ends RASwitcher at the worst moment and starts it again.'
        'RASwitcher then has to put the account from before back by itself. The launcher stays closed.'
    ) -Ask @(
        'Did RASwitcher say that the last switch was interrupted, and that you are signed in to the account from before?'
        'Open the launcher yourself. Is the account from before signed in, without a password?'
    )
    New-Step 'remove' 1 'Remove an account' 1 3 'app' 'the removed account' -Do @(
        'Choose an account that is not signed in and that may be signed out. If you have none, skip this step.'
        'Press "Change", then "Remove account", and read the question. Press "Remove".'
    ) -Ask @(
        'Did the question say what happens to this login?'
        'Is the account gone from the list, and are all other accounts still there?'
    )
    foreach ($key in 'Xbox', 'Microsoft Store') {
        $name = (Get-Launcher $key).Name
        $other = 'Microsoft Store'
        $open = 'Leave the Microsoft Store closed.'
        if ($key -eq 'Microsoft Store') { $other = 'Xbox app'; $open = 'Open the Xbox app first, and leave it open.' }
        New-Step "ms-$($key.ToLower().Replace('microsoft ', ''))" 1 "$($name): switch there and back" 3 5, 3 "launcher:$key" 'your Microsoft accounts' -Do @(
            "Note which account the $name has now, and which one the $other has. $open"
            "Choose $name in RASwitcher, press `"Add account`" and add your second Microsoft account."
            'Switch to the first account, then to the second one, and then to the first one again.'
            'If Windows asks for administrator rights, press Yes.'
        ) -Ask @(
            "Did the $name show the right account each time, without a password?"
            "Does the $other still have the same account as before, also after you open it once more?"
        ) -Launcher $key -Jobs @{ 'switch' = 3 }
    }
    New-Step 'import' 1 'Import an account from TcNo' 3 6 'tcno' 'the imported account' -Run 'Invoke-ImportStep' -Do @(
        'Close TcNo Account Switcher. The script notes the sizes and times of the files in its folder. It does not open them.'
        'In RASwitcher, open Settings and press "Import". Choose one account or more and press "Import 1 account".'
        'Switch to an imported account, and then back.'
    ) -Ask 'Did the launcher open with the imported account, without a new sign-in?'
    New-Step 'update' 1 'Update from a server on this PC' 3 7 'testversion' -Run 'Invoke-UpdateStep' -Do @(
        'The script is the server. First it hands out a damaged file, which RASwitcher has to refuse.'
        'Then it hands out the right file. RASwitcher installs it, closes and opens again by itself.'
    ) -Ask @(
        'Does RASwitcher say that it now has the new version?'
        'Are all your accounts still in RASwitcher?'
    )
    New-Step 'uninstall' 1 'Uninstall, keep the accounts, and install again' 3 8 'app' -Run 'Invoke-UninstallStep' -Do @(
        'With Steam on this PC, the script first asks you to turn on the warning in Settings. Then there is a daily task that has to go.'
        'The script starts the uninstaller in a way that asks nothing and always keeps your saved accounts.'
        'Then the script looks for leftovers and starts the installer of the version for users.'
    ) -Ask 'Are all your accounts in RASwitcher again?'
    New-Step 'measure' 1 'RAM and CPU time of the open window' 6 10 'app' -Run 'Invoke-MeasureStep' -Do @(
        'The script opens RASwitcher, and a second window with 30 made-up accounts. For 5 minutes nobody touches the PC. A minute in which somebody does is not counted.'
        'The limits are 30 MB of RAM and 0.1 seconds of CPU time.'
    )
    New-Step 'back' 1 'Is everything signed in as before?' 1 3 'app' -Run 'Invoke-BackStep' -Do @(
        'The script asks for each launcher of this part whether the account from before the tests is signed in again.'
        'If not, switch to it in RASwitcher now, or sign in once.'
    )
}

function Get-ShouldSteps {
    New-Step 'steam-ten' 2 'Steam: ten switches in a row' 5 1, 10 'launcher:Steam' 'Steam' -Do @(
        'Switch between two Steam accounts ten times. Wait each time until Steam is open.'
    ) -Ask 'Did Steam open with the right account every time, without a password?' -Launcher 'Steam' -Jobs @{ 'switch' = 10 }
    New-Step 'steam-game' 2 'Steam: a switch while a game runs' 3 1 'launcher:Steam' 'Steam' -Do @(
        'Start a small Steam game without anti-cheat and without anything unsaved. Then try to switch in RASwitcher.'
        'RASwitcher says "A game is running". Press "Cancel": nothing may change. Switch once more and press "Switch anyway".'
        'Afterwards switch back to the first account.'
    ) -Ask @(
        'Did nothing change after "Cancel"?'
        'Did "Switch anyway" close the game and switch the account?'
    ) -Launcher 'Steam' -Jobs @{ 'switch' = 2 }
    New-Step 'steam-admin' 2 'Steam runs as administrator' 4 1 'launcher:Steam' 'Steam' -Do @(
        'Close Steam. Right-click its shortcut and choose "Run as administrator".'
        'Try to switch, press "Restart as administrator", and answer No to the question of Windows. Nothing may change.'
        'Do the same again and answer Yes. Then switch back to the first account.'
    ) -Ask @(
        'Did nothing change after No?'
        'After Yes, did the switch work, and is a normal copy of RASwitcher with its icon there again?'
        'Task Manager, Details, column "Elevated": is it "No" for steam.exe and for raswitcher.exe?'
    ) -Launcher 'Steam'
    New-Step 'steam-tray' 2 'Steam and others with only an icon close by themselves' 2 1 'launcher:Steam' 'Steam' -Do @(
        'Close the window of Steam, so that only its icon next to the clock is left. Then switch there and back.'
        'If you have another launcher with such an icon, do the same with it.'
    ) -Ask @(
        'Did it close within 5 seconds, and did no other window flash up?'
        'Did Steam start only once after each switch?'
    ) -Launcher 'Steam' -Jobs @{ 'switch' = 2 }
    New-Step 'steam-remove' 2 'Steam: remove an account while Steam runs, and while it is closed' 4 1 'launcher:Steam' 'the removed Steam accounts' -Do @(
        'You need two Steam accounts that may be signed out. If you have none, skip this step.'
        'Remove one of them in RASwitcher while Steam runs, and the other one while Steam is closed. Then start Steam and close it.'
    ) -Ask 'Did both stay away, in RASwitcher and in the sign-in window of Steam?'
    New-Step 'steam-own' 2 'Steam: change the account in its own window' 3 1 'launcher:Steam' 'Steam' -Do @(
        'In the menu of Steam, choose "Change Account" and take another account. Then open the window of RASwitcher.'
    ) -Ask @(
        'Does RASwitcher show the right account as signed in?'
        'Do the pictures of the Steam accounts appear in RASwitcher?'
    )
    New-Step 'steam-menu' 2 'Steam: the menu of an account' 6 1 'launcher:Steam' 'Steam' -Do @(
        'Right-click an account that is not signed in and choose "Invisible". When Steam is open, look at your status in the list of friends.'
        'Right-click the other account and choose "Switch in offline mode". After that, switch to the first account with the normal button.'
        'Right-click the other account, choose "Switch and start a game" and take a small game without anti-cheat. Close the game and switch back.'
    ) -Ask @(
        'Were you invisible from the start, and never online for a moment?'
        'Did Steam start in offline mode without a question, and was it online again after the normal switch?'
        'Were all installed games in the list, and did the game start by itself with the right account?'
    ) -Launcher 'Steam' -Jobs @{ 'switch' = 5 }
    New-Step 'steam-wallpaper' 2 'Steam and Discord while Wallpaper Engine runs' 2 1, 3 'launcher:Steam' 'Steam' -Do @(
        'This needs Wallpaper Engine. If you do not have it, skip this step. Close all games.'
        'Close Wallpaper Engine and start it from the library of Steam. If Windows has started it, it does not end with Steam, and RASwitcher asks nothing.'
        'Switch Discord there and back, if you have it. Then try to switch Steam, and press "Switch anyway".'
    ) -Ask @(
        'Did the switch of Discord ask nothing about a game?'
        'Did the question before the switch of Steam name Wallpaper Engine?'
    ) -Launcher 'Steam' -Jobs @{ 'switch' = 1 }
    foreach ($key in 'Steam', 'Epic Games', 'Xbox', 'Microsoft Store') {
        $name = (Get-Launcher $key).Name
        New-Step "crash-$($key.ToLower().Replace(' ', '-'))" 2 "$($name): RASwitcher is ended in the middle of a switch" 2 2 "launcher:$key" $name -Run 'Invoke-CrashStep' -Launcher $key -Do @(
            'The same as the crash in part 1, if it was done with another launcher there.'
        ) -Ask @(
            'Did RASwitcher put the account from before back?'
            "Open the $name yourself. Is the account from before signed in, without a password?"
        )
    }
    foreach ($key in 'Xbox', 'Microsoft Store') {
        $name = (Get-Launcher $key).Name
        New-Step "five-$($key.ToLower().Replace('microsoft ', ''))" 2 "$($name): five switches in each direction" 4 5 "launcher:$key" 'your Microsoft accounts' -Do @(
            "Switch the $name ten times between two accounts."
        ) -Ask @(
            "Did the $name show the right account every time?"
            'Open the other one of the two apps. Does it still have its account?'
            'Was an open Xbox app open again after each switch?'
        ) -Launcher $key -Jobs @{ 'switch' = 10 }
    }
    New-Step 'xbox-cancel' 2 'Xbox app: add an account and cancel it' 2 5 'launcher:Xbox' 'your Microsoft accounts' -Do @(
        'Press "Add account" for the Xbox app. RASwitcher signs the Xbox app out by itself.'
        'When the Xbox app asks for a sign-in, press "Cancel" in RASwitcher.'
    ) -Ask @(
        'Did the display say what happens, from closing the app to the sign-in?'
        'Is the Xbox app open again with the account from before, without a password?'
        'Does the Microsoft Store still have the same account as before?'
    ) -Launcher 'Xbox' -Jobs @{ 'cancelled' = 1 }
    New-Step 'xbox-own' 2 'Xbox app: change the account in its own window' 3 5 'launcher:Xbox' 'your Microsoft accounts' -Do @(
        'Sign out in the Xbox app and sign in with your second account. Look at the Microsoft Store. Then do the same the other way round, and go back to the accounts from before.'
    ) -Ask @(
        'Did the account of the Microsoft Store stay the same?'
        'Did the account of the Xbox app stay the same when you changed the one of the Store?'
        'Does RASwitcher show the right accounts for both?'
    )
    New-Step 'packages' 2 'Programs of the Xbox app and the Microsoft Store' 1 5 'launcher:Xbox' -Run 'Invoke-PackageStep' -Do @(
        'Open the Xbox app and the Microsoft Store. The script writes down the names of their programs.'
    )
    foreach ($launcher in @($Launchers | Where-Object { 'files', 'registry', 'credential', 'Store app' -contains $_.Kind })) {
        $id = 'launcher-' + ($launcher.Key.ToLower() -replace '[^a-z0-9]+', '-').Trim('-')
        New-Step $id 2 $launcher.Name 6 3 "launcher:$($launcher.Key)" $launcher.Name -Do @(
            'Add your second account, if it is not there yet. Switch to the first account, to the second one, and to the first one again. Give the second account a label with F2.'
            "Look at this: $($launcher.Look)"
        ) -Ask @(
            'Did the launcher open with the right account each time, without a password?'
            'Is the other thing to look at right, as far as you could try it?'
        ) -Launcher $launcher.Key -Jobs @{ 'switch' = 3 }
    }
    New-Step 'toast-example' 2 'Notification: the example in Settings' 1 4 'app' -Do @(
        $WarnFirst
        'In Settings, press "Show an example". Press its button. Show it once more and press "Later". Show it twice in a row.'
    ) -Ask @(
        'Did the button only open the window, and did "Later" only close the notification?'
        'Did the second example take the place of the first one in the notification center (Win+N)?'
        'Is the text complete, with the name and the icon of RASwitcher?'
    )
    New-Step 'toast-real' 2 'Notification: a real one, with a special name' 5 4 'launcher:Steam' 'Steam' -Run 'Invoke-NotifyStep' -Do @(
        'The script asks you to turn on the warning in Settings, and at the end to turn it off again.'
        'Give the Steam account that ends first a long label with < & " and an emoji. The script shows the notification for it.'
        'Click on the text of the notification, and not on its button. RASwitcher opens.'
    ) -Ask @(
        'Does the notification show the label correctly, and the picture of the account?'
        'Did the click only open the window, without a renewal?'
    )
    New-Step 'away' 2 "While you're away: a locked PC renews by itself" 6 4 'launcher:Steam' 'Steam' -Do @(
        'This needs a Steam login with fewer than 60 days left. If you have none, skip this step.'
        "In Settings, choose `"While you're away`" for `"Renew automatically`". Close all games and lock the PC with Win+L."
        'The daily check starts at 12:00, 16:00 and 20:00. A renewal begins within a minute while the PC is locked. Come back in the middle of it.'
        'At the end, choose "Off" for "Renew automatically" again if it was off before.'
    ) -Ask @(
        'Is the account from before signed in to Steam?'
        'Does RASwitcher show more days for the renewed login? (If you came back early, "I cannot tell".)'
    )
    New-Step 'look' 2 'Looks: corners, icon, names and pictures' 3 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'The script opens a window with 30 made-up accounts. Maximize it, restore it, and pull it to an edge of the screen.'
    ) -Ask @(
        'Are the corners round on Windows 11 (square on Windows 10), also after maximize and restore?'
        'Is the icon sharp in the taskbar, in Alt+Tab and in Explorer?'
        'Are Arabic, Chinese and Japanese names and emoji shown correctly?'
        'Do all pages look like the pictures that you know from the design?'
    )
    New-Step 'scale' 2 'Looks: scales of the screen' 3 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'In the display settings of Windows, choose 100%, 150% and 200%, one after the other. With two screens, move the window between them.'
        'Choose the scale from before again.'
    ) -Ask 'Were text and pictures sharp each time, and was everything inside of the window?'
    New-Step 'keyboard' 2 'Everything with the keyboard' 5 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'Do not use the mouse. Use Tab, the arrow keys, Enter, Escape, F2 for the label, and typing for the search.'
        'F9 shows the next message of the app, and Shift+F9 the one before. Read a few of them.'
    ) -Ask @(
        'Could you switch, add, cancel, change a label, remove an account and open each page?'
        'Could you always see which button has the keyboard?'
        'Were the messages easy to understand?'
    )
    New-Step 'pages' 2 'The pages in the smallest window' 5 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'Make the window as small as it can be. Open "Stats", "Add launcher", "Settings", the import page, and "Add account" in Microsoft Store.'
        'Stats: press "Clear". Turn the stats off and on in Settings. Add launcher: turn launchers on and off, and try to turn off the last one.'
        'Import: tick accounts, look at the number on the button, and import. Microsoft Store: add an account that Windows knows, then "Cancel".'
    ) -Ask @(
        'Could you scroll to everything, and was no text cut off?'
        'Did "Clear" ask first, and could the last launcher not be turned off?'
        'Did the import page show "Already here", "Needs a new sign-in" and the right number on its button?'
        'Did the page with the Microsoft accounts show "Already here" or "Add" for each account?'
    )
    New-Step 'animations' 2 'Animations turned off in Windows' 2 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'In Windows Settings, Accessibility, Visual effects, turn "Animation effects" off. Switch an account in the made-up window.'
        'Turn the animations on again afterwards, if they were on.'
    ) -Ask 'Did the dots and bars of the display jump to their new state, without moving?'
    New-Step 'return' 2 'Coming back to the window' 1 9 'app' -Do @(
        'Open a launcher and RASwitcher. Go to another window and come back to RASwitcher a few times.'
    ) -Ask 'Did the window react at once each time, with the right signed-in account?'
    New-Step 'dialogs' 2 'Choosing a picture and a program' 2 9 'app' -Do @(
        'Press "Change" for an account, choose a picture, save it, and take it away again. On "Add launcher", press "Choose program" and then "Cancel".'
    ) -Ask @(
        'Did the window of Windows open above RASwitcher each time, and did RASwitcher go on working behind it?'
        'Did your picture appear, and the old one come back?'
    )
    New-Step 'tray' 2 'The icon next to the clock' 3 9 'app' 'the launcher of this step' -Do @(
        'Close the window. Right-click the icon next to the clock and switch an account in its menu, and then back.'
        'In Task Manager, restart "Windows Explorer". Then click the icon.'
    ) -Ask @(
        'Did the menu show the accounts used last, also with an & or a long name?'
        'Did the switch work without the window?'
        'Did the icon come back after the restart of Explorer, and did the click open the window?'
    )
    New-Step 'twice' 2 'Start RASwitcher twice' 1 9 'app' -Do @(
        'Minimize RASwitcher and start it from the Start menu. Then close its window and start it once more.'
    ) -Ask 'Did the window come to the front each time, with only one icon next to the clock?'
    New-Step 'autostart' 2 'Start with Windows' 4 8 'app' -Do @(
        'Turn on "Start with Windows" in Settings, sign out of Windows and sign in again. Start test.cmd again afterwards.'
        'Turn it off in Task Manager, "Startup apps", and look at the switch in Settings. Turn it off in Settings.'
    ) -Ask @(
        'Was only the icon there after the sign-in to Windows, without a window?'
        'Did the setting still work after you had turned it off in Task Manager?'
    )
    New-Step 'endtree' 2 'Task Manager ends RASwitcher with "End process tree"' 1 2 'app' -Do @(
        'Open a launcher through RASwitcher with a switch. In Task Manager, Details, right-click raswitcher.exe and choose "End process tree".'
        'Start RASwitcher again, and switch back if needed.'
    ) -Ask 'Did the launcher stay open?'
    New-Step 'quit' 2 'Quit during a switch' 2 2 'app' 'the launcher of this step' -Run 'Invoke-QuitStep' -Do @(
        'Switch any launcher to another account. The script asks RASwitcher to end in the middle of the switch.'
        'RASwitcher may end only after the switch. Then the script opens it again, and you switch back.'
    ) -Ask 'Did the launcher open with the right account both times, without a password?'
    New-Step 'screen' 2 'A full-screen game, a borderless game and a maximized window' 4 1 'launcher:Steam' 'Steam' -Do @(
        'Start a game without anti-cheat in full screen, press Alt+Tab, and try to switch Steam. Do the same with a borderless game. Press "Cancel" each time.'
        'Then maximize a browser and switch there and back.'
    ) -Ask @(
        'Did RASwitcher ask before it did something, both with the full-screen game and with the borderless one?'
        'Did it not ask because of the maximized browser?'
    )
    New-Step 'pictures' 2 'Pictures from the internet' 2 3 'app' -Do @(
        'Look at an account of Riot, Ubisoft Connect, Discord or Rockstar in RASwitcher. Turn the internet off, quit RASwitcher and open it again. Turn the internet on again.'
    ) -Ask @(
        'Did the picture appear a few seconds after the window opened?'
        'Was it still there without internet?'
    )
}

function Get-CouldSteps {
    New-Step 'narrator' 3 'Narrator reads the window' 10 9 'demo' -Run 'Invoke-DemoStep' -Do @(
        'Start Narrator with Ctrl+Win+Enter. Go through the accounts, all pages, a switch and a message (F9) with the keyboard.'
    ) -Ask @(
        'Did Narrator read the name of every button, and the accounts with their dates?'
        'Did it read the steps of a switch?'
        'Were the pages Stats, Add launcher, Microsoft accounts and Import from TcNo read completely?'
    )
    New-Step 'windows10' 3 'Windows 10 in a virtual machine' 20 5, 9 'app' -Do @(
        'Do the steps for the Xbox app, the Microsoft Store and the looks on Windows 10, version 22H2.'
    ) -Ask 'Did everything work there, with square corners?'
    New-Step 'standard' 3 'A second Windows account without administrator rights' 20 8, 4 'app' -Do @(
        'Sign in to another Windows account that has no administrator rights and no accounts in RASwitcher. Do this whole step there, and never in your own Windows account.'
        'Install RASwitcher there with the installer that has the higher number, from the folder "files". Open it and turn off "Keep usage stats" in Settings.'
        'Uninstall it in the Settings of Windows, Apps. It asks "Delete your saved accounts and settings?". Answer No, install it again and look at the setting. Then uninstall it once more, answer Yes, and install it again.'
        'With a Steam account there, turn on "Warn me ... days before a login ends" in Settings. Look at 12:00, 16:00 or 20:00 whether "RASwitcher login check" has run in the Task Scheduler.'
    ) -Ask @(
        'Did it work without the question of Windows for administrator rights?'
        'After No, was "Keep usage stats" still off, and after Yes, was it on again?'
        'Did the daily task run there?'
    )
    New-Step 'other-user' 3 'A launcher that is open in another Windows account' 10 3 'app' 'the launcher of this step' -Do @(
        'Open a launcher in a second Windows account, and leave that account signed in. Try to switch this launcher in the first one.'
        'Start a switch in the second account, and try one in the first account at the same time.'
    ) -Ask @(
        'Did the launcher in the other account stay open, and did RASwitcher say why it did nothing?'
        'Did it say that it is busy in the other account?'
    )
    New-Step 'other-admin' 3 'Restart as administrator with the password of another Windows account' 10 3 'app' 'the launcher of this step' -Do @(
        'In a Windows account without administrator rights, run a launcher as administrator and try to switch it. Press "Restart as administrator" and type the password of the other account.'
        'Do the same once more while Explorer is ended in Task Manager. Afterwards start Explorer again with "Run new task", explorer.exe.'
    ) -Ask @(
        'Did nothing change for the wrong Windows user?'
        'Did the launcher never start with administrator rights or for the other user?'
    )
    New-Step 'elevated' 3 'RASwitcher itself runs as administrator' 5 3 'app' 'the launcher of this step' -Do @(
        'Quit RASwitcher and start it as administrator. Switch a launcher there and back. Look at Task Manager, Details, column "Elevated".'
        'End Explorer in Task Manager and switch once more. Then start Explorer again with "Run new task", explorer.exe.'
    ) -Ask @(
        'Was the launcher not elevated?'
        'Without Explorer, did the launcher not start at all?'
    )
    New-Step 'late-yes' 3 'The question for administrator rights stays open for a long time' 4 3 'launcher:Steam' 'Steam' -Do @(
        'Run Steam as administrator and switch. Press "Restart as administrator", wait almost 2 minutes at the question of Windows, and then press Yes.'
    ) -Ask 'Did RASwitcher start normally and do nothing, with the login as before?'
    New-Step 'needs-admin' 3 'A launcher that always needs administrator rights' 3 3 'app' 'the launcher of this step' -Do @(
        'If one of your launchers asks for administrator rights at each start, switch it. Answer No once, and Yes once.'
    ) -Ask 'Did Yes start it, and did RASwitcher say after No that Windows did not allow it?'
    New-Step 'services' 3 'Services with and without administrator rights' 5 3 'app' 'the launcher of this step' -Do @(
        'Switch a launcher with a service (EA app, GOG Galaxy, Meta Horizon Link, Rockstar, Ubisoft Connect), once normally and once with RASwitcher as administrator.'
    ) -Ask 'Did the launcher work afterwards both times?'
    New-Step 'registry-empty' 3 'Empty and missing registry values' 5 3 'launcher:Albion Online' 'Albion Online' -Do @(
        'Look at the values of Albion Online in regedit before and after a switch there and back. Do not write them down.'
    ) -Ask 'Is a value that was empty still empty, and is one that was missing still missing?'
    New-Step 'steam-forget' 3 'Steam: without "Remember me"' 6 1, 4 'launcher:Steam' 'this Steam account' -Do @(
        'You need a Steam account that may be signed out. Add it in RASwitcher and sign in without "Remember me". Then add it again with "Remember me".'
        'Switch away from it and back each time.'
    ) -Ask @(
        'Without "Remember me", did RASwitcher say that the login lasts only 30 days, or ask for a new sign-in at the next switch?'
        'With "Remember me", did it show a number of days after the next start of Steam?'
    )
    New-Step 'steam-refused' 3 'Steam: a login that Steam refuses' 6 1, 4 'launcher:Steam' 'this Steam account' -Do @(
        $WarnFirst
        'On the web page of Steam, sign one account out on all devices. It has to be one that may be signed out. Then switch to it in RASwitcher, and renew it from a warning.'
        'If a warning and "needs a new sign-in" come on the same day, look at the notification center.'
    ) -Ask @(
        'Did RASwitcher say that this account needs a new sign-in, and could you go back to the other one?'
        'Did Steam show no window during the renewal?'
        'Did both notifications stay next to each other?'
    )
    New-Step 'steam-update' 3 'Steam: a switch while Steam updates itself' 5 1 'launcher:Steam' 'Steam' -Do @(
        'When Steam loads an update of itself, try to switch.'
    ) -Ask 'Did RASwitcher wait for the update and then go on by itself?'
    New-Step 'steam-files' 3 'Steam: names of its own files' 2 1 'launcher:Steam' -Do @(
        'Open the folder of Steam in Explorer. Look into "logs" and into "config\avatarcache". Write no names down.'
    ) -Ask @(
        'Is there a file "connection_log.previous.txt" in "logs", if the log was full once?'
        'Are the pictures in "avatarcache" named with a number of 17 digits and ".png"?'
    )
    New-Step 'renew-long' 3 'Steam: renew a login with 60 days or more' 4 4 'launcher:Steam' 'Steam' -Do @(
        'If the renewal in part 1 was done with such a login, look at its days now.'
    ) -Ask 'Did RASwitcher say that Steam did not renew it, and are the days as before?'
    New-Step 'renew-return' 3 'Coming back during an automatic renewal' 5 4 'launcher:Steam' 'Steam' -Do @(
        "With `"While you're away`" and a login with fewer than 60 days left, leave the PC unlocked for more than 5 minutes at 12:00, 16:00 or 20:00. Touch the mouse when Steam opens."
        'At the end, choose "Off" for "Renew automatically" again if it was off before.'
    ) -Ask 'Did the renewal end after the current account, with the account from before signed in again?'
    New-Step 'quit-check' 3 '"Quit completely" while a check waits, and during a renewal' 5 4 'launcher:Steam' 'Steam' -Do @(
        "In Settings, choose `"Quit completely`" for `"When I close this window`" and `"While you're away`" for `"Renew automatically`". You need a login with fewer than 60 days left."
        'After 12:00, 16:00 or 20:00 the check waits until nobody uses the PC. Close the window of RASwitcher then, and look for raswitcher.exe in Task Manager, Details.'
        'Close the window once more while Steam is open for a renewal. At the end, set both settings back.'
    ) -Ask @(
        'While the check waited, did RASwitcher end at once?'
        'During the renewal, did it end only after the account from before was signed in to Steam again?'
    )
    New-Step 'renew-admin' 3 'Renew from the notification while Steam runs as administrator' 5 4 'launcher:Steam' 'Steam' -Do @(
        $WarnFirst
        'Run Steam as administrator, and press "Renew now" in a warning. Agree to the restart as administrator.'
    ) -Ask 'Did the renewal run, and does Steam run without administrator rights afterwards?'
    New-Step 'task-times' 3 'The daily task on normal days' 5 4 'launcher:Steam' -Do @(
        'In Settings, turn on "Warn me ... days before a login ends" for these days. Turn it off again at the end if it was off before.'
        'Look at "RASwitcher login check" in the Task Scheduler after a few days: at 12:00, 16:00 and 20:00, after the PC was off at 12:00, with a locked screen, on battery, and right after the sign-in to Windows.'
    ) -Ask @(
        'Did it run each time, or as soon as the PC was on again?'
        'If a login was due, did the notification come within 10 minutes after the sign-in to Windows?'
        'After "Later", did it come again on the next day?'
        'Does the button of an old notification only open the window?'
    )
    New-Step 'xbox-game' 3 'Xbox: a running game and a running installation' 10 5 'launcher:Xbox' 'your Microsoft accounts' -Do @(
        'A switch restarts the service of Xbox games. This can break an installation, so use a small game that you can install again.'
        'Try to switch the Xbox app while an Xbox game runs, and then while a game is installed.'
    ) -Ask @(
        'Did RASwitcher refuse the switch while the game was running?'
        'Did the installation go on after the switch?'
    )
    New-Step 'tcno-more' 3 'Import: more kinds of TcNo' 10 6 'tcno' 'the imported accounts' -Do @(
        'Import while the window of TcNo is open. Import a large login, such as one of Discord, and move the window during the copy.'
        'Turn on the encryption of saved accounts in TcNo and open the import page. Turn it off and import.'
        'With "Choose folder", take the folder of a portable TcNo and the one of the last C# version.'
    ) -Ask @(
        'Did the accounts come each time, and does TcNo work as before?'
        'Did the page say that TcNo has encrypted its accounts, and remind you of the encryption after the import?'
        'Could the window be moved during the copy, and did the seconds go on?'
        'Did the folder of the portable TcNo and the one of the C# version work?'
        'Did the pictures of the accounts come along, without the default pictures of TcNo?'
    )
    New-Step 'update-rare' 3 'Update: when something is in the way' 10 7 'app' -Do @(
        'Install the test version again from the folder "files", and start this update by hand as in part 1. Hold raswitcher.exe with a second Windows account that runs it, so that the installer cannot replace it.'
        'Another time, end RASwitcher in Task Manager while the installer waits. At the end, install the version for users again.'
    ) -Ask @(
        'Did the installer say after 3 minutes that RASwitcher is still busy, without changing anything?'
        'Did the installer go on when RASwitcher was ended?'
        'Did Microsoft Defender not stand in the way?'
    )
    New-Step 'update-real' 3 'Update from the real GitHub' 3 7 'app' -Do @(
        'After the first public release, install an older version and wait for the button "Update to ...". A window that stays open shows it a day later, when you come back to it.'
    ) -Ask 'Did the button come by itself, and did the update work?'
    New-Step 'proxy' 3 'Behind a proxy, and with a slow connection' 5 3 'app' -Do @(
        'With a proxy in the settings of Windows, look at the pictures of accounts. With a slow connection, close the window while a picture loads and look at raswitcher.exe in Resource Monitor.'
    ) -Ask @(
        'Did the pictures come through the proxy?'
        'Did the connection end within 10 seconds, and did no new one follow?'
    )
    New-Step 'sleep' 3 'The PC stays awake during a job' 3 3 'app' 'the launcher of this step' -Do @(
        'Press "Add account" in RASwitcher and wait. In a terminal with administrator rights, run "powercfg /requests". Then press "Cancel" and run it again.'
    ) -Ask 'Was raswitcher.exe in the list during the job, and gone afterwards?'
    New-Step 'second-screen' 3 'The window was on a screen that is gone' 2 9 'app' -Do @(
        'Move RASwitcher to a second screen, close the window, unplug the screen, and open the window again.'
    ) -Ask 'Can you reach the whole window?'
}

# The steps as Markdown for TESTS.md.
function Format-StepList {
    $lines = New-Object System.Collections.Generic.List[string]
    $steps = @(Get-Steps)
    foreach ($part in 1, 2, 3) {
        $these = @($steps | Where-Object { $_.Part -eq $part })
        $lines.Add("## Part $part. $($PartNames[$part])")
        $lines.Add('')
        foreach ($step in $these) {
            $checks = ''
            if ($step.Checks.Count -gt 0) { $checks = ", check $($step.Checks -join ' and ')" }
            $lines.Add("### $($step.Number). $($step.Title)")
            $lines.Add('')
            $lines.Add("About $($step.Minutes) min$checks.")
            $lines.Add('')
            foreach ($text in $step.Do) { $lines.Add("- $text") }
            foreach ($text in $step.Ask) { $lines.Add("- [ ] $text") }
            $lines.Add('')
        }
    }
    $lines.Add('## Where the numbered checks of the design are')
    $lines.Add('')
    $lines.Add('| Check | Steps |')
    $lines.Add('| --- | --- |')
    foreach ($check in 1..10) {
        $numbers = @($steps | Where-Object { $_.Checks -contains $check } | ForEach-Object { $_.Number })
        $lines.Add("| $check | $($numbers -join ', ') |")
    }
    ($lines -join "`n").Replace('_', '\_')
}

# ---------------------------------------------------------------------------------------------------
# Notes and results

function New-Notes {
    [pscustomobject]@{
        Began = (Get-Date).ToString('yyyy-MM-dd HH:mm')
        # Launchers that the owner has named, because their program is not at the usual place.
        Named = @()
        # The launchers that have switched in part 1, for the steps after that.
        Switched = @()
        # A copy of RASwitcher that this script has started with variables for tests may still run.
        TestCopyRuns = $false
        # The owner has turned the warning on for a step, and has to turn it off again.
        WarningIsOn = $false
        # Variables for tests that somebody had set for the Windows user, and that this script has removed.
        Removed = @()
        Steps = New-Object PSObject
    }
}

function Write-Text([string]$Path, [string]$Text) {
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $true))
}

function Read-Notes([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return New-Notes }
    try {
        $notes = [IO.File]::ReadAllText($Path) | ConvertFrom-Json
        foreach ($name in 'Began', 'Named', 'Switched', 'TestCopyRuns', 'WarningIsOn', 'Removed', 'Steps') { $null = $notes.$name }
        foreach ($step in $notes.Steps.PSObject.Properties) {
            foreach ($name in 'Verdict', 'Date', 'Facts', 'Sentence', 'Later') { $null = $step.Value.$name }
            foreach ($fact in @($step.Value.Facts)) { $null = $fact.Mark, $fact.Text }
        }
        return $notes
    } catch {
        Move-Item -LiteralPath $Path -Destination "$Path.damaged" -Force
        Say 'The notes of the last run cannot be read. The tests begin again. The old notes are kept.'
        $notes = New-Notes
        # Nobody knows whether such a copy runs, so it is opened again without the variables.
        $notes.TestCopyRuns = $true
        return $notes
    }
}

function Get-StepResult($Notes, [string]$Id) {
    $found = $Notes.Steps.PSObject.Properties[$Id]
    if ($null -ne $found) { $found.Value }
}

# Whether a step has to be done, also because it was put off until later.
function Test-IsOpen($Notes, [string]$Id) {
    $result = Get-StepResult $Notes $Id
    $null -eq $result -or $result.Later
}

function Set-StepResult($Notes, [string]$Id, [string]$Verdict, $Report, [bool]$Later = $false) {
    $result = [pscustomobject]@{
        Verdict = $Verdict; Date = (Get-Date).ToString('yyyy-MM-dd HH:mm')
        Facts = @($Report.Facts.ToArray()); Sentence = $Report.Sentence; Later = $Later
    }
    $Notes.Steps | Add-Member -NotePropertyName $Id -NotePropertyValue $result -Force
}

function Format-Results($Notes, [object[]]$Steps, [string[]]$About) {
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('RASwitcher: results of the final tests')
    foreach ($line in $About) { $lines.Add($line) }
    $lines.Add("Begun: $($Notes.Began)")
    $marks = @{ 'ok' = '+'; 'bad' = '-'; 'open' = '?'; 'info' = ' ' }
    foreach ($part in 1, 2, 3) {
        $these = @($Steps | Where-Object { $_.Part -eq $part })
        $done = @($these | Where-Object { $null -ne (Get-StepResult $Notes $_.Id) })
        $lines.Add('')
        $lines.Add("PART $part. $($PartNames[$part])")
        $counts = foreach ($verdict in 'passed', 'did not work', 'not checked', 'left out') {
            "$verdict $(@($done | Where-Object { (Get-StepResult $Notes $_.Id).Verdict -eq $verdict }).Count)"
        }
        $lines.Add("$($counts -join ', '), not begun $($these.Count - $done.Count)")
        foreach ($step in $these) {
            $result = Get-StepResult $Notes $step.Id
            if ($null -eq $result) {
                $lines.Add("$($step.Number). $($step.Title): NOT BEGUN")
                continue
            }
            $lines.Add("$($step.Number). $($step.Title): $($result.Verdict.ToUpper()) ($($result.Date))")
            foreach ($fact in @($result.Facts)) { $lines.Add("     $($marks[$fact.Mark]) $($fact.Text)") }
            if ($result.Sentence) { $lines.Add("     In the owner's words: $($result.Sentence)") }
        }
    }
    $lines.Add('')
    $lines.Add('+ is right, - is wrong, ? was not checked. Lines without a mark are only for information.')
    ($lines -join "`r`n") + "`r`n"
}

function Save-All {
    Write-Text $script:Files.Notes ($script:Notes | ConvertTo-Json -Depth 8)
    Write-Text $script:Files.Results (Format-Results $script:Notes $script:Steps (Get-AboutLines))
}

# ---------------------------------------------------------------------------------------------------
# Talking with the owner

function Say([string]$Text = '', [string]$Color = 'Gray') {
    $line = ''
    foreach ($word in $Text -split ' ') {
        if ($line.Length + $word.Length -gt 95) {
            Write-Host $line -ForegroundColor $Color
            $line = '   '
        }
        if ($line) { $line += " $word" } else { $line = $word }
    }
    Write-Host $line -ForegroundColor $Color
}

function Read-Line([string]$Prompt) {
    Write-Host "$Prompt " -ForegroundColor Cyan -NoNewline
    [string](Read-Host)
}

# One of these letters. Enter means the first one, if it is an empty text.
function Read-Choice([string]$Prompt, [string[]]$Choices) {
    while ($true) {
        $answer = (Read-Line $Prompt).Trim().ToLowerInvariant()
        if ($Choices -contains $answer) { return $answer }
    }
}

function Read-Number([string]$Prompt, [int]$Highest) {
    while ($true) {
        $answer = (Read-Line $Prompt).Trim()
        if ($answer -eq '') { return $null }
        if ($answer -match '^\d{1,4}$' -and [int]$answer -le $Highest) { return [int]$answer }
    }
}

# Only a reminder. The words of the owner are written down as they are.
function Read-Sentence {
    Say 'What went wrong? One sentence is enough. It is written down as you type it, so please use no names of accounts, mail addresses or IDs.'
    while ($true) {
        $text = (Read-Line '>').Trim()
        if ($text -notmatch '@|\d{15}') { return $text }
        Say 'This looks like a mail address or an ID. Please write it without that.' 'Yellow'
    }
}

function Read-Answer([string]$Question, $Report) {
    Say $Question 'White'
    $mark = @{ 'y' = 'ok'; 'n' = 'bad'; '?' = 'open' }[(Read-Choice '[y] yes  [n] no  [?] I cannot tell:' 'y', 'n', '?')]
    Add-Fact $Report $mark ($Question + ' ' + @{ 'ok' = 'YES'; 'bad' = 'NO'; 'open' = 'CANNOT TELL' }[$mark])
    $mark -eq 'ok'
}

function Test-KeyPressed {
    try {
        if (-not [Console]::KeyAvailable) { return $false }
        while ([Console]::KeyAvailable) { $key = [Console]::ReadKey($true) }
        $key.Key -eq 'Enter'
    } catch {
        $false
    }
}

function Wait-Moment([int]$Milliseconds) { Start-Sleep -Milliseconds $Milliseconds }

# Waits until the test says yes. The owner can end it with Enter.
function Wait-Until([scriptblock]$Test, [int]$Seconds) {
    $until = [DateTime]::UtcNow.AddSeconds($Seconds)
    # A key from before does not count.
    $null = Test-KeyPressed
    while ([DateTime]::UtcNow -lt $until) {
        if (& $Test) { return $true }
        if (Test-KeyPressed) { return [bool](& $Test) }
        Wait-Moment 500
    }
    $false
}

# ---------------------------------------------------------------------------------------------------
# The PC

function Set-Files([string]$Folder) {
    $script:Files = @{
        Notes = Join-Path $Folder 'RASwitcher-test-notes.json'
        Results = Join-Path $Folder 'RASwitcher-test-results.txt'
        Program = Join-Path $env:LOCALAPPDATA 'Programs\RASwitcher\raswitcher.exe'
        Data = Join-Path $env:LOCALAPPDATA 'RASwitcher'
        Logs = Join-Path $env:LOCALAPPDATA 'RASwitcher\Logs'
        StartMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\RASwitcher.lnk'
        TcNo = Join-Path $env:APPDATA 'TcNo Account Switcher'
        Demo = Join-Path $Folder 'files\demo\raswitcher.exe'
    }
    $script:Setups = Get-Setups (Join-Path $Folder 'files')
}

# The two installers of the download. The one with the lower number is the test version.
function Get-Setups([string]$Folder) {
    $setups = @(Get-ChildItem -Path $Folder -Filter 'RASwitcher-*-setup.exe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^RASwitcher-(\d+\.\d+\.\d+)-setup\.exe$' } |
        ForEach-Object { [pscustomobject]@{ Version = $_.Name.Split('-')[1]; Path = $_.FullName; Name = $_.Name } } |
        Sort-Object { [version]$_.Version })
    if ($setups.Count -lt 2) { return $null }
    $keyFile = Join-Path $Folder 'test.pub'
    $signature = "$($setups[-1].Path).minisig"
    if (-not (Test-Path -LiteralPath $keyFile) -or -not (Test-Path -LiteralPath $signature)) { return $null }
    $key = @([IO.File]::ReadAllLines($keyFile) | Select-Object -Skip 1 -First 1 | ForEach-Object { $_.Trim() })
    if ($key.Count -eq 0 -or $key[0] -eq '') { return $null }
    [pscustomobject]@{
        Test = $setups[0]; New = $setups[-1]; Signature = $signature
        Key = $key[0]
    }
}

function Test-Package([string]$Name) {
    try { $null -ne (Get-AppxPackage -Name $Name) } catch { $false }
}

function Get-RegistryText([string]$Key, [string]$Name) {
    $item = Get-ItemProperty -LiteralPath $Key -ErrorAction SilentlyContinue
    if ($null -eq $item -or $null -eq $item.PSObject.Properties[$Name]) { return '' }
    [string]$item.$Name
}

function Test-RegistryKey([string]$Key) { Test-Path -LiteralPath $Key }

# The version in the entry of the installer, or an empty text.
function Get-InstalledVersion {
    if (-not (Test-Path -LiteralPath $script:Files.Program)) { return '' }
    Get-RegistryText $UninstallKey 'DisplayVersion'
}

function Test-TestVersion {
    $null -ne $script:Setups -and (Get-InstalledVersion) -eq $script:Setups.Test.Version
}

function Test-AppRuns {
    @(Get-Process -Name 'raswitcher' -ErrorAction SilentlyContinue).Count -gt 0
}

function Read-LogLines {
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($name in 'raswitcher.old.log', 'raswitcher.log') {
        $path = Join-Path $script:Files.Logs $name
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $file = $null
        try {
            # The app goes on writing, and renames the file when it is full.
            $file = [IO.FileStream]::new($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
            $reader = [IO.StreamReader]::new($file)
            while ($null -ne ($line = $reader.ReadLine())) { $lines.Add($line) }
        } catch [IO.IOException] {
            continue
        } finally {
            if ($null -ne $file) { $file.Dispose() }
        }
    }
    , $lines.ToArray()
}

function Get-JobsSince([DateTime]$Since) {
    , (ConvertTo-Jobs (Read-LogLines) $Since)
}

# The time as the log writes it.
function Get-LogTime {
    $now = [DateTime]::UtcNow
    $now.AddTicks(-($now.Ticks % [TimeSpan]::TicksPerMillisecond))
}

# Shows each job when it ends, and goes on when the log has everything.
function Wait-ForJobs([DateTime]$Since, [string]$Launcher, [hashtable]$Want, [int]$Seconds = 3600) {
    Say 'The script reads the log of RASwitcher and goes on by itself. Press Enter here if you are finished earlier.'
    $script:ShownJobs = 0
    $null = Wait-Until {
        $ended = @((Get-JobsSince $Since) | Where-Object { $null -ne $_.Ended })
        while ($script:ShownJobs -lt $ended.Count) {
            Say "   $(Format-Job $ended[$script:ShownJobs])" 'DarkGray'
            $script:ShownJobs++
        }
        Test-JobsDone $ended $Launcher $Want
    } $Seconds
    , (Get-JobsSince $Since)
}

# Starts a program. Only this copy gets the variables, and all other variables for tests are taken away.
function Start-Program([string]$Path, [string]$Arguments = '', [hashtable]$Variables = @{}) {
    $start = New-Object Diagnostics.ProcessStartInfo $Path, $Arguments
    $start.UseShellExecute = $false
    $start.WorkingDirectory = Split-Path -Parent $Path
    foreach ($name in $TestVariables) { $start.EnvironmentVariables.Remove($name) }
    foreach ($name in $Variables.Keys) { $start.EnvironmentVariables[$name] = [string]$Variables[$name] }
    [Diagnostics.Process]::Start($start)
}

# The test version always gets the address of this script's server. Its first look for an update counts
# for the whole day, and without the address it would ask GitHub.
function Get-UpdateVariables {
    if ((Test-TestVersion) -and $null -ne $script:Server) {
        return @{ 'RASWITCHER_UPDATE_URL' = $script:Server.Address; 'RASWITCHER_UPDATE_KEY' = $script:Setups.Key }
    }
    @{}
}

# The program that knows the variables for tests. The version for users does not have them.
function Get-TestProgram {
    if (Test-TestVersion) { return $script:Files.Program }
    if (Test-Path -LiteralPath $script:Files.Demo) { return $script:Files.Demo }
    ''
}

function Start-App([hashtable]$Variables = @{}, [string]$Arguments = '', [string]$Program = $script:Files.Program) {
    $all = Get-UpdateVariables
    foreach ($name in $Variables.Keys) { $all[$name] = $Variables[$name] }
    # Written down before the start, so that the next run of this script knows it as well.
    $script:Notes.TestCopyRuns = $all.Count -gt 0
    Save-All
    Start-Program $Program $Arguments $all
}

# Asks RASwitcher to end, and waits for a job that still runs.
function Stop-App {
    while (Test-AppRuns) {
        $program = $script:Files.Program
        if (-not (Test-Path -LiteralPath $program)) { $program = $script:Files.Demo }
        if (Test-Path -LiteralPath $program) { $null = Start-Program $program '--quit' }
        if (Wait-Until { -not (Test-AppRuns) } 190) { break }
        Say 'RASwitcher does not end. Close all of its windows, and choose Quit in the menu of its icon next to the clock.' 'Yellow'
        $null = Read-Line 'Then press Enter.'
    }
    $script:Notes.TestCopyRuns = $false
}

# A normal copy takes the place of one with variables for tests.
function Restore-App {
    if (-not $script:Notes.TestCopyRuns) { return }
    Stop-App
    if (Test-Path -LiteralPath $script:Files.Program) { $null = Start-Program $script:Files.Program }
    Save-All
}

# This script never sets these variables for the Windows user. Somebody can have done it by hand.
function Remove-UserVariables {
    foreach ($name in $TestVariables) {
        if ($null -ne [Environment]::GetEnvironmentVariable($name, 'User')) {
            [Environment]::SetEnvironmentVariable($name, $null, 'User')
            $script:Notes.Removed = @(@($script:Notes.Removed) + $name | Where-Object { $_ } | Select-Object -Unique)
            Say "The variable $name was set for your Windows account. It is only for tests, so the script has removed it." 'Yellow'
        }
    }
}

# How long nobody has used the keyboard or the mouse.
function Get-IdleSeconds {
    if (-not ('RASwitcherTest.Input' -as [type])) {
        Add-Type -Namespace RASwitcherTest -Name Input -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] struct Info { public uint Size; public uint Time; }
[DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Info info);
public static uint IdleSeconds() {
    Info info = new Info(); info.Size = 8;
    if (!GetLastInputInfo(ref info)) { return 0; }
    return unchecked((uint)Environment.TickCount - info.Time) / 1000;
}
'@
    }
    [RASwitcherTest.Input]::IdleSeconds()
}

# The part of the RAM that only this program uses, as Task Manager shows it, in MB.
function Get-Ram([int]$Id) {
    try {
        $row = Get-CimInstance -ClassName Win32_PerfRawData_PerfProc_Process -Filter "IDProcess = $Id"
        [double]$row.WorkingSetPrivate / 1MB
    } catch {
        $null
    }
}

function Get-AboutLines {
    if ($null -eq $script:WindowsName) {
        $script:WindowsName = 'unknown'
        try {
            $windows = Get-CimInstance -ClassName Win32_OperatingSystem
            $script:WindowsName = "$($windows.Caption), build $($windows.BuildNumber)"
        } catch { $null = $_ }
    }
    "Windows: $script:WindowsName"
    $version = Get-InstalledVersion
    if ($version -eq '') { $version = 'not installed' }
    if (Test-TestVersion) {
        $version += ". THIS IS THE TEST VERSION. To get the one for users, start $($script:Setups.New.Name) in the folder `"files`""
    }
    "RASwitcher on this PC: $version"
    if ($script:Notes.TestCopyRuns) {
        'Variables for tests: a copy of RASwitcher that runs now has them. They are gone when it ends'
    } else {
        'Variables for tests: none are left'
    }
    if (@($script:Notes.Removed).Count -gt 0) {
        "Removed from the Windows account, because they are only for tests: $($script:Notes.Removed -join ', ')"
    }
}

# --- The server for the update. It listens only on this PC and ends with the script.

$ServerCode = {
    param($Listener, $Shared)
    while (-not $Shared.Stop) {
        if (-not $Listener.Pending()) { Start-Sleep -Milliseconds 50; continue }
        $client = $Listener.AcceptTcpClient()
        try {
            $client.ReceiveTimeout = 5000
            $stream = $client.GetStream()
            $reader = New-Object IO.StreamReader $stream
            $request = $reader.ReadLine()
            while ($reader.ReadLine()) { }
            $name = ($request -split ' ')[1].TrimStart('/')
            $status = '404 Not Found'
            $body = New-Object byte[] 0
            if ($Shared.Files.ContainsKey($name)) {
                $status = '200 OK'
                $body = $Shared.Files[$name]
                if ($Shared.Damage -and $name.EndsWith('.exe')) {
                    $body = $body.Clone()
                    $body[$body.Length - 1] = $body[$body.Length - 1] -bxor 1
                }
            }
            $Shared.Asked[$name] = 1 + [int]$Shared.Asked[$name]
            $head = "HTTP/1.1 $status`r`nContent-Type: application/octet-stream`r`nContent-Length: $($body.Length)`r`nConnection: close`r`n`r`n"
            $bytes = [Text.Encoding]::ASCII.GetBytes($head)
            $stream.Write($bytes, 0, $bytes.Length)
            $stream.Write($body, 0, $body.Length)
            $stream.Flush()
        } catch {
            $Shared.Errors++
        } finally {
            $client.Close()
        }
    }
    $Listener.Stop()
}

function Get-ReleaseAnswer([string]$Version, [string]$Address) {
    $name = "RASwitcher-$Version-setup.exe"
    $assets = foreach ($file in $name, "$name.minisig") {
        "{`"name`":`"$file`",`"browser_download_url`":`"$Address/$file`"}"
    }
    "{`"tag_name`":`"v$Version`",`"assets`":[$($assets -join ',')]}"
}

function Start-Server($Setups) {
    $listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
    $listener.Start()
    $address = "http://127.0.0.1:$($listener.LocalEndpoint.Port)"
    $shared = [hashtable]::Synchronized(@{ Stop = $false; Damage = $false; Errors = 0; Asked = @{}; Files = @{} })
    $shared.Files['latest'] = [Text.Encoding]::UTF8.GetBytes((Get-ReleaseAnswer $Setups.New.Version $address))
    $shared.Files[$Setups.New.Name] = [IO.File]::ReadAllBytes($Setups.New.Path)
    $shared.Files["$($Setups.New.Name).minisig"] = [IO.File]::ReadAllBytes($Setups.Signature)
    $shell = [PowerShell]::Create()
    $null = $shell.AddScript($ServerCode.ToString()).AddArgument($listener).AddArgument($shared)
    $null = $shell.BeginInvoke()
    [pscustomobject]@{ Address = "$address/latest"; Shared = $shared; Shell = $shell }
}

function Stop-Server {
    if ($null -ne $script:Server) { $script:Server.Shared.Stop = $true }
}

# ---------------------------------------------------------------------------------------------------
# The steps with their own code. Each one gets the step and its report. If it returns $false, the
# questions of the step are left out. With 'later', the step comes again at the next start.

# Runs an installer or the uninstaller until it is finished.
function Invoke-Installer([string]$Path, [string]$Wanted, $Report) {
    $process = Start-Program $Path '' (Get-UpdateVariablesFor $Wanted)
    Say 'Click through the installer. The script goes on when it is finished.'
    $done = Wait-Until { $process.HasExited } 1800
    if (-not $done) {
        Add-Fact $Report 'open' 'The installer was not finished'
        return $false
    }
    $version = Get-InstalledVersion
    if ($version -ne $Wanted) {
        Add-Fact $Report 'bad' "Version $Wanted is not installed after the installer"
        return $false
    }
    Add-Fact $Report 'ok' "Version $Wanted is installed"
    $true
}

# The last page of the installer can open the app, and the app gets the variables of the installer.
function Get-UpdateVariablesFor([string]$Version) {
    if ($null -eq $script:Server -or $Version -ne $script:Setups.Test.Version) { return @{} }
    @{ 'RASWITCHER_UPDATE_URL' = $script:Server.Address; 'RASWITCHER_UPDATE_KEY' = $script:Setups.Key }
}

function Add-InstalledFacts($Report) {
    $folder = Split-Path -Parent $script:Files.Program
    $missing = @('about.html', 'LICENSE', 'NOTICE.md', 'unins000.exe' |
        Where-Object { -not (Test-Path -LiteralPath (Join-Path $folder $_)) })
    if (-not (Test-Path -LiteralPath $script:Files.StartMenu)) { $missing += 'the entry in the Start menu' }
    $command = Get-RegistryText 'HKCU:\Software\Classes\raswitcher\shell\open\command' '(default)'
    if ($command -notlike "*$($script:Files.Program)*--link*") { $missing += 'the link type raswitcher:' }
    if ($missing.Count -eq 0) { Add-Fact $Report 'ok' 'All files and entries of the installer are there' }
    else { Add-Fact $Report 'bad' "Missing after the installation: $($missing -join ', ')" }
}

function Invoke-InstallStep($Step, $Report) {
    $version = Get-InstalledVersion
    if ($version -ne '') {
        Say "RASwitcher $version is on this PC already. The test version takes its place. Your saved accounts stay." 'Yellow'
        if ((Read-Choice '[y] go on  [n] leave this step out:' 'y', 'n') -eq 'n') {
            Add-Fact $Report 'open' "Version $version was there already"
            return $false
        }
        Stop-App
    }
    if (Test-Path -LiteralPath $script:Files.Data) { Add-Fact $Report 'info' $DataWasThere }
    $script:Notes.TestCopyRuns = $true
    Save-All
    if (-not (Invoke-Installer $script:Setups.Test.Path $script:Setups.Test.Version $Report)) { return $false }
    Add-InstalledFacts $Report
    $true
}

function Invoke-StartStep($Step, $Report) {
    Stop-App
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-App
    while (-not $process.HasExited -and $watch.Elapsed.TotalSeconds -lt 30) {
        $process.Refresh()
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) { break }
        Wait-Moment 20
    }
    $seconds = $watch.Elapsed.TotalSeconds
    if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero) {
        Add-Fact $Report 'bad' 'No window of RASwitcher appeared within 30 seconds'
        return $true
    }
    $mark = 'ok'
    if ($seconds -ge 2) { $mark = 'bad' }
    Add-Fact $Report $mark "The window was there after $(Format-Seconds $seconds). The limit is 2 s"

    $found = @(Get-FoundLaunchers)
    Say 'The script has found these launchers. The ones with a star are on the page "Add launcher" at first:'
    Say "   $((@($found | ForEach-Object { "$((Get-Launcher $_).Name)$(if ($HiddenAtFirst -contains $_) { '*' })" })) -join ', ')" 'White'
    $others = @($Launchers | Where-Object { $found -notcontains $_.Key -and $_.Key -ne 'Oculus' })
    Say 'Is another launcher on this PC, in a folder of your own choice? Type its number, and Enter when there is no more:'
    Say "   $((@(for ($i = 0; $i -lt $others.Count; $i++) { "$($i + 1) $($others[$i].Name)" })) -join ', ')"
    $named = @()
    while ($null -ne ($number = Read-Number 'Number, or only Enter:' $others.Count)) {
        if ($number -gt 0) { $named += $others[$number - 1].Key }
    }
    $script:Notes.Named = @($named | Select-Object -Unique)
    Add-Fact $Report 'info' "Launchers on this PC: $((Get-Here) -join ', ')"
    Add-NoTaskFact $Report
    if ($null -ne $script:Server -and (Test-TestVersion)) {
        if ($script:Server.Shared.Asked['latest']) { Add-Fact $Report 'ok' 'RASwitcher has looked for an update by itself' }
        else { Add-Fact $Report 'info' 'RASwitcher has not looked for an update at this start' }
    }
    $true
}

# The warning and the automatic renewal are off at first, and then the app makes no daily task.
function Add-NoTaskFact($Report) {
    $installed = Get-StepResult $script:Notes 'install'
    $isNew = $null -ne $installed -and @($installed.Facts | Where-Object { $_.Text -eq $DataWasThere }).Count -eq 0
    $count = Get-DailyTaskCount
    if ($count -lt 0) { Add-Fact $Report 'open' 'Windows did not say whether there is a daily task' }
    elseif (-not $isNew) { Add-Fact $Report 'info' "Daily tasks: $count. The settings are from before, so this says nothing about a new installation" }
    elseif ($count -eq 0) { Add-Fact $Report 'ok' 'There is no daily task with the settings of a new installation' }
    else { Add-Fact $Report 'bad' 'There is a daily task, although nobody has turned on the warning' }
}

# Asks the owner to turn on the warning, and looks whether the app makes its daily task.
function Enable-Warning($Report) {
    if (-not $script:Notes.WarningIsOn) {
        Say 'Open the Settings of RASwitcher and look at "Warn me ... days before a login ends".' 'White'
        if ((Read-Choice 'Is it on already? [y] yes  [n] no:' 'y', 'n') -eq 'n') {
            $script:Notes.WarningIsOn = $true
            Save-All
            $null = Read-Line 'Turn it on, and press Enter.'
        }
    }
    $null = Wait-Until { (Get-DailyTaskCount) -ne 0 } 15
    $count = Get-DailyTaskCount
    if ($count -gt 0) { Add-Fact $Report 'ok' 'With the warning turned on, there is a daily task' }
    elseif ($count -eq 0) { Add-Fact $Report 'bad' 'With the warning turned on, there is no daily task. It needs a Steam account in RASwitcher' }
    else { Add-Fact $Report 'open' 'Windows did not say whether there is a daily task' }
}

# The setting has to be as it was before the step.
function Disable-Warning($Report) {
    if (-not $script:Notes.WarningIsOn -or (Get-InstalledVersion) -eq '') { return }
    $null = Read-Line 'Open the Settings of RASwitcher, turn "Warn me ... days before a login ends" off again, and press Enter.'
    $script:Notes.WarningIsOn = $false
    Save-All
    $null = Wait-Until { (Get-DailyTaskCount) -le 0 } 15
    $count = Get-DailyTaskCount
    if ($count -eq 0) { Add-Fact $Report 'ok' 'With the warning turned off, the daily task is gone' }
    elseif ($count -gt 0) { Add-Fact $Report 'open' 'The daily task is still there. That is right only if "Renew automatically" is on' }
}

# The app checks the logins once a day. Whether the daily task or a step of this script has done it today.
function Test-DailyCheckIsDone {
    $today = (Get-Date).ToString('yyyy-MM-dd')
    foreach ($id in 'steam-renew', 'toast-real') {
        $result = Get-StepResult $script:Notes $id
        if ($null -ne $result -and $result.Date -like "$today*" -and
            @($result.Facts | Where-Object { $_.Text -eq $WarningShown }).Count -gt 0) { return $true }
    }
    try {
        $task = @(Get-ScheduledTask -TaskName 'RASwitcher login check*' -ErrorAction Stop)[0]
        $last = (Get-ScheduledTaskInfo -InputObject $task).LastRunTime
        $null -ne $last -and $last.Date -eq (Get-Date).Date
    } catch {
        $false
    }
}

# Shows the notification of the daily check. Says whether it appeared.
function Show-Warning($Report) {
    $program = Get-TestProgram
    if ($program -eq '') {
        Add-Fact $Report 'open' 'The program for tests is not in the folder "files"'
        return $false
    }
    $isDone = Test-DailyCheckIsDone
    if (-not $isDone) {
        Enable-Warning $Report
        # Windows can start a new task at once if its time of today is over.
        $isDone = Test-DailyCheckIsDone
    }
    if ($isDone) {
        Add-Fact $Report 'open' 'RASwitcher checks the logins only once a day, and has done so today. Start test.cmd again tomorrow before 12:00'
        return 'later'
    }
    $left = Read-Number 'Smallest number of days under "Login lasts" for Steam (only Enter if there is no number):' 9999
    $days = 0
    if ($null -ne $left) { $days = Get-DaysToMove $left }
    $script:DaysLeft = $left
    Add-Fact $Report 'info' "Days left before the test: $(if ($null -eq $left) { 'unknown' } else { $left }). The check moved the date by $days days"
    Stop-App
    $null = Start-App @{ 'RASWITCHER_DAYS' = $days } '--daily' $program
    Say 'Did a notification of RASwitcher appear? If not, look into the notification center (Win+N).' 'White'
    if ((Read-Choice '[y] yes  [n] no, also not after a minute:' 'y', 'n') -eq 'y') {
        Add-Fact $Report 'ok' $WarningShown
        return $true
    }
    Add-Fact $Report 'bad' 'The daily check has shown no notification'
    $false
}

function Invoke-RenewStep($Step, $Report) {
    $since = Get-LogTime
    try {
        $shown = Show-Warning $Report
        if ($shown -ne $true) { return $shown }
        Say 'Now press "Renew now" in the notification (or "Renew both", "Renew all").' 'White'
        $jobs = Wait-ForJobs $since 'Steam' @{ 'renewal' = 1 }
        Add-JobFacts $Report $jobs 'Steam' @{ 'renewal' = 1 }
        Say 'What does RASwitcher say now?' 'White'
        $said = Read-Choice '[1] "... renewed"  [2] "Steam did not renew ..."  [3] something else:' '1', '2', '3'
        $far = $null -ne $script:DaysLeft -and $script:DaysLeft -ge 60
        if ($said -eq '1') { Add-Fact $Report 'ok' 'RASwitcher says that the login was renewed' }
        elseif ($said -eq '2' -and $far) {
            Add-Fact $Report 'info' 'Steam did not renew the login. That is right, because it had 60 days or more. A real renewal is still to be seen on a login with fewer days'
        } else { Add-Fact $Report 'bad' 'RASwitcher does not say that the login was renewed' }
        $true
    } finally {
        Restore-AfterVariables
        Disable-Warning $Report
    }
}

function Invoke-NotifyStep($Step, $Report) {
    try {
        Show-Warning $Report
    } finally {
        Restore-AfterVariables
        Disable-Warning $Report
    }
}

# Ends the copy with RASWITCHER_DAYS or RASWITCHER_PAUSE and opens the installed app.
function Restore-AfterVariables {
    Stop-App
    if (Test-Path -LiteralPath $script:Files.Program) { $null = Start-App }
}

# Ends exactly the copy that this script has started. Its number could belong to another program by now.
function Stop-TestCopy($Process) {
    $now = Get-Process -Id $Process.Id -ErrorAction SilentlyContinue
    if ($null -eq $now -or $now.ProcessName -ne 'raswitcher' -or $now.StartTime -ne $Process.StartTime) { return $false }
    $Process.Kill()
    $Process.WaitForExit(10000)
}

function Get-CrashLauncher($Step) {
    if ($Step.Launcher) { return $Step.Launcher }
    $switched = @($script:Notes.Switched)
    if ($switched.Count -gt 0) { return $switched[0] }
    if ((Get-Here) -contains 'Steam') { return 'Steam' }
    ''
}

function Invoke-CrashStep($Step, $Report) {
    $key = Get-CrashLauncher $Step
    $before = Get-StepResult $script:Notes 'crash'
    if ($key -eq '') {
        Add-Fact $Report 'open' 'No launcher with two accounts for this step'
        return $false
    }
    if ($Step.Launcher -and $null -ne $before -and @($before.Facts | Where-Object { $_.Text -eq "Launcher: $key" }).Count -gt 0) {
        Add-Fact $Report $(if ($before.Verdict -eq 'passed') { 'ok' } else { 'open' }) 'Done in part 1 with this launcher'
        return $false
    }
    $program = Get-TestProgram
    if ($program -eq '') {
        Add-Fact $Report 'open' 'The program for tests is not in the folder "files"'
        return $false
    }
    $name = (Get-Launcher $key).Name
    Add-Fact $Report 'info' "Launcher: $key"
    Say "The launcher of this step is $name. The script will end RASwitcher in the middle of the switch." 'White'
    if ((Read-Choice '[y] go on  [n] leave this step out:' 'y', 'n') -eq 'n') {
        Add-Fact $Report 'open' 'Left out by the owner'
        return $false
    }
    $ended = $false
    try {
        Stop-App
        $since = Get-LogTime
        $process = Start-App @{ 'RASWITCHER_PAUSE' = '1' } '' $program
        Say "Now switch $name to the other account, and wait. Do not open $name yourself." 'White'
        $script:CrashJob = $null
        $null = Wait-Until {
            $script:CrashJob = @((Get-JobsSince $since) | Where-Object {
                $_.Launcher -eq $key -and $null -eq $_.Ended -and
                $_.Steps.Count -gt 0 -and $_.Steps[$_.Steps.Count - 1].Name -eq 'Starting'
            }) | Select-Object -Last 1
            $null -ne $script:CrashJob
        } 600
        if ($null -eq $script:CrashJob) {
            Add-Fact $Report 'open' 'No switch has reached the moment of the crash'
            return $false
        }
        if ($key -eq 'Steam') {
            $left = @(Get-Process -Name 'steam*', 'gameoverlayui*' -ErrorAction SilentlyContinue | ForEach-Object { $_.ProcessName } | Sort-Object -Unique)
            Add-Fact $Report 'info' "Programs of Steam that still run after it was closed: $(if ($left.Count -eq 0) { 'none' } else { $left -join ', ' })"
        }
        $ended = Stop-TestCopy $process
        if (-not $ended) {
            Add-Fact $Report 'open' 'The script could not end its copy of RASwitcher'
            return $false
        }
        Add-Fact $Report 'ok' 'RASwitcher was ended after the new login was written'
        Say 'RASwitcher was ended. Now it starts again.'
        $since = Get-LogTime
        $null = Start-App
        $jobs = Wait-ForJobs $since $key @{ 'put back' = 1 } 120
        Add-JobFacts $Report $jobs $key @{ 'put back' = 1 }
        $true
    } finally {
        if (-not $ended) { Restore-AfterVariables }
    }
}

# Names, sizes and times of all files in a folder as one number. No file is opened, and only the
# number is kept, in memory.
function Get-FolderDigest([string]$Folder) {
    $rows = @(Get-ChildItem -LiteralPath $Folder -Recurse -Force -File | Sort-Object FullName |
        ForEach-Object { "$($_.FullName)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)" })
    $sha = [Security.Cryptography.SHA256]::Create()
    $hash = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($rows -join "`n"))
    [pscustomobject]@{ Count = $rows.Count; Hash = [BitConverter]::ToString($hash) }
}

function Test-TcNoRuns {
    @(Get-Process -Name 'TcNo*' -ErrorAction SilentlyContinue).Count -gt 0
}

function Invoke-ImportStep($Step, $Report) {
    while (Test-TcNoRuns) {
        if ((Read-Choice 'TcNo Account Switcher is still open. Close it, also next to the clock. [Enter] go on  [s] skip:' '', 's') -eq 's') {
            Add-Fact $Report 'open' 'TcNo was open'
            return $false
        }
    }
    $before = Get-FolderDigest $script:Files.TcNo
    $since = Get-LogTime
    Say 'Import now, then switch to an imported account and back.' 'White'
    Say 'The script goes on after two switches. Press Enter here if you are finished earlier.'
    $null = Wait-Until {
        @((Get-JobsSince $since) | Where-Object { (Get-JobKind $_) -eq 'switch' -and $_.Result -eq 'ok' }).Count -ge 2
    } 3600
    $jobs = Get-JobsSince $since
    foreach ($key in @($jobs | ForEach-Object { $_.Launcher } | Select-Object -Unique)) {
        Add-JobFacts $Report $jobs $key @{ 'switch' = 2 }
    }
    if (@($jobs).Count -eq 0) { Add-Fact $Report 'open' 'The log shows no switch after the import' }
    $after = Get-FolderDigest $script:Files.TcNo
    if ($after.Hash -eq $before.Hash) {
        Add-Fact $Report 'ok' "All $($before.Count) files of TcNo have the same size and time as before"
    } elseif (Test-TcNoRuns) {
        Add-Fact $Report 'open' 'TcNo was opened in between and has changed its own files'
    } else {
        Add-Fact $Report 'bad' 'Files in the folder of TcNo have changed'
    }
    $true
}

function Invoke-UpdateStep($Step, $Report) {
    $new = $script:Setups.New
    $shared = $script:Server.Shared
    $isPutOff = $false
    try {
        Stop-App
        $shared.Damage = $true
        $null = Start-App
        Say "At the top of RASwitcher there is a button `"Update to $($new.Version)`". Do you see it?" 'White'
        if ((Read-Choice '[y] yes  [n] no, also not after 15 seconds:' 'y', 'n') -eq 'n') {
            if ($shared.Asked['latest']) { Add-Fact $Report 'bad' 'RASwitcher has asked for the newest version, but there is no button' }
            else {
                Add-Fact $Report 'open' 'RASwitcher looks for updates only once a day, and has done so already. Start test.cmd tomorrow before you open RASwitcher'
                $isPutOff = $true
                return 'later'
            }
            return $false
        }
        Say 'Press it. This first file is damaged on purpose.' 'White'
        if (Read-Answer 'Does RASwitcher say "This update is not genuine"?' $Report) {
            if ((Get-InstalledVersion) -ne $script:Setups.Test.Version) { Add-Fact $Report 'bad' 'The damaged file was installed' }
        }
        $shared.Damage = $false
        Say 'Now the server has the right file. Close the message and press the button once more. RASwitcher ends and opens again by itself.' 'White'
        $null = Wait-Until { (Get-InstalledVersion) -eq $new.Version -and (Test-AppRuns) } 300
        if ((Get-InstalledVersion) -ne $new.Version) {
            Add-Fact $Report 'bad' "Version $($new.Version) is not installed after the update"
            return $false
        }
        Add-Fact $Report 'ok' "The update has installed version $($new.Version)"
        if (Test-AppRuns) { Add-Fact $Report 'ok' 'RASwitcher runs again after the update' }
        else { Add-Fact $Report 'bad' 'RASwitcher did not open again after the update' }
        # The new copy has got the variables of the old one, but the version for users does not know them.
        $script:Notes.TestCopyRuns = $false
        Say 'Please read the line that RASwitcher shows now.'
        $true
    } finally {
        $shared.Damage = $false
        # Tomorrow's try needs the test version.
        if (-not $isPutOff) { Install-UserVersion $Report 'The update did not work.' }
    }
}

# Offers the installer for users, so that the PC does not keep the test version.
function Install-UserVersion($Report, [string]$Why) {
    if ($null -eq $script:Setups -or -not (Test-TestVersion)) { return }
    Say "$Why The test version is still on this PC. The script can start the installer of the version for users now. Your accounts stay." 'Yellow'
    if ((Read-Choice '[y] start it  [n] not now:' 'y', 'n') -eq 'n') {
        Add-Fact $Report 'info' 'The test version is still installed'
        return
    }
    Stop-App
    $null = Invoke-Installer $script:Setups.New.Path $script:Setups.New.Version $Report
}

function Test-StartsWithWindows {
    (Get-RegistryText 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'RASwitcher') -ne ''
}

function Get-DailyTaskCount {
    try { @(Get-ScheduledTask -ErrorAction Stop | Where-Object { $_.TaskName -like 'RASwitcher login check*' }).Count } catch { -1 }
}

# What an uninstalled app has left behind.
function Get-Leftovers {
    if (Test-Path -LiteralPath $script:Files.Program) { 'the program' }
    if (Test-Path -LiteralPath $script:Files.StartMenu) { 'the entry in the Start menu' }
    if (Test-RegistryKey 'HKCU:\Software\Classes\raswitcher') { 'the link type raswitcher:' }
    if (Test-StartsWithWindows) { 'the entry for Start with Windows' }
    if ((Get-DailyTaskCount) -gt 0) { 'the daily task' }
}

function Invoke-UninstallStep($Step, $Report) {
    $update = Get-StepResult $script:Notes 'update'
    if ((Test-TestVersion) -and $null -ne $update -and $update.Later) {
        Add-Fact $Report 'open' 'This step waits for the update step, which needs the test version'
        return 'later'
    }
    if ((Get-InstalledVersion) -ne '') {
        $uninstaller = (Get-RegistryText $UninstallKey 'UninstallString').Trim('"')
        $expected = Join-Path (Split-Path -Parent $script:Files.Program) 'unins000.exe'
        if ($uninstaller -ne $expected) {
            Add-Fact $Report 'open' 'The uninstaller is not at its usual place'
            return $false
        }
        if ((Get-Here) -contains 'Steam') { Enable-Warning $Report }
        $hadTask = (Get-DailyTaskCount) -gt 0
        $hadData = Test-Path -LiteralPath $script:Files.Data
        Say 'The uninstaller runs now. It asks nothing. If RASwitcher still has something to do, this can take 3 minutes.' 'White'
        # Never without /SILENT. The uninstaller would ask whether to delete the saved accounts, and one
        # wrong click would lose every login. Its last act is to delete itself.
        $null = Start-Program $uninstaller '/SILENT /NORESTART'
        $null = Wait-Until { -not (Test-RegistryKey $UninstallKey) -and -not (Test-Path -LiteralPath $uninstaller) } 300
        if (Test-RegistryKey $UninstallKey) {
            Add-Fact $Report 'bad' 'RASwitcher is still installed after the uninstaller'
            return $true
        }
        $left = @(Get-Leftovers)
        if ($left.Count -gt 0) { Add-Fact $Report 'bad' "Left after the uninstaller: $($left -join ', ')" }
        else { Add-Fact $Report 'ok' 'The program and its entries are gone' }
        if ($hadTask -and $left -notcontains 'the daily task') { Add-Fact $Report 'ok' 'The daily task is gone as well' }
        if ((Get-DailyTaskCount) -lt 0) { Add-Fact $Report 'open' 'Windows did not say whether the daily task is gone' }
        if ($hadData) {
            if (Test-Path -LiteralPath $script:Files.Data) { Add-Fact $Report 'ok' 'The saved accounts are still there' }
            else { Add-Fact $Report 'bad' 'The saved accounts are gone' }
        }
        $script:Notes.TestCopyRuns = $false
        Save-All
    } else {
        Add-Fact $Report 'info' 'RASwitcher was not installed at the beginning of this step'
    }
    if ($null -eq $script:Setups) {
        Add-Fact $Report 'open' 'The installer is not in the folder "files"'
        return $false
    }
    Say 'Now the installer of the version for users. Leave the tick at "Open RASwitcher" on its last page.' 'White'
    if (-not (Invoke-Installer $script:Setups.New.Path $script:Setups.New.Version $Report)) { return $false }
    Add-InstalledFacts $Report
    Disable-Warning $Report
    $true
}

function Add-UseFacts($Report, [string]$What, $Ram, [double]$Cpu) {
    if ($null -eq $Ram) { Add-Fact $Report 'open' "$($What): Windows did not tell the RAM" }
    else {
        $text = $Ram.ToString('0.0', [Globalization.CultureInfo]::InvariantCulture)
        Add-Fact $Report $(if ($Ram -lt 30) { 'ok' } else { 'bad' }) "$($What): $text MB of RAM. The limit is 30 MB"
    }
    $text = $Cpu.ToString('0.000', [Globalization.CultureInfo]::InvariantCulture)
    Add-Fact $Report $(if ($Cpu -lt 0.1) { 'ok' } else { 'bad' }) "$($What): $text s of CPU time in 5 minutes. The limit is 0.1 s"
}

function Get-CpuSeconds($Copies) {
    foreach ($copy in $Copies) {
        $copy.Process.Refresh()
        if ($copy.Process.HasExited) { 0.0 } else { $copy.Process.TotalProcessorTime.TotalSeconds }
    }
}

function Invoke-MeasureStep($Step, $Report) {
    Stop-App
    $copies = @([pscustomobject]@{ What = 'With your accounts'; Process = Start-App })
    if (Test-Path -LiteralPath $script:Files.Demo) {
        $copies += [pscustomobject]@{ What = 'With 30 made-up accounts'; Process = Start-Program $script:Files.Demo '--demo' }
    }
    try {
        Say 'Please do not touch the PC for 5 minutes. A sound tells you when it is over.' 'White'
        # The start itself does not count.
        Wait-Moment 30000
        $quiet = 0
        $used = @(0.0) * $copies.Count
        for ($minute = 1; $minute -le 15 -and $quiet -lt 5; $minute++) {
            $before = @(Get-CpuSeconds $copies)
            Wait-Moment 60000
            $after = @(Get-CpuSeconds $copies)
            if ((Get-IdleSeconds) -lt 60) {
                Say '   Somebody used the PC, so this minute does not count' 'DarkGray'
                continue
            }
            for ($i = 0; $i -lt $copies.Count; $i++) { $used[$i] += $after[$i] - $before[$i] }
            $quiet++
            Say "   $quiet of 5 minutes" 'DarkGray'
        }
        if ($quiet -lt 5) {
            Add-Fact $Report 'open' 'Somebody used the PC, so the CPU time was not measured'
            return $false
        }
        for ($i = 0; $i -lt $copies.Count; $i++) {
            $process = $copies[$i].Process
            $process.Refresh()
            if ($process.HasExited) {
                Add-Fact $Report 'open' "$($copies[$i].What): the window was closed"
                continue
            }
            Add-UseFacts $Report $copies[$i].What (Get-Ram $process.Id) $used[$i]
        }
        [Console]::Beep()
    } finally {
        if ($copies.Count -gt 1) { Close-Demo $copies[1].Process }
    }
    $true
}

function Invoke-BackStep($Step, $Report) {
    $keys = @(@('Steam', 'Xbox', 'Microsoft Store') + @($script:Notes.Switched) | Select-Object -Unique |
        Where-Object { (Get-Here) -contains $_ })
    foreach ($key in $keys) {
        $null = Read-Answer "$((Get-Launcher $key).Name): is the account from before the tests signed in again?" $Report
    }
    $true
}

# Asks the window with the made-up accounts to close, as a click on its X does.
function Close-Demo($Process) {
    while (-not $Process.HasExited) {
        $null = $Process.CloseMainWindow()
        if ($Process.WaitForExit(5000)) { return }
        $null = Read-Line 'Please close the window with the made-up accounts, and press Enter.'
    }
}

function Invoke-DemoStep($Step, $Report) {
    $process = Start-Program $script:Files.Demo '--demo'
    $null = Read-Line 'Press Enter when you are finished with the window.'
    Close-Demo $process
    $true
}

# The programs in the packages of the Xbox app and the Store. Without a path, Windows hides the program,
# because it runs with administrator rights.
function Invoke-PackageStep($Step, $Report) {
    $null = Read-Line 'Press Enter when both apps are open.'
    foreach ($package in 'Microsoft.GamingApp', 'Microsoft.WindowsStore') {
        $names = @(Get-Process | Where-Object { $_.Path -like "*\WindowsApps\$($package)_*" } |
            ForEach-Object { $_.ProcessName } | Sort-Object -Unique)
        if ($names.Count -gt 0) { Add-Fact $Report 'ok' "Programs of $($package): $($names -join ', ')" }
        else { Add-Fact $Report 'open' "No program of $package was seen. It is closed, or it runs as administrator" }
    }
    $true
}

function Invoke-QuitStep($Step, $Report) {
    $since = Get-LogTime
    Say 'Switch now.' 'White'
    $begun = Wait-Until {
        @((Get-JobsSince $since) | Where-Object { $_.Steps.Count -gt 1 -and $null -eq $_.Ended }).Count -gt 0
    } 600
    if (-not $begun) {
        Add-Fact $Report 'open' 'The script did not see the switch in time'
        return $false
    }
    $null = Start-Program $script:Files.Program '--quit'
    $gone = Wait-Until { -not (Test-AppRuns) } 190
    $job = @((Get-JobsSince $since) | Where-Object { $_.Steps.Count -gt 1 })[0]
    Add-Fact $Report 'info' (Format-Job $job)
    if (-not $gone) { Add-Fact $Report 'bad' 'RASwitcher did not end within 3 minutes' }
    elseif ($job.Result -eq 'ok') { Add-Fact $Report 'ok' 'RASwitcher ended after the switch was done' }
    else { Add-Fact $Report 'bad' 'RASwitcher ended before the switch was done' }
    $null = Start-App
    $null = Read-Line 'RASwitcher is open again. Switch back, and press Enter.'
    $true
}

# ---------------------------------------------------------------------------------------------------
# From step to step

# The launchers that the script has found and the ones that the owner has named.
function Get-Here {
    if ($null -eq $script:Found) { $script:Found = @(Get-FoundLaunchers) }
    @(@($script:Found) + @($script:Notes.Named) | Where-Object { $_ } | Select-Object -Unique)
}

# Why a step does not fit to this PC, or an empty text.
function Get-Reason($Step) {
    $here = @(Get-Here)
    $installed = (Get-InstalledVersion) -ne ''
    if ($Step.Needs -like 'launcher:*' -and $here -notcontains $Step.Needs.Substring(9)) { return 'The launcher is not on this PC' }
    if ($Step.Needs -like 'kind:*' -and @(Get-LaunchersOfKind $Step.Kind $here).Count -eq 0) { return 'No launcher of this kind is on this PC' }
    if ($Step.Needs -eq 'tcno' -and -not (Test-Path -LiteralPath $script:Files.TcNo)) { return 'TcNo is not on this PC, or it keeps its data in another folder' }
    if ($Step.Needs -eq 'testversion' -and -not (Test-TestVersion)) { return 'The test version is not installed, so there is no update' }
    if ($Step.Needs -eq 'demo' -and -not (Test-Path -LiteralPath $script:Files.Demo)) { return 'The program for tests is not in the folder "files"' }
    if ($Step.Needs -eq 'app' -and -not $installed -and $Step.Id -ne 'uninstall') { return 'RASwitcher is not installed' }
    if ($Step.Id -eq 'install' -and $null -eq $script:Setups) { return 'The installers are not in the folder "files"' }
    ''
}

# Steps that belong to a launcher that is not here cannot be done later either. The others can.
function Test-LeftOut($Step) {
    $Step.Needs -match '^(launcher|kind):|^tcno$'
}

# The launcher for a kind of login. The owner can take another one.
function Read-LauncherOfKind([string]$Kind) {
    $keys = @(Get-LaunchersOfKind $Kind (Get-Here))
    if ($keys.Count -eq 1) { return $keys[0] }
    Say 'You can do this step with one of these launchers. You need two accounts for it.'
    for ($i = 0; $i -lt $keys.Count; $i++) { Say "   $($i + 1) $((Get-Launcher $keys[$i]).Name)" }
    $number = Read-Number 'Its number, or only Enter for the first one:' $keys.Count
    if ($null -eq $number -or $number -eq 0) { return $keys[0] }
    $keys[$number - 1]
}

function Get-StepsLeft([int]$Part) {
    @($script:Steps | Where-Object {
        $_.Part -eq $Part -and (Test-IsOpen $script:Notes $_.Id) -and (Get-Reason $_) -eq ''
    })
}

function Get-Minutes([object[]]$Steps) {
    $sum = 0
    foreach ($step in $Steps) { $sum += $step.Minutes }
    $sum
}

# Does one step. Says 'stop' if the owner wants to stop.
function Invoke-Step($Step) {
    $report = New-Report
    $reason = Get-Reason $Step
    if ($reason -ne '') {
        # Without a result, a step comes again at the next start.
        if (Test-LeftOut $Step) {
            Add-Fact $report 'info' $reason
            Set-StepResult $script:Notes $Step.Id 'left out' $report
            Save-All
        } else {
            Say "Step $($Step.Number) cannot be done now: $reason."
        }
        return 'next'
    }
    $left = @(Get-StepsLeft $Step.Part)
    Say
    Say "STEP $($Step.Number): $($Step.Title)" 'Green'
    Say "About $($Step.Minutes) min. In this part, $($left.Count) steps are left, about $(Get-Minutes $left) min." 'DarkGray'
    foreach ($text in $Step.Do) { Say " - $text" }
    if ($Step.SignIn) {
        Say ($SignInWords -f $Step.SignIn) 'Yellow'
        Say $BackWords 'Yellow'
    }
    $choice = Read-Choice '[Enter] begin  [s] skip this step  [q] stop for now:' '', 's', 'q'
    if ($choice -eq 'q') { return 'stop' }
    if ($choice -eq 's') {
        Add-Fact $report 'open' 'Skipped by the owner'
        Set-StepResult $script:Notes $Step.Id 'not checked' $report
        Save-All
        return 'next'
    }

    $launcher = $Step.Launcher
    $goesOn = $true
    try {
        if ($Step.Kind) {
            $launcher = Read-LauncherOfKind $Step.Kind
            Add-Fact $report 'info' "Launcher: $launcher"
            Say "The launcher of this step is $((Get-Launcher $launcher).Name)." 'White'
        }
        $service = ''
        if ($launcher) { $service = (Get-Launcher $launcher).Service }
        $serviceBefore = Get-ServiceText $service
        $since = Get-LogTime
        if ($Step.Run) { $goesOn = @(& $Step.Run $Step $report)[-1] }
        elseif ($Step.Jobs.Count -gt 0) {
            $jobs = Wait-ForJobs $since $launcher $Step.Jobs
            Add-JobFacts $report $jobs $launcher $Step.Jobs
            if ($Step.Part -eq 1 -and $Step.Kind -and (Get-GoodCount $jobs $launcher 'switch') -gt 0) {
                $script:Notes.Switched = @(@($script:Notes.Switched) + $launcher | Where-Object { $_ } | Select-Object -Unique)
            }
        }
        foreach ($notice in @(Get-Notices (Read-LogLines) $since)) { Add-Fact $report 'info' $notice }
        if ($service) { Add-Fact $report 'info' "Service of the launcher: $serviceBefore before, $(Get-ServiceText $service) afterwards" }
        if ($goesOn -eq $true) {
            foreach ($question in $Step.Ask) { $null = Read-Answer $question $report }
        }
    } catch {
        # The text of an error of Windows can hold a folder name, so only its kind is written down.
        Say "The script had an error in this step: $($_.Exception.Message)" 'Red'
        Add-Fact $report 'open' "The script had an error: $($_.Exception.GetType().Name), line $($_.InvocationInfo.ScriptLineNumber)"
    }
    Complete-Step $Step $report ('later' -eq $goesOn)
}

# The state and the name of a service, found by its program.
function Get-ServiceText([string]$Program) {
    if ($Program -eq '') { return '' }
    try {
        $service = @(Get-CimInstance -ClassName Win32_Service | Where-Object { $_.PathName -like "*\$Program*" })[0]
        if ($null -eq $service) { return 'not installed' }
        "$($service.Name) $($service.State)"
    } catch {
        'unknown'
    }
}

function Complete-Step($Step, $Report, [bool]$Later) {
    $verdict = Get-Verdict $Report.Facts.ToArray()
    if ($verdict -eq 'did not work') { $Report.Sentence = Read-Sentence }
    Set-StepResult $script:Notes $Step.Id $verdict $Report $Later
    Save-All
    $color = 'Green'
    if ($verdict -ne 'passed') { $color = 'Yellow' }
    foreach ($fact in $Report.Facts) {
        if ($fact.Mark -eq 'bad' -or $fact.Mark -eq 'open') { Say "   $($fact.Text)" 'Yellow' }
    }
    Say "Step $($Step.Number): $verdict. It is saved." $color
    if ($verdict -eq 'passed' -or $Later) { return 'next' }
    $choice = Read-Choice '[Enter] go on  [r] do this step again  [q] stop for now:' '', 'r', 'q'
    @{ '' = 'next'; 'r' = 'again'; 'q' = 'stop' }[$choice]
}

# What the owner should have at hand before the first step.
function Show-Preparation {
    $here = @(Get-Here)
    $left = @(Get-StepsLeft 1)
    Say
    Say "PLEASE PREPARE THIS. Then nobody has to stop in the middle (about $(Get-Minutes $left) min for part 1)." 'Green'
    Say ' - Close all games, and save your work. No game may run during the tests.'
    Say ' - Have your phone and your passwords ready, in case a launcher wants a new sign-in.'
    Say ' - Write down on paper which account is signed in to each launcher now.'
    if ($here -contains 'Steam') { Say ' - Steam: two accounts that Steam remembers.' }
    foreach ($kind in 'files', 'registry', 'credential', 'Store app') {
        $keys = @(Get-LaunchersOfKind $kind $here)
        if ($keys.Count -gt 0) {
            Say " - A second account, with its password, for one of these: $((@($keys | ForEach-Object { (Get-Launcher $_).Name })) -join ', ')."
        }
    }
    if ($here -contains 'Xbox' -or $here -contains 'Microsoft Store') { Say ' - Two Microsoft accounts for the Xbox app and the Microsoft Store.' }
    Say ' - One account of any launcher that may be signed out, to remove it.'
    if (Test-Path -LiteralPath $script:Files.TcNo) { Say ' - TcNo Account Switcher, closed. One account is imported from it.' }
    Say 'If something is missing, skip its step with "s".'
    Say 'You can stop after each step. The next start of test.cmd goes on there.'
    $null = Read-Line 'Press Enter when you are ready.'
}

# Before the script ends, the PC must not be in a state for tests.
function Stop-Tests {
    $report = New-Report
    if (Test-TestVersion) {
        Say 'The test version of RASwitcher is still installed. If you go on another day, it can stay. If not, take the version for users.' 'Yellow'
        Install-UserVersion $report 'You are about to stop.'
    }
    Restore-App
    Disable-Warning $report
    Save-All
    Say
    Say "The results are in $($script:Files.Results)" 'Green'
    Say 'There are no names of accounts in it, except if you have typed one.'
}

function Invoke-Tests {
    Say 'FINAL TESTS OF RASWITCHER' 'Green'
    Say 'The script leads you through the tests and writes the results into a file next to it.'
    Set-Files $PSScriptRoot
    $script:Steps = @(Get-Steps)
    $script:Notes = Read-Notes $script:Files.Notes
    foreach ($number in @($Repeat -split '[^0-9]+' | Where-Object { $_ })) {
        foreach ($step in @($script:Steps | Where-Object { $_.Number -eq [int]$number })) {
            $script:Notes.Steps.PSObject.Properties.Remove($step.Id)
        }
    }
    Remove-UserVariables
    Save-All
    try {
        if ($null -ne $script:Setups) { $script:Server = Start-Server $script:Setups }
        else {
            Say 'The folder "files" is missing or not complete. Unpack the whole download first, and start test.cmd there.' 'Yellow'
            if ((Get-InstalledVersion) -eq '') { return }
        }
        if ($script:Notes.TestCopyRuns) {
            Say 'The last run was stopped while RASwitcher ran with variables for tests. The script opens it again.' 'Yellow'
            # The test version needs the address of the server, or it would ask GitHub.
            Restore-AfterVariables
        }
        if ($null -eq (Get-StepResult $script:Notes 'install')) { Show-Preparation }
        foreach ($part in 1, 2, 3) {
            $left = @(Get-StepsLeft $part)
            if ($left.Count -eq 0) { continue }
            Say
            Say "PART $part. $($PartNames[$part])" 'Green'
            Say "$($left.Count) steps, about $(Get-Minutes $left) min. The results so far are saved."
            if ($part -gt 1 -and (Read-Choice '[y] go on with this part  [q] stop for now:' 'y', 'q') -eq 'q') { return }
            foreach ($step in @($script:Steps | Where-Object { $_.Part -eq $part })) {
                if (-not (Test-IsOpen $script:Notes $step.Id)) { continue }
                do { $then = Invoke-Step $step } while ($then -eq 'again')
                if ($then -eq 'stop') { return }
                if ($step.Id -eq 'install' -and (Get-InstalledVersion) -eq '') {
                    Say 'RASwitcher is not installed, so nothing else can be tested now.' 'Yellow'
                    return
                }
            }
        }
        Say
        Say 'All steps are done. Thank you!' 'Green'
    } finally {
        Stop-Tests
        Stop-Server
    }
}

# Two windows of this script would overwrite each other's notes.
function Start-Tests {
    $isFirst = $false
    $lock = New-Object Threading.Mutex $false, 'RASwitcher-final-tests', ([ref]$isFirst)
    try {
        if ($isFirst) { Invoke-Tests }
        else { Say 'The tests run already in another window. Go on there.' 'Yellow' }
    } finally {
        $lock.Dispose()
    }
}

$script:Server = $null
$script:Found = $null
$script:WindowsName = $null

if ($List) {
    Format-StepList
} elseif ($MyInvocation.InvocationName -ne '.') {
    Start-Tests
}
