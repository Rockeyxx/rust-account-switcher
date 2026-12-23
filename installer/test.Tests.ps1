<#
Tests of test.ps1. They need no Windows PC and no launcher: PowerShell 7 on Linux runs them as well.
The last part does all steps of part 1 on a made-up PC in a temporary folder. Nothing of the real PC
is started, changed or read there.

    powershell -NoProfile -ExecutionPolicy Bypass -File installer/test.Tests.ps1
#>
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$Here = $PSScriptRoot
$Repository = Split-Path -Parent $Here
$ScriptPath = Join-Path $Here 'test.ps1'
$script:Failed = 0

function Test([string]$Name, [scriptblock]$Body) {
    try {
        & $Body
        Write-Host "ok      $Name"
    } catch {
        $script:Failed++
        Write-Host "FAILED  $Name" -ForegroundColor Red
        Write-Host "        $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" -ForegroundColor Red
        Write-Host $_.ScriptStackTrace
    }
}

function Assert-Equal($Actual, $Expected, [string]$What = '') {
    $a = @($Actual) -join "`n"
    $b = @($Expected) -join "`n"
    if ($a -cne $b) { throw "$What is not as expected.`n--- is:`n$a`n--- should be:`n$b" }
}

function Assert-True($Value, [string]$What) {
    if (-not $Value) { throw "not true: $What" }
}

function Read-All([string]$Path) { [IO.File]::ReadAllText($Path).Replace("`r`n", "`n") }

# --- The syntax, before the script is read

$errors = $null
$tokens = $null
$tree = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$tokens, [ref]$errors)

Test 'the script has no mistake in its syntax' { Assert-Equal @($errors | ForEach-Object { $_.Message }) @() 'the syntax' }

Test 'the script has only ASCII letters, which Windows PowerShell reads correctly' {
    foreach ($name in 'test.ps1', 'test.cmd') {
        Assert-True ((Read-All (Join-Path $Here $name)) -cnotmatch '[^\x00-\x7F]') $name
    }
}

Test 'the script has nothing that Windows PowerShell 5.1 does not know' {
    # PowerShell 7 would accept these.
    $names = 'QuestionQuestion', 'QuestionQuestionEquals', 'QuestionDot', 'QuestionLBracket', 'QuestionMark', 'AndAnd', 'OrOr'
    Assert-Equal @($tokens | Where-Object { $names -contains [string]$_.Kind } | ForEach-Object { "line $($_.Extent.StartLineNumber)" }) @() 'new operators'
}

Test 'the script never does what it promises not to do' {
    $commands = @($tree.FindAll({ param($node) $node -is [Management.Automation.Language.CommandAst] }, $true) | ForEach-Object { $_.GetCommandName() })
    foreach ($name in 'Stop-Process', 'taskkill', 'Remove-Item', 'del', 'rm', 'Set-ItemProperty', 'New-ItemProperty', 'Remove-ItemProperty',
        'Clear-Content', 'Stop-Service', 'Invoke-WebRequest', 'Invoke-RestMethod', 'Invoke-Expression', 'Stop-Computer', 'cmd', 'reg') {
        Assert-True ($commands -notcontains $name) "no $name"
    }
    $text = Read-All $ScriptPath
    foreach ($word in 'SendKeys', 'SendInput', 'mouse_event', 'keybd_event', 'CredRead', 'CredEnumerate', 'loginusers', 'local.vdf') {
        Assert-True ($text -notlike "*$word*") "no $word"
    }
    # A program is only ended by its process, in one place.
    Assert-Equal ([regex]::Matches($text, '\.Kill\(').Count) 1 'the number of places that end a program'
    # The question of the uninstaller could lose every login, so it is started only in one place and never asks.
    $starts = @($tree.FindAll({ param($node) $node -is [Management.Automation.Language.CommandAst] -and $node.Extent.Text -like '*unins*' }, $true) |
        Where-Object { 'Start-Program', 'Start-App', 'Start-Process' -contains $_.GetCommandName() } | ForEach-Object { $_.Extent.Text })
    Assert-Equal $starts @("Start-Program `$uninstaller '/SILENT /NORESTART'") 'the start of the uninstaller'
}

. $ScriptPath

# --- The log

$SteamLog = [IO.File]::ReadAllLines((Join-Path $Here 'test-logs/steam.log'))
$MicrosoftLog = [IO.File]::ReadAllLines((Join-Path $Here 'test-logs/microsoft.log'))

Test 'every line of the samples is understood' {
    foreach ($line in $SteamLog + $MicrosoftLog) { Assert-True ($null -ne (ConvertFrom-LogLine $line)) $line }
}

