$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargo = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw 'Missing package version.' }
$folder = Join-Path $root "releases\$($Matches[1])-clean"
$binary = Join-Path $folder 'ReLauncher.exe'
$expected = (Get-Content -LiteralPath (Join-Path $folder 'SHA256SUMS.txt'))[0]
if ($expected -ne "$( (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash )  ReLauncher.exe") {
    throw 'Build verification failed.'
}
if (-not (Get-Command WindowsSandbox.exe -ErrorAction SilentlyContinue)) {
    throw 'Windows Sandbox is unavailable. Use test.bat for the local suite.'
}
$work = Join-Path $root ('.qa\wsb-' + [guid]::NewGuid().ToString('N'))
$mapped = New-Item -ItemType Directory -Path (Join-Path $work 'bin') -Force
Copy-Item -LiteralPath $binary -Destination $mapped.FullName
$xmlPath = [System.Security.SecurityElement]::Escape($mapped.FullName)
$wsb = Join-Path $work 'ReLauncher.wsb'
@"
<Configuration>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$xmlPath</HostFolder>
      <SandboxFolder>C:\LauncherQA</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>cmd.exe /c "C:\LauncherQA\ReLauncher.exe --self-test &amp;&amp; C:\LauncherQA\ReLauncher.exe"</Command></LogonCommand>
</Configuration>
"@ | Set-Content -Encoding UTF8 -LiteralPath $wsb
Start-Process -FilePath $wsb
