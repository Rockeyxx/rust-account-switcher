# Gets Inno Setup for a build on GitHub, and gives the next steps its compiler as INNO_ISCC.
$ErrorActionPreference = 'Stop'

$version = '7.1.1'
$sha256 = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'

$name = "innosetup-$version-x64.exe"
$out = Join-Path $env:RUNNER_TEMP $name
Invoke-WebRequest -Uri "https://github.com/jrsoftware/issrc/releases/download/is-$($version -replace '\.', '_')/$name" -OutFile $out
$actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash.ToLowerInvariant()
if ($actual -ne $sha256) { throw "Inno Setup SHA-256 mismatch: expected $sha256, got $actual" }

$folder = Join-Path $env:RUNNER_TEMP 'inno-setup'
$options = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/SP-', '/NORESTART', '/CURRENTUSER', "/DIR=`"$folder`""
$process = Start-Process -FilePath $out -ArgumentList $options -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Inno Setup installer exited with code $($process.ExitCode)" }
"INNO_ISCC=$(Join-Path $folder 'ISCC.exe')" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