Test 'the jobs of a day with Steam' {
    $jobs = ConvertTo-Jobs $SteamLog
    Assert-Equal @($jobs | ForEach-Object { "$(Get-JobKind $_), $($_.Result), $($_.Failure)" }) @(
        'switch, ok, ', 'switch, ok, ', 'cancelled, Cancelled, Cancelled', 'add, ok, ', 'switch, ok, ', 'renewal, ok, ',
        'switch, ok, ', 'switch, ok, ', 'switch, FullScreen, FullScreen', 'switch, , ', 'put back, ok, ') 'the jobs'
    Assert-Equal (Format-Job $jobs[0]) "Steam: switch, ok, 8.0 s (closing 0.0 s, the app's own part 0.0 s)" 'a switch'
    Assert-Equal (Format-Job $jobs[9]) 'Steam: switch, without an end' 'the ended app'
}

Test 'the jobs of the Xbox app and the Store' {
    $jobs = ConvertTo-Jobs $MicrosoftLog
    Assert-Equal @($jobs | ForEach-Object { "$($_.Launcher), $(Get-JobKind $_), $($_.Result)" }) @(
        'Xbox, add, ok', 'Xbox, switch, ok', 'Xbox, switch, ok', 'Microsoft Store, add, ok', 'Microsoft Store, switch, ok',
        'Microsoft Store, switch, ok', 'Xbox, switch, SwitchFailed') 'the jobs'
    Assert-Equal (Format-Job $jobs[1]) "Xbox: switch, ok, 2.7 s (closing 2.5 s, the app's own part 0.2 s)" 'a switch'
    Assert-Equal (Format-Job $jobs[6]) "Xbox: switch, SwitchFailed, because of 87, 2.7 s (closing 2.5 s, the app's own part 0.1 s)" 'a failure'
}

Test 'a refused login is not a switch' {
    $steps = 'Checking', 'Closing', 'Saving', 'Writing', 'Starting', 'Confirming', 'WaitingForSignIn'
    $lines = @('2026-12-22T06:00:00.000Z job launcher="Steam"') + @($steps | ForEach-Object { "2026-12-22T06:00:01.000Z step step=`"$_`"" }) +
        '2026-12-22T06:00:02.000Z end result="ok" seconds=2'
    $jobs = ConvertTo-Jobs $lines
    Assert-Equal (Get-JobKind $jobs[0]) 'refused' 'the kind'
    $report = New-Report
    Add-JobFacts $report $jobs 'Steam' @{ 'switch' = 1 }
    Assert-Equal (Get-Verdict $report.Facts.ToArray()) 'did not work' 'the verdict'
}

Test 'only jobs from this time on count, and other lines do not disturb' {
    $since = [DateTime]::new(2026, 12, 22, 6, 2, 0, [DateTimeKind]::Utc)
    $lines = @('', 'something else', '2026-12-22T06:09:00.000Z ignored doing="refresh" code=5') + $SteamLog
    Assert-Equal (ConvertTo-Jobs $lines $since).Count 5 'the number of jobs'
    Assert-Equal (ConvertTo-Jobs @()).Count 0 'an empty log'
}

Test 'the other lines of the log are counted' {
    $lines = @(1..3 | ForEach-Object { "2026-12-22T06:00:0$_.000Z ignored doing=`"show_notification`" code=5" }) + $SteamLog
    Assert-Equal (Get-Notices $lines ([DateTime]::new(2026, 12, 22, 6, 0, 2, [DateTimeKind]::Utc))) 'In the log 2 times: ignored doing show_notification, code 5' 'the notices'
    Assert-Equal @(Get-Notices $SteamLog ([DateTime]::MinValue)).Count 0 'a log without them'
}

Test 'nothing but fixed words gets out of the log' {
    foreach ($line in '2026-12-22T06:00:00.000Z job launcher="C:\Folder\grizzly"', '2026-12-22T06:00:00.000Z job launcher="grizzly@example.com"') {
        Assert-Equal (ConvertFrom-LogLine $line).Details['launcher'] 'unreadable' $line
    }
}

# --- What it decides

Test 'nothing counts as passed only because nobody has looked' {
    $marks = { param($list) Get-Verdict @($list | ForEach-Object { [pscustomobject]@{ Mark = $_; Text = '' } }) }
    Assert-Equal (& $marks @()) 'not checked' 'no facts'
    Assert-Equal (& $marks @('info')) 'not checked' 'only information'
    Assert-Equal (& $marks @('ok', 'info')) 'passed' 'one right thing'
    Assert-Equal (& $marks @('ok', 'open')) 'not checked' 'one open thing'
    Assert-Equal (& $marks @('ok', 'open', 'bad')) 'did not work' 'one wrong thing'
}

Test 'the log decides about the jobs of a step' {
    $jobs = ConvertTo-Jobs $SteamLog
    $verdict = {
        param($These, $Want)
        $report = New-Report
        Add-JobFacts $report $These 'Steam' $Want
        Get-Verdict $report.Facts.ToArray()
    }
    Assert-Equal (& $verdict $jobs[0..1] @{ 'switch' = 2 }) 'passed' 'two switches'
    Assert-Equal (& $verdict $jobs[0..0] @{ 'switch' = 2 }) 'not checked' 'one of two'
    Assert-Equal (& $verdict @() @{ 'switch' = 2 }) 'not checked' 'an empty log'
    Assert-Equal (& $verdict $jobs[8..8] @{ 'switch' = 1 }) 'did not work' 'a failed switch'
    Assert-Equal (& $verdict $jobs[6..7] @{ 'switch' = 2 }) 'not checked' 'an account that was not confirmed'
    Assert-Equal (& $verdict $jobs[5..5] @{ 'renewal' = 1 }) 'passed' 'a renewal'
    Assert-Equal (& $verdict $jobs[9..10] @{ 'put back' = 1 }) 'passed' 'the way back after a crash'
    Assert-Equal (& $verdict (ConvertTo-Jobs $MicrosoftLog) @{ 'switch' = 1 }) 'not checked' 'another launcher'
}

Test 'the check of the logins is moved to 19 days' {
    Assert-Equal @(209, 40, 20, 19, 5, 0 | ForEach-Object { Get-DaysToMove $_ }) @(190, 21, 1, 0, 0, 0) 'the days'
}

# --- The same names and words everywhere

Test 'the launchers are those of the app' {
    $source = Read-All (Join-Path $Repository 'crates/core/src/launcher.rs')
    $keys = [regex]::Match($source, '(?s)pub const KEYS: \[&str; 30\] = \[(.*?)\];').Groups[1].Value
    $keys = @([regex]::Matches($keys, '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value })
    Assert-Equal @($Launchers | ForEach-Object { $_.Key } | Sort-Object) @($keys | Sort-Object) 'the keys'

    $names = [regex]::Match((Read-All (Join-Path $Repository 'crates/core/src/recipe/catalog.rs')), '(?s)pub fn shown_name.*?\n\}').Value
    foreach ($name in [regex]::Matches($names, '"([^"]+)" => "([^"]+)"')) {
        Assert-Equal (Get-Launcher $name.Groups[1].Value).Name $name.Groups[2].Value 'the shown name'
    }

    $recipes = (Read-All (Join-Path $Repository 'crates/core/data/Platforms.json') | ConvertFrom-Json).Platforms
    $hidden = @()
    foreach ($recipe in $recipes.PSObject.Properties) {
        $launcher = Get-Launcher $recipe.Name
        Assert-True ($null -ne $launcher) $recipe.Name
        if ($recipe.Value.PSObject.Properties['DisabledByDefault'] -and $recipe.Value.DisabledByDefault) { $hidden += $recipe.Name }
        if ($launcher.Kind -eq 'Store app' -or $recipe.Name -eq 'Roblox') { continue }
        foreach ($path in @($recipe.Value.ExeLocationDefault)) { Assert-True ($launcher.Paths -contains $path) "$($recipe.Name) at $path" }
    }
    Assert-Equal @($HiddenAtFirst | Sort-Object) @($hidden | Sort-Object) 'the hidden launchers'
}

Test 'TESTS.md has the same steps, numbers and words' {
    $document = Read-All (Join-Path $Here 'TESTS.md')
    $list = Format-StepList
    Assert-True ($document.Contains($list)) 'TESTS.md is up to date. Write the steps again with: test.ps1 -List'
}

Test 'the steps are complete' {
    $steps = @(Get-Steps)
    Assert-Equal @($steps | Group-Object Id | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Name }) @() 'IDs that are there twice'
    foreach ($step in $steps) {
        Assert-True ($step.SignIn.Length -lt 70 -and ($step.Needs -notlike '* *' -or $step.Needs -like 'launcher:*' -or $step.Needs -eq 'kind:Store app')) $step.Id
        Assert-True ($step.Minutes -gt 0 -and $step.Do.Count -gt 0) $step.Id
        Assert-True ($step.Run -eq '' -or (Get-Command $step.Run)) $step.Run
        Assert-True ($step.Ask.Count -gt 0 -or $step.Run -ne '') "$($step.Id) has a question or checks something"
    }
    foreach ($check in 1..10) { Assert-True (@($steps | Where-Object { $_.Checks -contains $check }).Count -gt 0) "check $check" }
}

Test 'the words of the app are the ones in the steps' {
    $app = @('texts.rs', 'app.rs') | ForEach-Object { Read-All (Join-Path $Repository "crates/app/src/$_") }
    $app += Get-ChildItem (Join-Path $Repository 'crates/app/ui') -Filter '*.slint' | ForEach-Object { Read-All $_.FullName }
    $app = $app -join "`n"
    $text = Read-All $ScriptPath
    foreach ($words in 'Add account', 'Remove account', 'Add launcher', 'Renew now', 'Renew both', 'Later', 'Switch anyway',
        'Restart as administrator', 'This update is not genuine', 'Show an example', "While you're away", 'Renew automatically',
        'Start with Windows', 'Choose program', 'Choose folder', 'Clear', 'Already here', 'Needs a new sign-in', 'Login lasts',
        'A game is running', 'before a login ends', 'Quit completely', 'Keep usage stats', 'When I close this window', 'Import', 'Change', 'Stats', 'Cancel') {
        Assert-True ($app.Contains($words)) "the app says: $words"
        Assert-True ($text.Contains($words)) "the script says: $words"
    }
}

# --- The server for the update

function Get-FromServer($Server, [string]$Name) {
    $client = New-Object Net.Sockets.TcpClient '127.0.0.1', ([uri]$Server.Address).Port
    try {
        $stream = $client.GetStream()
        $question = [Text.Encoding]::ASCII.GetBytes("GET /$Name HTTP/1.1`r`nHost: 127.0.0.1`r`n`r`n")
        $stream.Write($question, 0, $question.Length)
        $memory = New-Object IO.MemoryStream
        $stream.CopyTo($memory)
        [Text.Encoding]::GetEncoding(28591).GetString($memory.ToArray())
    } finally {
        $client.Close()
    }
}

function New-TestFolder {
    $folder = Join-Path ([IO.Path]::GetTempPath()) "raswitcher-tests-$([Guid]::NewGuid().ToString('N'))"
    foreach ($name in 'local', 'roaming', 'files/demo') { $null = [IO.Directory]::CreateDirectory((Join-Path $folder $name)) }
    foreach ($version in '0.0.1', '0.10.0') { Write-Text (Join-Path $folder "files/RASwitcher-$version-setup.exe") "installer $version" }
    Write-Text (Join-Path $folder 'files/RASwitcher-0.10.0-setup.exe.minisig') 'signature'
    Write-Text (Join-Path $folder 'files/test.pub') "untrusted comment: a key`nRWQkey"
    Write-Text (Join-Path $folder 'files/demo/raswitcher.exe') 'demo'
    $env:LOCALAPPDATA = Join-Path $folder 'local'
    $env:APPDATA = Join-Path $folder 'roaming'
    $folder
}

$OldLocal = $env:LOCALAPPDATA
$OldRoaming = $env:APPDATA

Test 'the server answers like GitHub, and can hand out a damaged file' {
    $setups = Get-Setups (Join-Path (New-TestFolder) 'files')
    Assert-Equal "$($setups.Test.Version) $($setups.New.Version) $($setups.Key)" '0.0.1 0.10.0 RWQkey' 'the installers'
    $server = Start-Server $setups
    try {
        $answer = Get-FromServer $server 'latest'
        Assert-True $answer.StartsWith("HTTP/1.1 200 OK`r`n") 'the answer about the newest version'
        $json = $answer.Substring($answer.IndexOf('{')) | ConvertFrom-Json
        Assert-Equal $json.tag_name 'v0.10.0' 'the tag'
        Assert-Equal @($json.assets | ForEach-Object { $_.name }) @('RASwitcher-0.10.0-setup.exe', 'RASwitcher-0.10.0-setup.exe.minisig') 'the files'
        foreach ($asset in $json.assets) { Assert-Equal ([uri]$asset.browser_download_url).Host '127.0.0.1' 'the address' }
        $good = Get-FromServer $server 'RASwitcher-0.10.0-setup.exe'
        Assert-True $good.EndsWith('installer 0.10.0') 'the installer'
        $server.Shared.Damage = $true
        $bad = Get-FromServer $server 'RASwitcher-0.10.0-setup.exe'
        Assert-True ($bad.Length -eq $good.Length -and $bad -cne $good) 'the damaged installer'
        Assert-True (Get-FromServer $server 'RASwitcher-0.10.0-setup.exe.minisig').EndsWith('signature') 'the signature'
        Assert-True (Get-FromServer $server '../test.ps1').StartsWith('HTTP/1.1 404') 'no other file'
        Assert-Equal $server.Shared.Asked['latest'] 1 'the number of questions'
    } finally {
        $server.Shared.Stop = $true
    }
}

Test 'the digest of a folder sees a changed time, and not only the size' {
    $folder = New-TestFolder
    $before = Get-FolderDigest $folder
    Assert-Equal (Get-FolderDigest $folder).Hash $before.Hash 'the same folder'
    [IO.File]::SetLastWriteTimeUtc((Join-Path $folder 'files/test.pub'), [DateTime]::UtcNow.AddMinutes(-5))
    Assert-True ((Get-FolderDigest $folder).Hash -ne $before.Hash) 'another time'
}

Test 'only a copy of RASwitcher can be ended' {
    $own = Get-Process -Id $PID
    Assert-Equal (Stop-TestCopy $own) $false 'this PowerShell'
}

# --- A made-up PC and a made-up owner. The functions of the script that touch the PC are replaced.

$script:World = $null

function New-World([string]$Folder) {
    $script:World = @{
        Folder = $Folder; Installed = ''; Runs = $false; Starts = @(); Copy = $null; Given = @{}
        Answers = @{}; Asked = @(); Keys = @{}; UpdateWorks = $true; Interrupted = $false; Stops = ''
        Warns = $false; FailsFirst = $false; Busy = 1
    }
}

function Test-Launcher($Launcher) { 'Steam', 'Riot Games', 'Epic Games', 'Spotify (Windows Store)', 'Xbox', 'Microsoft Store' -contains $Launcher.Key }
function Test-AppRuns { $script:World.Runs }
function Test-KeyPressed { $false }
function Test-TcNoRuns { $false }
function Get-Ram([int]$Id) { 21.5 }
function Get-IdleSeconds { if ($script:World.Busy -gt 0) { $script:World.Busy--; 5 } else { 3600 } }
function Get-DailyTaskCount { [int]($script:World.Warns -and $script:World.Installed -ne '') }
function Get-ServiceText([string]$Program) { '' }
function Remove-UserVariables { }
function Test-RegistryKey([string]$Key) { $script:World.Installed -ne '' }
function Get-RegistryText([string]$Key, [string]$Name) {
    if ($Name -eq 'DisplayVersion') { return $script:World.Installed }
    if ($Name -eq 'UninstallString') { return "`"$(Join-Path (Split-Path -Parent $script:Files.Program) 'unins000.exe')`"" }
    if ($Name -eq '(default)') { return "`"$($script:Files.Program)`" --link `"%1`"" }
    ''
}

function Set-Installed([string]$Version) {
    $script:World.Installed = $Version
    $folder = Split-Path -Parent $script:Files.Program
    $files = @('raswitcher.exe', 'about.html', 'LICENSE', 'NOTICE.md', 'unins000.exe' | ForEach-Object { Join-Path $folder $_ }) + $script:Files.StartMenu
    foreach ($file in $files) {
        if ($Version -eq '') { [IO.File]::Delete($file) }
        else {
            $null = [IO.Directory]::CreateDirectory((Split-Path -Parent $file))
            Write-Text $file $Version
        }
    }
    $null = [IO.Directory]::CreateDirectory($script:Files.Logs)
}

function New-Process([bool]$Exited) {
    $process = [pscustomobject]@{ Id = 1; HasExited = $Exited; MainWindowHandle = [IntPtr]1; TotalProcessorTime = [TimeSpan]::Zero }
    $process | Add-Member ScriptMethod Refresh { }
    $process | Add-Member ScriptMethod CloseMainWindow { $this.HasExited = $true; $true }
    $process | Add-Member ScriptMethod WaitForExit { $true }
    $process
}

function Start-Program([string]$Path, [string]$Arguments = '', [hashtable]$Variables = @{}) {
    $name = [IO.Path]::GetFileName($Path)
    $names = @($Variables.Keys | Sort-Object | ForEach-Object { $_.Replace('RASWITCHER_', '') }) -join ' '
    $script:World.Starts += "$name $Arguments [$names]"
    if ($name -match '-(\d.*)-setup') { Set-Installed $Matches[1] }
    elseif ($name -eq 'unins000.exe') {
        Set-Installed ''
        # Without /SILENT it asks, and this owner always answers Yes.
        if (@($Arguments -split ' ') -notcontains '/SILENT') { [IO.Directory]::Delete($script:Files.Data, $true) }
    }
    elseif ($Arguments -eq '--quit') { $script:World.Runs = $false }
    elseif ($Arguments -eq '--daily') { return New-Process $true }
    elseif ($Arguments -ne '--demo') {
        Assert-True (-not $script:World.Runs) 'RASwitcher was not started twice'
        $script:World.Runs = $true
        $script:World.Copy = $names
        if ($script:World.Interrupted) {
            $script:World.Interrupted = $false
            Write-Job $SteamLog 'put back' $script:World.Launcher
        }
    }
    New-Process ($name -ne 'raswitcher.exe')
}

function Stop-TestCopy($Process) {
    Assert-True ($script:World.Copy -like '*PAUSE*') 'only the copy with RASWITCHER_PAUSE is ended'
    $script:World.Runs = $false
    $script:World.Interrupted = $true
    $true
}

# Writes a job of the sample into the log of the made-up PC, with the time of now.
function Write-Job([string[]]$Sample, [string]$Kind, [string]$Launcher, [bool]$WithEnd = $true) {
    $job = @((ConvertTo-Jobs $Sample) | Where-Object { (Get-JobKind $_) -eq $Kind -and ($null -ne $_.Ended) -eq $WithEnd })[0]
    $shift = [DateTime]::UtcNow - $job.Began
    $text = "$($job.Began.Add($shift).ToString('yyyy-MM-ddTHH:mm:ss.fff'))Z job launcher=`"$Launcher`"`n"
    foreach ($step in $job.Steps) { $text += "$($step.Time.Add($shift).ToString('yyyy-MM-ddTHH:mm:ss.fff'))Z step step=`"$($step.Name)`"`n" }
    if ($WithEnd) { $text += "$($job.Ended.Add($shift).ToString('yyyy-MM-ddTHH:mm:ss.fff'))Z end result=`"$($job.Result)`" seconds=1`n" }
    [IO.File]::AppendAllText((Join-Path $script:Files.Logs 'raswitcher.log'), $text)
}

# While the script waits, the owner does what the step says.
function Wait-Moment([int]$Milliseconds) {
    if ($Milliseconds -ge 1000) { return }
    # PowerShell finds $Step and $launcher in the functions that wait.
    $id = $Step.Id
    if ($script:World.Given[$id]) { Start-Sleep -Milliseconds 1; return }
    $script:World.Given[$id] = $true
    if ($Step.Run -eq 'Invoke-CrashStep') {
        $script:World.Launcher = $key
        if ($script:World.FailsFirst) { Write-Job $SteamLog 'switch' $key }
        Write-Job $SteamLog 'switch' $key $false
    } elseif ($id -eq 'steam-renew') { Write-Job $SteamLog 'renewal' 'Steam' }
    elseif ($id -eq 'import') { 1..2 | ForEach-Object { Write-Job $SteamLog 'switch' 'Epic Games' } }
    elseif ($id -eq 'update') {
        if ($shared.Damage) { throw 'the script waits for the damaged update' }
        if ($script:World.UpdateWorks) { Set-Installed '0.10.0' }
    } else {
        $sample = $SteamLog
        if ('Xbox', 'Microsoft Store' -contains $launcher) { $sample = $MicrosoftLog }
        foreach ($kind in $Step.Jobs.Keys) { 1..$Step.Jobs[$kind] | ForEach-Object { Write-Job $sample $kind $launcher } }
    }
}

# The owner. Answers can be given for a step; everything else goes well.
function Read-Line([string]$Prompt) {
    $step = Get-Variable -Name Step -ValueOnly -ErrorAction SilentlyContinue
    $id = ''
    if ($null -ne $step) { $id = $step.Id }
    $script:World.Asked += "$($id): $Prompt"
    Assert-True ($script:World.Asked.Count -lt 1000) 'the script does not ask without an end'
    $given = $script:World.Answers["$($id): $Prompt"]
    if ($null -ne $given) { return $given }
    if ($Prompt -like '*[[]Enter] begin*') {
        if ($id -eq $script:World.Stops) { return 'q' }
        return ''
    }
    if ($Prompt -like 'Is it on already?*') { return @('n', 'y')[[int]$script:World.Warns] }
    if ($Prompt -like 'Turn it on, *') { $script:World.Warns = $true }
    if ($Prompt -like '* off again, and press Enter.') { $script:World.Warns = $false }
    if ($Prompt -like '*[[]y] go on with this part*') { return 'q' }
    if ($Prompt -like 'Smallest number*') { return '205' }
    if ($Prompt -like '*[[]1] "... renewed"*') { return '2' }
    if ($Prompt -like '*[[]y] start it*' -and $id -ne 'update') { return 'n' }
    if ($Prompt -like '*[[]y]*') { return 'y' }
    ''
}

function Start-MadeUpTests([string]$Folder) {
    $script:Found = $null
    $script:WindowsName = 'Windows of the tests'
    $script:Repeat = ''
    # The script takes its own folder. Here it is the one of the made-up PC.
    & {
        $body = ${function:Invoke-Tests}.ToString().Replace('$PSScriptRoot', '$Folder')
        . ([scriptblock]::Create($body))
    } 6> $null
}

function Get-Verdicts([int]$Part) {
    foreach ($step in @($script:Steps | Where-Object { $_.Part -eq $Part })) {
        $result = Get-StepResult $script:Notes $step.Id
        if ($null -eq $result) { "$($step.Id): not begun" } else { "$($step.Id): $($result.Verdict)" }
    }
}

$AllGood = @(
    'install: passed', 'start: passed', 'steam-switch: passed', 'steam-cancel: passed', 'steam-renew: passed', 'kind-files: passed',
    'kind-registry: left out', 'kind-credential: passed', 'kind-store-app: passed', 'crash: passed', 'remove: passed', 'ms-xbox: passed',
    'ms-store: passed', 'import: passed', 'update: passed', 'uninstall: passed', 'measure: passed', 'back: passed')

Test 'part 1 on a made-up PC where everything works' {
    $folder = New-TestFolder
    $null = [IO.Directory]::CreateDirectory((Join-Path $folder 'roaming/TcNo Account Switcher'))
    New-World $folder
    Start-MadeUpTests $folder
    Assert-Equal (Get-Verdicts 1) $AllGood 'the verdicts'
    $results = Read-All (Join-Path $folder 'RASwitcher-test-results.txt')
    Assert-True ($results.Contains('Variables for tests: none are left')) 'no variables are left'
    Assert-True ($results.Contains('RASwitcher on this PC: 0.10.0')) 'the version for users is installed'
    Assert-True ($results.Contains('Launcher: Riot Games')) 'the launcher of a step'
    Assert-True (-not $results.Contains($folder)) 'no folder in the results'
    Assert-Equal $script:World.Copy '' 'the variables of the last copy'
    $paused = @($script:World.Starts | Where-Object { $_ -like '*PAUSE*' })
    Assert-Equal $paused @('raswitcher.exe  [PAUSE UPDATE_KEY UPDATE_URL]') 'the copy that is ended'
    Assert-True ($results.Contains('+ There is no daily task with the settings of a new installation')) 'no task at first'
    Assert-Equal ([regex]::Matches($results, 'With the warning turned on, there is a daily task').Count) 2 'the task of the warning'
    Assert-Equal ([regex]::Matches($results, 'With the warning turned off, the daily task is gone').Count) 2 'the setting is put back'
    Assert-True ($results.Contains('+ The daily task is gone as well')) 'the task after the uninstaller'
    Assert-Equal $script:World.Warns $false 'the warning is off again'
    Assert-Equal @($script:World.Starts | Where-Object { $_ -like 'unins*' }) @('unins000.exe /SILENT /NORESTART []') 'the uninstaller that asks nothing'
    Assert-True ($results.Contains('+ The saved accounts are still there')) 'the saved accounts'
    Assert-Equal @($script:World.Starts | Where-Object { $_ -like '*DAYS*' }) @('raswitcher.exe --daily [DAYS UPDATE_KEY UPDATE_URL]') 'the copy with other days'
}

Test 'the script stops after a step and goes on there' {
    $folder = New-TestFolder
    New-World $folder
    $script:World.Stops = 'steam-cancel'
    Start-MadeUpTests $folder
    Assert-Equal @(Get-Verdicts 1)[0..3] @('install: passed', 'start: passed', 'steam-switch: passed', 'steam-cancel: not begun') 'the first run'
    $results = Read-All (Join-Path $folder 'RASwitcher-test-results.txt')
    Assert-True ($results.Contains('THIS IS THE TEST VERSION')) 'the results name the test version'
    Assert-True ($results.Contains('Variables for tests: none are left')) 'no variables are left'
    $script:World.Stops = ''
    $begun = $script:World.Asked.Count
    Start-MadeUpTests $folder
    $asked = @($script:World.Asked | Select-Object -Skip $begun)
    Assert-True (@($asked | Where-Object { $_ -like 'steam-switch:*' }).Count -eq 0) 'a finished step does not come again'
    Assert-Equal (Get-Verdicts 1) $AllGood.Replace('import: passed', 'import: left out') 'the second run'
}

Test 'a run that was closed leaves no copy with variables for tests' {
    $folder = New-TestFolder
    New-World $folder
    Set-Files $folder
    Set-Installed '0.0.1'
    $script:World.Runs = $true
    $script:World.Copy = 'PAUSE'
    $notes = New-Notes
    $notes.TestCopyRuns = $true
    Write-Text $script:Files.Notes ($notes | ConvertTo-Json -Depth 8)
    $script:World.Stops = 'install'
    Start-MadeUpTests $folder
    $opened = @($script:World.Starts | Where-Object { $_ -like 'raswitcher.exe  *' })
    Assert-Equal $opened @('raswitcher.exe  [UPDATE_KEY UPDATE_URL]', 'raswitcher.exe  []') 'the copies at the beginning and at the end'
    Assert-Equal $script:World.Copy '' 'the variables of the copy that runs now'
    Assert-Equal $script:Notes.TestCopyRuns $false 'the notes'
}

Test 'an update that fails ends with the version for users' {
    $folder = New-TestFolder
    New-World $folder
    $script:World.UpdateWorks = $false
    $script:World.Answers['update: >'] = 'It did not open again'
    # The real waiting time is 5 minutes.
    $old = ${function:Wait-Until}
    ${function:Wait-Until} = [scriptblock]::Create($old.ToString().Replace('AddSeconds($Seconds)', 'AddSeconds([Math]::Min($Seconds, 1))'))
    Start-MadeUpTests $folder
    ${function:Wait-Until} = $old
    Assert-True ((Get-Verdicts 1) -contains 'update: did not work') 'the verdict'
    Assert-Equal $script:World.Installed '0.10.0' 'the installed version'
    Assert-True ($script:World.Starts -contains 'RASwitcher-0.10.0-setup.exe  []') 'the installer for users'
    Assert-Equal (Get-StepResult $script:Notes 'update').Sentence 'It did not open again' 'the words of the owner'
}

Test 'an update that is put off keeps the test version until the next day' {
    $folder = New-TestFolder
    New-World $folder
    $prompt = 'update: [y] yes  [n] no, also not after 15 seconds:'
    $script:World.Answers[$prompt] = 'n'
    Start-MadeUpTests $folder
    Assert-Equal $script:World.Installed '0.0.1' 'the installed version'
    foreach ($id in 'update', 'uninstall') { Assert-True (Get-StepResult $script:Notes $id).Later "$id comes again" }
    $script:World.Answers.Remove($prompt)
    Start-MadeUpTests $folder
    foreach ($id in 'update', 'uninstall') { Assert-True ((Get-Verdicts 1) -contains "$($id): passed") $id }
    Assert-Equal $script:World.Installed '0.10.0' 'the version at the end'
}

Test 'the crash step takes the switch that runs, and not one that has ended before' {
    $folder = New-TestFolder
    New-World $folder
    $script:World.FailsFirst = $true
    Start-MadeUpTests $folder
    Assert-True ((Get-Verdicts 1) -contains 'crash: passed') 'the verdict'
}

Test 'a warning that was on before stays on' {
    $folder = New-TestFolder
    New-World $folder
    $script:World.Warns = $true
    $null = [IO.Directory]::CreateDirectory((Join-Path $folder 'roaming/RASwitcher'))
    $null = [IO.Directory]::CreateDirectory((Join-Path $folder 'local/RASwitcher'))
    Start-MadeUpTests $folder
    Assert-Equal $script:World.Warns $true 'the setting'
    Assert-True ((Get-Verdicts 1) -contains 'start: passed') 'the daily task from before is not a mistake'
}

Test 'an incomplete download stops the script and closes the copy for tests' {
    $folder = New-TestFolder
    New-World $folder
    Write-Text (Join-Path $folder 'files/test.pub') 'untrusted comment: a key'
    Set-Files $folder
    Assert-Equal $script:Setups $null 'the installers'
    $script:World.Runs = $true
    $notes = New-Notes
    $notes.TestCopyRuns = $true
    Write-Text $script:Files.Notes ($notes | ConvertTo-Json -Depth 8)
    Start-MadeUpTests $folder
    Assert-Equal $script:World.Runs $false 'the copy for tests'
    Assert-Equal $script:World.Asked @() 'the questions'
    Assert-True (Test-Path -LiteralPath $script:Files.Results) 'the results'
}

Test 'the script runs only once at a time' {
    $script:Runs = 0
    $old = ${function:Invoke-Tests}
    ${function:Invoke-Tests} = { $script:Runs++ }
    $isFirst = $false
    $lock = New-Object Threading.Mutex $false, 'RASwitcher-final-tests', ([ref]$isFirst)
    Start-Tests 6> $null
    Assert-Equal $script:Runs 0 'a second window'
    $lock.Dispose()
    Start-Tests 6> $null
    Start-Tests 6> $null
    ${function:Invoke-Tests} = $old
    Assert-Equal $script:Runs 2 'one after the other'
}

Test 'an error in a step is noted without its text' {
    $folder = New-TestFolder
    New-World $folder
    $old = ${function:Get-FolderDigest}
    $null = [IO.Directory]::CreateDirectory((Join-Path $folder 'roaming/TcNo Account Switcher'))
    ${function:Get-FolderDigest} = { throw "cannot read $env:APPDATA" }
    Start-MadeUpTests $folder
    ${function:Get-FolderDigest} = $old
    Assert-True ((Get-Verdicts 1) -contains 'import: not checked') 'the verdict'
    foreach ($name in 'RASwitcher-test-results.txt', 'RASwitcher-test-notes.json') {
        Assert-True (-not (Read-All (Join-Path $folder $name)).Contains('raswitcher-tests-')) "no folder in $name"
    }
}

Test 'words with a mail address are asked for once more' {
    New-World 'x'
    $script:Typed = New-Object System.Collections.Generic.Queue[string]
    'Steam asked grizzly@example.com again', 'ID 123456789012345678', 'Steam asked again' | ForEach-Object { $script:Typed.Enqueue($_) }
    $old = ${function:Read-Line}
    ${function:Read-Line} = { $script:Typed.Dequeue() }
    $text = Read-Sentence 6> $null
    ${function:Read-Line} = $old
    Assert-Equal $text 'Steam asked again' 'the sentence'
}

Test 'damaged notes are kept, and the tests begin again' {
    $folder = New-TestFolder
    $path = Join-Path $folder 'notes.json'
    Write-Text $path '{ "Began": '
    Assert-Equal @((Read-Notes $path 6> $null).Named).Count 0 'new notes'
    Assert-True (Test-Path -LiteralPath "$path.damaged") 'the old notes'
    $notes = New-Notes
    $notes.Steps | Add-Member -NotePropertyName 'install' -NotePropertyValue ([pscustomobject]@{ Verdict = 'passed' })
    Write-Text $path ($notes | ConvertTo-Json -Depth 8)
    $notes = Read-Notes $path 6> $null
    Assert-Equal (Get-StepResult $notes 'install') $null 'a result with missing parts'
    Assert-Equal $notes.TestCopyRuns $true 'a copy for tests can still run'
}

$env:LOCALAPPDATA = $OldLocal
$env:APPDATA = $OldRoaming
Write-Host
if ($script:Failed -gt 0) {
    Write-Host "$script:Failed tests failed" -ForegroundColor Red
    exit 1
}
Write-Host 'All tests passed'
