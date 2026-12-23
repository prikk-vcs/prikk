# Windows installer/uninstaller handoff v1 Part 6a, item 5: the CI test for install.ps1/
# uninstall.ps1, run on the Windows runner. Not scanned by `reference-check`/`boundary-check`'s
# strict shell grammar (`.ps1` is outside `scannable_reference_file`'s `md|yml|yaml|sh` set,
# `tools/release-policy/src/reference.rs`), the same reason `scripts/gates.py` is a `.py` file
# rather than a `.sh` one (see that script's own top-of-file comment): this test needs real
# branching (scenarios, red/green controls, loops over PATH entries), which the project's own
# closed, line-based command grammar cannot express.
#
# Written to run correctly under both Windows PowerShell 5.1 and PowerShell 7 -- no ternary (?:),
# no null-coalescing (??), no pipeline-chain operators (&&/||), all PowerShell 7-only syntax. The
# CI job invokes this script twice, once under each engine (`powershell.exe` and `pwsh`), so the
# whole cycle below -- happy path and all controls -- runs for real under both.
#
# No PowerShell interpreter was available in the development environment this script was written
# in (no `pwsh`/`powershell` on the Linux machine used for this round -- checked, not assumed), so
# this script has only been reviewed by hand against install.ps1/uninstall.ps1's own logic; its
# first real execution is this CI job, which the architect reads per the handoff's own working
# rule ("a workflow change is read on CI by the architect").
#
# Part 6a2 (review 0.54.0-step-3-part-6a-review-v1, condition C3): every installer invocation below
# launches `$enginePath`, not a hardcoded `powershell` -- `(Get-Process -Id $PID).Path` is the
# current process's own executable path, `powershell.exe` when this test script itself runs under
# Windows PowerShell 5.1 and `pwsh.exe` when it runs under PowerShell 7 (the review's own suggested
# mechanism). Before this fix, every installer run here was launched as literal `powershell`
# regardless of which engine ran this test script, so the CI job's own "PowerShell 7" pass never
# actually exercised install.ps1/uninstall.ps1 under PowerShell 7 at all, only under 5.1, twice.
# `$LASTEXITCODE` keeps working unchanged either way: it is set by invoking an external executable,
# which `& $enginePath -File ...` still is regardless of which engine `$enginePath` resolves to.

param(
  [Parameter(Mandatory = $true)]
  [string]$DistDir
)

$ErrorActionPreference = 'Stop'
$script:FailureCount = 0
$enginePath = (Get-Process -Id $PID).Path

# Part 6a4 (review 0.54.0-step-3-part-6a3-review-v1, condition C1): prints how long the PREVIOUS
# section took, right before announcing the next one -- a Get-Date diff against the module-scope
# timestamp this function itself sets on every call, the same $script: pattern $script:FailureCount
# already uses in this file. This is deliberately simple (no profiling framework): the point is
# only that the next real CI log shows plainly that the old per-server ~2-minute gaps (condition
# C1, Stop-StaticFileServer below) are gone, not a precise timing tool. Because the script's own
# "Summary" section (near the end of this file) is itself announced via this same function, that
# call's own elapsed-time line reports Control 5's own section time -- so the final section's
# elapsed time is printed "right before the Summary output" for free, with no separate case needed.
$script:LastSectionTime = $null
function Write-Section([string]$Title) {
  if ($null -ne $script:LastSectionTime) {
    $elapsedSeconds = ((Get-Date) - $script:LastSectionTime).TotalSeconds
    Write-Host ("  (previous section took {0:N1}s)" -f $elapsedSeconds) -ForegroundColor DarkGray
  }
  Write-Host ""
  Write-Host "==== $Title ====" -ForegroundColor Cyan
  $script:LastSectionTime = Get-Date
}

function Assert-True([bool]$Condition, [string]$Message) {
  if ($Condition) {
    Write-Host "  PASS: $Message" -ForegroundColor Green
  } else {
    Write-Host "  FAIL: $Message" -ForegroundColor Red
    $script:FailureCount = $script:FailureCount + 1
  }
}

# A minimal static file server, started in its own background job (its own process, in Windows
# PowerShell -- a live .NET object such as HttpListener cannot cross that boundary, so the
# listener is created *inside* the job's own scriptblock, not passed in). Binding to
# "http://localhost:<port>/" (not a wildcard host) does not require administrator rights or a URL
# ACL reservation on Windows -- a documented HttpListener exception, not something this script
# measured here.
# Part 6a4 (review 0.54.0-step-3-part-6a3-review-v1, condition C1): the loop now recognises a
# GET /__stop request and breaks out of its own `while ($listener.IsListening)` loop right away,
# instead of relying solely on `Stop-StaticFileServer`'s old `Stop-Job`, which cannot interrupt the
# blocking `$listener.GetContext()` call below and so waited out PowerShell's own ~2-minute
# forced-stop grace period for every server this script starts (confirmed per-server cost in the
# review: "Control 4, with several servers, took 8 minutes" for its four servers). Both exit paths
# out of the loop -- the new `/__stop` break and the pre-existing `catch { break }` -- now also
# stop and close the listener explicitly, which the pre-6a4 code never did on either path.
function Start-StaticFileServer([string]$Directory, [int]$Port) {
  $job = Start-Job -ScriptBlock {
    param($Directory, $Port)
    $listener = New-Object System.Net.HttpListener
    $listener.Prefixes.Add("http://localhost:$Port/")
    $listener.Start()
    $stopRequested = $false
    while ($listener.IsListening) {
      try {
        $context = $listener.GetContext()
      } catch {
        break
      }
      $requestPath = $context.Request.Url.AbsolutePath.TrimStart('/')
      if ($requestPath -eq '__stop') {
        $context.Response.StatusCode = 200
        $context.Response.OutputStream.Close()
        $stopRequested = $true
      } else {
        $filePath = Join-Path $Directory $requestPath
        if (Test-Path -Path $filePath -PathType Leaf) {
          $bytes = [System.IO.File]::ReadAllBytes($filePath)
          $context.Response.ContentLength64 = $bytes.Length
          $context.Response.OutputStream.Write($bytes, 0, $bytes.Length)
        } else {
          $context.Response.StatusCode = 404
        }
        $context.Response.OutputStream.Close()
      }
      if ($stopRequested) {
        break
      }
    }
    $listener.Stop()
    $listener.Close()
  } -ArgumentList $Directory, $Port
  Start-Sleep -Milliseconds 750
  # Part 6a4, condition C1: the caller needs the port back too, to address the `/__stop` request
  # below -- every call site in this file only ever passes this return value straight through,
  # opaquely, into Stop-StaticFileServer (confirmed by grep against every Start-/Stop-
  # StaticFileServer call site in this file; none of them inspect it directly), so widening it from
  # the raw $job to this small hashtable changes nothing at any call site.
  return @{ Job = $job; Port = $Port }
}

# Part 6a4 (review 0.54.0-step-3-part-6a3-review-v1, condition C1): sends the stop signal first --
# wrapped in try/catch, since the server may already be gone, or this request may itself race the
# server's own shutdown; either way the Wait-Job/Stop-Job fallback below still has to run -- then
# waits up to 10 seconds (chosen as "a short timeout" per the review's own wording: long enough for
# a healthy stop, which should only ever need one HTTP round-trip plus the job's own exit, short
# enough that a stuck server still bounds out in seconds, not PowerShell's own ~2-minute default)
# before falling back to the pre-6a4 Stop-Job/Remove-Job as a safety net in case the stop signal
# did not land. Elapsed time is logged unconditionally, so the next real CI run is the direct
# evidence that this fix (stop-signal + short wait) is what closed the per-server gap, not merely
# that the gap looks smaller after the fact.
function Stop-StaticFileServer($Server) {
  $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
  try {
    $null = Invoke-WebRequest -Uri "http://localhost:$($Server.Port)/__stop" -UseBasicParsing -TimeoutSec 5 -ErrorAction Stop
  } catch {
    # The server may already be gone, or this request raced its own shutdown -- either is fine;
    # the Wait-Job/Stop-Job fallback below still runs and still bounds the wait.
  }
  Wait-Job -Job $Server.Job -Timeout 10 | Out-Null
  Stop-Job -Job $Server.Job -ErrorAction SilentlyContinue | Out-Null
  Remove-Job -Job $Server.Job -Force -ErrorAction SilentlyContinue | Out-Null
  $stopwatch.Stop()
  Write-Host ("  Stop-StaticFileServer: port {0} stopped in {1:N1}s" -f $Server.Port, $stopwatch.Elapsed.TotalSeconds) -ForegroundColor DarkGray
}

# Proves a Windows PATH change took effect for a genuinely new process, not merely the already-
# running script's own process (which would not see it either way, since neither in-process
# inheritance nor this project's test harness has a real logoff/logon cycle available in CI).
# Windows itself builds a new session's PATH by concatenating the Machine and User values from the
# registry; this reconstructs that exact concatenation explicitly, rather than trusting whatever
# environment a child process happens to inherit from its parent, which would prove nothing new.
function Invoke-WithReconstructedPath([string[]]$ArgumentList) {
  $machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $combinedPath = "$machinePath;$userPath"
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = "cmd.exe"
  $psi.Arguments = "/c " + ($ArgumentList -join " ")
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.EnvironmentVariables["Path"] = $combinedPath
  $process = [System.Diagnostics.Process]::Start($psi)
  $stdout = $process.StandardOutput.ReadToEnd()
  $stderr = $process.StandardError.ReadToEnd()
  $process.WaitForExit()
  return @{
    ExitCode = $process.ExitCode
    StdOut   = $stdout
    StdErr   = $stderr
  }
}

function Remove-UserPathEntryIfPresent([string]$Entry) {
  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  if ($userPath) {
    $entries = $userPath -split ';' | Where-Object { $_ -ne '' -and $_ -ne $Entry }
    [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
  }
}

function Test-UserPathContains([string]$Entry) {
  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  if (-not $userPath) {
    return $false
  }
  $entries = $userPath -split ';' | Where-Object { $_ -ne '' }
  return ($entries -contains $Entry)
}

# Part 6a2, condition C2: the raw (unexpanded) registry read/write this test uses to verify
# install.ps1/uninstall.ps1 themselves do the same -- see either template's own comment for the
# citations (RegistryKey.GetValue's default-expansion behavior, RegistryValueOptions.
# DoNotExpandEnvironmentNames, RegistryValueKind, Environment.SetEnvironmentVariable's own
# signature). This test-local copy exists because the templates' own Get-RawUserPathEntry/
# Set-RawUserPathEntry functions are private to each generated script's own `& { }` scope (Part
# 6a2, condition C1) and cannot be called from this outer test process.
function Get-RawUserPathForTest {
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
  if ($null -eq $key) {
    return @{ Value = ""; Kind = [Microsoft.Win32.RegistryValueKind]::String; Existed = $false }
  }
  try {
    $exists = $false
    foreach ($name in $key.GetValueNames()) {
      if ($name -eq 'Path') { $exists = $true; break }
    }
    if (-not $exists) {
      return @{ Value = ""; Kind = [Microsoft.Win32.RegistryValueKind]::String; Existed = $false }
    }
    $kind = $key.GetValueKind('Path')
    $raw = $key.GetValue('Path', "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    return @{ Value = [string]$raw; Kind = $kind; Existed = $true }
  } finally {
    $key.Close()
  }
}

function Set-RawUserPathForTest([string]$Value, [Microsoft.Win32.RegistryValueKind]$Kind) {
  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
  try {
    $key.SetValue('Path', $Value, $Kind)
  } finally {
    $key.Close()
  }
}

# Part 6a3 (review 0.54.0-step-3-part-6a2-review-v1, condition C2): deletes the user Path value
# outright, so Control 5's "Shape B" scenario can seed the case where the value is absent entirely
# before install.ps1 runs -- the same idiom this script's own Control 5 `finally` block already
# uses to restore the CI runner's own Path to "absent" when that was its original state, now
# factored out so setup can use it too, not only teardown.
function Remove-RawUserPathForTest {
  $envKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
  if ($null -ne $envKey) {
    try { $envKey.DeleteValue('Path', $false) } finally { $envKey.Close() }
  }
}

$distDirResolved = (Resolve-Path $DistDir).Path
$assetName = "prikk-x86_64-pc-windows-msvc.zip"
$assetPath = Join-Path $distDirResolved $assetName
$checksumPath = Join-Path $distDirResolved "$assetName.sha256"
$installScriptPath = Join-Path $distDirResolved "install.ps1"
$uninstallScriptPath = Join-Path $distDirResolved "uninstall.ps1"

if (-not (Test-Path -Path $assetPath -PathType Leaf)) {
  throw "fixture zip not found at $assetPath -- the packaging step must run before this script"
}
if (-not (Test-Path -Path $installScriptPath -PathType Leaf)) {
  throw "install.ps1 not found at $installScriptPath -- generate-installer must run before this script"
}

$scratchRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("prikk-installer-test-" + [System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Force -Path $scratchRoot | Out-Null

# ---------------------------------------------------------------------------
# Scenario A: the happy path -- install, confirm from a new process, uninstall.
# ---------------------------------------------------------------------------
Write-Section "Scenario A: install, verify from a new process, uninstall"

$installDirA = Join-Path $scratchRoot "install-a"
$env:PRIKK_INSTALL_DIR = $installDirA
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18080"
$serverA = Start-StaticFileServer -Directory $distDirResolved -Port 18080
try {
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "install.ps1 exited 0"
  Assert-True (Test-Path -Path (Join-Path $installDirA "prikk.exe") -PathType Leaf) "prikk.exe is present after install"
  Assert-True (Test-Path -Path (Join-Path $installDirA "path-added-by-install.marker") -PathType Leaf) "the PATH marker file was written"
  Assert-True (Test-Path -Path (Join-Path $installDirA "LICENSE") -PathType Leaf) "LICENSE is present beside prikk.exe after install (0.57.0 item 5b)"
  Assert-True (Test-Path -Path (Join-Path $installDirA "THIRD-PARTY-NOTICES") -PathType Leaf) "THIRD-PARTY-NOTICES is present beside prikk.exe after install (0.57.0 item 5b)"
  Assert-True (Test-UserPathContains $installDirA) "the install directory is on the user PATH"

  $versionResult = Invoke-WithReconstructedPath -ArgumentList @("prikk.exe", "--version")
  Assert-True ($versionResult.ExitCode -eq 0) "'prikk --version' succeeds from a reconstructed-PATH new process"
  Assert-True ($versionResult.StdOut.Trim().Length -gt 0) "'prikk --version' printed something"

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "uninstall.ps1 exited 0"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA "prikk.exe"))) "prikk.exe is gone after uninstall"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA "path-added-by-install.marker"))) "the marker file is gone after uninstall"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA "LICENSE"))) "LICENSE is gone after uninstall (0.57.0 item 5b)"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA "THIRD-PARTY-NOTICES"))) "THIRD-PARTY-NOTICES is gone after uninstall (0.57.0 item 5b)"
  Assert-True (-not (Test-Path -Path $installDirA)) "the install folder itself is gone (it was left empty)"
  Assert-True (-not (Test-UserPathContains $installDirA)) "the install directory is no longer on the user PATH"
} finally {
  Stop-StaticFileServer $serverA
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDirA
}

# ---------------------------------------------------------------------------
# Scenario A2 (0.57.0 item 5b): the licence files are installed beside the binary, and uninstall.ps1
# removes exactly those two and nothing else. Shown red first: a perturbed uninstall.ps1 with the
# licence step emptied is run and must be seen to leave the files -- proving the control can fail --
# before the real uninstall.ps1 is run and must remove them while a file it did not install (and so
# the install folder holding it) survives.
# ---------------------------------------------------------------------------
Write-Section "Scenario A2: licence files installed and uninstalled alone (red before green)"

$uninstallScriptContentA2 = Get-Content -Path $uninstallScriptPath -Raw
$licenceLoopTextA2 = 'foreach ($licenceName in @("LICENSE", "THIRD-PARTY-NOTICES")) {'
if (-not $uninstallScriptContentA2.Contains($licenceLoopTextA2)) {
  throw "scenario A2's perturbation text was not found in uninstall.ps1 -- the template changed shape; update this script"
}
$perturbedUninstallPathA2 = Join-Path $scratchRoot "uninstall-perturbed-a2.ps1"
Set-Content -Path $perturbedUninstallPathA2 -Value $uninstallScriptContentA2.Replace($licenceLoopTextA2, 'foreach ($licenceName in @()) {')

$installDirA2 = Join-Path $scratchRoot "install-a2"
$env:PRIKK_INSTALL_DIR = $installDirA2
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18097"
$serverA2 = Start-StaticFileServer -Directory $distDirResolved -Port 18097
try {
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "A2: install.ps1 exited 0"
  Assert-True (Test-Path -Path (Join-Path $installDirA2 "LICENSE") -PathType Leaf) "A2: LICENSE is installed in the install folder"
  Assert-True (Test-Path -Path (Join-Path $installDirA2 "THIRD-PARTY-NOTICES") -PathType Leaf) "A2: THIRD-PARTY-NOTICES is installed in the install folder"
  Set-Content -Path (Join-Path $installDirA2 "stranger.txt") -Value "not installed by prikk"

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedUninstallPathA2
  Assert-True (Test-Path -Path (Join-Path $installDirA2 "LICENSE") -PathType Leaf) "A2 RED: the perturbed uninstall.ps1 (licence step emptied) leaves LICENSE -- the control can fail"
  Assert-True (Test-Path -Path (Join-Path $installDirA2 "THIRD-PARTY-NOTICES") -PathType Leaf) "A2 RED: the perturbed uninstall.ps1 (licence step emptied) leaves THIRD-PARTY-NOTICES -- the control can fail"

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "A2 GREEN: the real uninstall.ps1 exited 0"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA2 "LICENSE"))) "A2 GREEN: LICENSE is removed"
  Assert-True (-not (Test-Path -Path (Join-Path $installDirA2 "THIRD-PARTY-NOTICES"))) "A2 GREEN: THIRD-PARTY-NOTICES is removed"
  Assert-True (Test-Path -Path (Join-Path $installDirA2 "stranger.txt") -PathType Leaf) "A2 GREEN: a file the installer did not name survives"
  Assert-True (Test-Path -Path $installDirA2 -PathType Container) "A2 GREEN: the install folder stays while it holds a file the installer did not install"
} finally {
  Stop-StaticFileServer $serverA2
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDirA2
  Remove-Item -Path $installDirA2 -Recurse -Force -ErrorAction SilentlyContinue
}

# Scenario A2b (0.57.0 item 5c): install, then uninstall, leaves the file system as it was. The tree under the scratch root is
# listed before the install and after the uninstall and must be identical: the install folder (made by install.ps1) and the two
# licence files (put in it) are all gone, and nothing else was made or removed.
Write-Section "Scenario A2b: install then uninstall leaves the file system as it was"

$installDirA2b = Join-Path $scratchRoot "install-a2b"
$treeBeforeA2b = (@(Get-ChildItem -Path $scratchRoot -Recurse -Force | ForEach-Object { $_.FullName }) | Sort-Object) -join "|"
$env:PRIKK_INSTALL_DIR = $installDirA2b
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18098"
$serverA2b = Start-StaticFileServer -Directory $distDirResolved -Port 18098
try {
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "A2b: install.ps1 exited 0"
  Assert-True (Test-Path -Path (Join-Path $installDirA2b "THIRD-PARTY-NOTICES") -PathType Leaf) "A2b: the licence files were installed"
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedUninstallPathA2
  $treeRedA2b = (@(Get-ChildItem -Path $scratchRoot -Recurse -Force | ForEach-Object { $_.FullName }) | Sort-Object) -join "|"
  Assert-True (-not ($treeRedA2b -ceq $treeBeforeA2b)) "A2b RED: the perturbed uninstall.ps1 (licence step emptied) leaves the tree changed -- the control can fail"
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "A2b: uninstall.ps1 exited 0"
  $treeAfterA2b = (@(Get-ChildItem -Path $scratchRoot -Recurse -Force | ForEach-Object { $_.FullName }) | Sort-Object) -join "|"
  Assert-True ($treeAfterA2b -ceq $treeBeforeA2b) "A2b: the tree under the scratch root is identical after install then uninstall"
} finally {
  Stop-StaticFileServer $serverA2b
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDirA2b
  Remove-Item -Path $installDirA2b -Recurse -Force -ErrorAction SilentlyContinue
}

# ---------------------------------------------------------------------------
# Control 1: a zip whose contents do not match the published checksum must install nothing. Shown red first: a perturbed install.ps1 with
# the checksum comparison forced to "always matches" is run against the same tampered zip, and
# must be seen to install anyway -- proving the control can fail -- before the real,
# unperturbed install.ps1 is run against it and must refuse.
# ---------------------------------------------------------------------------
Write-Section "Control 1: a zip that does not match its checksum (red before green)"

$control1Dir = Join-Path $scratchRoot "control1-server"
New-Item -ItemType Directory -Force -Path $control1Dir | Out-Null
Copy-Item -Path $checksumPath -Destination (Join-Path $control1Dir "$assetName.sha256")
# The tampered asset is a WELL-FORMED zip whose contents are not the published ones: the real archive, with one
# byte appended to prikk.exe inside it, so its hash no longer matches the published .sha256 and nothing else about it is
# wrong. (0.58.0 prep P3b: this control used to flip the byte in the middle of the archive, "without needing the file to
# still be a well-formed zip". Whether Expand-Archive could still extract such a file depended on where the byte landed,
# so the RED half below passed or failed with the bytes of the binary: the release commit changed the version string, the
# flip moved into data the decoder rejects, the perturbed installer installed nothing, and the control failed. A control
# whose outcome depends on the product's bytes is not a control. A zip that extracts, with a different hash, makes the
# RED half's outcome depend only on the one thing it perturbs, the checksum comparison.)
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$tamperedZipPath = Join-Path $control1Dir $assetName
Copy-Item -Path $assetPath -Destination $tamperedZipPath
$tamperedArchive = [System.IO.Compression.ZipFile]::Open($tamperedZipPath, [System.IO.Compression.ZipArchiveMode]::Update)
try {
  $tamperedEntry = $tamperedArchive.GetEntry("prikk.exe")
  if ($null -eq $tamperedEntry) {
    throw "control 1's fixture: the asset has no prikk.exe entry -- the packaging changed shape; update this script"
  }
  $tamperedEntryStream = $tamperedEntry.Open()
  try {
    [void]$tamperedEntryStream.Seek(0, [System.IO.SeekOrigin]::End)
    $tamperedEntryStream.WriteByte(0)
  } finally {
    $tamperedEntryStream.Dispose()
  }
} finally {
  $tamperedArchive.Dispose()
}

# The input checks, before anything below trusts the fixture: it is still a zip every reader accepts (the same entries,
# prikk.exe one byte longer than the real one) and its hash is not the published one.
$originalArchive = [System.IO.Compression.ZipFile]::OpenRead($assetPath)
try {
  $originalNames = @($originalArchive.Entries | ForEach-Object { $_.FullName } | Sort-Object)
  $originalExeLength = $originalArchive.GetEntry("prikk.exe").Length
} finally {
  $originalArchive.Dispose()
}
$checkedArchive = [System.IO.Compression.ZipFile]::OpenRead($tamperedZipPath)
try {
  $tamperedNames = @($checkedArchive.Entries | ForEach-Object { $_.FullName } | Sort-Object)
  $tamperedExeLength = $checkedArchive.GetEntry("prikk.exe").Length
} finally {
  $checkedArchive.Dispose()
}
Assert-True (($originalNames -join "|") -eq ($tamperedNames -join "|")) "Control 1 fixture: the tampered zip is well-formed and holds the same entries as the real one ($($originalNames -join ', '))"
Assert-True ($tamperedExeLength -eq ($originalExeLength + 1)) "Control 1 fixture: its prikk.exe is exactly one byte longer than the real one ($originalExeLength -> $tamperedExeLength)"
$publishedHash = ((Get-Content -Path $checksumPath -Raw).Trim() -split '\s+')[0].ToLower()
$tamperedHash = (Get-FileHash -Path $tamperedZipPath -Algorithm SHA256).Hash.ToLower()
Assert-True ($tamperedHash -ne $publishedHash) "Control 1 fixture: the tampered zip's sha256 is not the published one"
$extractCheckDir = Join-Path $scratchRoot "control1-fixture-extract"
Expand-Archive -Path $tamperedZipPath -DestinationPath $extractCheckDir
Assert-True (Test-Path -Path (Join-Path $extractCheckDir "prikk.exe") -PathType Leaf) "Control 1 fixture: Expand-Archive extracts the tampered zip (so only the checksum can stop an installer)"

$installScriptContent = Get-Content -Path $installScriptPath -Raw
$perturbedMarkerText = 'if ($actualHash -ne $expectedHash) {'
$perturbedReplacementText = 'if ($false) {'
if (-not $installScriptContent.Contains($perturbedMarkerText)) {
  throw "control 1's perturbation text was not found in install.ps1 -- the template changed shape; update this script"
}
$perturbedInstallContent = $installScriptContent.Replace($perturbedMarkerText, $perturbedReplacementText)
$perturbedInstallPath = Join-Path $scratchRoot "install-perturbed-control1.ps1"
Set-Content -Path $perturbedInstallPath -Value $perturbedInstallContent

$control1DirRed = Join-Path $scratchRoot "install-control1-red"
$env:PRIKK_INSTALL_DIR = $control1DirRed
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18081"
$serverControl1 = Start-StaticFileServer -Directory $control1Dir -Port 18081
try {
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedInstallPath
  Assert-True (Test-Path -Path (Join-Path $control1DirRed "prikk.exe") -PathType Leaf) "RED: the perturbed install.ps1 (checksum check disabled) installs the tampered zip's contents anyway -- the control can fail"
} finally {
  Remove-UserPathEntryIfPresent $control1DirRed
}

$control1DirGreen = Join-Path $scratchRoot "install-control1-green"
$env:PRIKK_INSTALL_DIR = $control1DirGreen
try {
  # The refusal's own message is captured with the same 'Continue' idiom Control 6's Invoke-ArchRow documents: in Windows
  # PowerShell 5.1 a native command's redirected stderr obeys this file's top-of-script 'Stop' and would end the run here.
  $previousEapControl1 = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $greenOutputControl1 = & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath 2>&1
  } finally {
    $ErrorActionPreference = $previousEapControl1
  }
  $greenExitControl1 = $LASTEXITCODE
  $greenTextControl1 = (($greenOutputControl1 | ForEach-Object { "$_" }) -join "`n")
  Assert-True ($greenExitControl1 -ne 0) "GREEN: the real install.ps1 exits non-zero against the tampered zip"
  Assert-True ($greenTextControl1 -like "*checksum verification failed*") "GREEN: and it refuses on the CHECKSUM (its message says 'checksum verification failed'), not on a decoder error: $greenTextControl1"
  Assert-True (-not (Test-Path -Path (Join-Path $control1DirGreen "prikk.exe"))) "GREEN: the real install.ps1 installs nothing from the tampered zip"
} finally {
  Stop-StaticFileServer $serverControl1
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $control1DirGreen
}

# ---------------------------------------------------------------------------
# Controls 2 and 3 together: a PATH entry this installer did not add (no marker file next to it)
# must be left alone by uninstall.ps1. Shown red first: a perturbed uninstall.ps1 with the
# marker-presence check forced to "always true" is run against this entry, and must be seen to
# remove it anyway -- proving the control can fail -- before the real, unperturbed uninstall.ps1
# is run against an identical setup and must leave it in place.
# ---------------------------------------------------------------------------
Write-Section "Controls 2+3: a pre-existing, unmarked PATH entry (red before green)"

$uninstallScriptContent = Get-Content -Path $uninstallScriptPath -Raw
$perturbedUninstallMarkerText = 'if (Test-Path -Path $markerPath -PathType Leaf) {'
$perturbedUninstallReplacementText = 'if ($true) {'
if (-not $uninstallScriptContent.Contains($perturbedUninstallMarkerText)) {
  throw "controls 2+3's perturbation text was not found in uninstall.ps1 -- the template changed shape; update this script"
}
$perturbedUninstallContent = $uninstallScriptContent.Replace($perturbedUninstallMarkerText, $perturbedUninstallReplacementText)
# The real script's own marker-removal line assumes the marker exists (reached only when the
# marker-presence check passed); forcing that check to always-true means this line now runs even
# when there is no marker file on disk, so it must not abort the perturbation's own red
# demonstration with an unrelated "file not found" error.
$perturbedUninstallContent = $perturbedUninstallContent.Replace(
  'Remove-Item -Path $markerPath -Force',
  'Remove-Item -Path $markerPath -Force -ErrorAction SilentlyContinue'
)
$perturbedUninstallPath = Join-Path $scratchRoot "uninstall-perturbed-control23.ps1"
Set-Content -Path $perturbedUninstallPath -Value $perturbedUninstallContent

$control23Dir = Join-Path $scratchRoot "control23-dir"
New-Item -ItemType Directory -Force -Path $control23Dir | Out-Null
# No marker file is ever written in $control23Dir -- this simulates a user who already had this
# directory on their PATH for a reason unrelated to prikk, never installed by install.ps1.

$env:PRIKK_INSTALL_DIR = $control23Dir
$existingUserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$newUserPath = if ($existingUserPath) { "$existingUserPath;$control23Dir" } else { $control23Dir }
[Environment]::SetEnvironmentVariable('Path', $newUserPath, 'User')
try {
  Assert-True (Test-UserPathContains $control23Dir) "setup: the unrelated entry is on the user PATH before either uninstall runs"

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedUninstallPath
  Assert-True (-not (Test-UserPathContains $control23Dir)) "RED: the perturbed uninstall.ps1 (marker check forced true) wrongly removes the unrelated PATH entry -- the control can fail"

  # Restore the entry (the red run above removed it) before exercising the real script.
  $existingUserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $restoredUserPath = if ($existingUserPath) { "$existingUserPath;$control23Dir" } else { $control23Dir }
  [Environment]::SetEnvironmentVariable('Path', $restoredUserPath, 'User')
  Assert-True (Test-UserPathContains $control23Dir) "setup: the unrelated entry is restored before the real uninstall.ps1 runs"

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True (Test-UserPathContains $control23Dir) "GREEN: the real uninstall.ps1 leaves the unrelated, unmarked PATH entry in place"
} finally {
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $control23Dir
  Remove-Item -Path $control23Dir -Recurse -Force -ErrorAction SilentlyContinue
}

# ---------------------------------------------------------------------------
# Control 4 (C1): the one-line `irm | iex` form runs in the caller's own session, with nothing
# protecting it, unless install.ps1/uninstall.ps1 wrap their own bodies in a script block and fail
# with `throw`, never `exit` (review 0.54.0-step-3-part-6a-review-v1). This control evaluates the
# served install.ps1 TEXT with Invoke-Expression inside a genuinely separate child PowerShell
# PROCESS (not merely a nested scriptblock in this test script's own process) -- the point is to
# prove the *session* a real `irm | iex` invocation runs in stays clean, which a `-File`
# invocation (used everywhere else in this test) cannot prove, since `-File` already gets its own
# new process and script scope regardless of install.ps1's own fix.
#
# Part 6a3 (review 0.54.0-step-3-part-6a2-review-v1, condition C4): both 4a and 4b are now shown
# red before green, the same red-then-green pattern Controls 1, 2+3, and 5 already use -- this
# control had no red run at all before this round.
# ---------------------------------------------------------------------------
Write-Section "Control 4: the one-line form, in a child session (C1)"

$childScriptsDir = Join-Path $scratchRoot "control4-child-scripts"
New-Item -ItemType Directory -Force -Path $childScriptsDir | Out-Null

# --- Control 4a RED: the real '& { ... }' wrapper removed, so the body runs at the caller's own --
# top-level scope again -- the pre-fix behavior. $ErrorActionPreference and the working variables
# must then leak into the child session: the opposite of Control 4a GREEN's own assertions below.
# '& {' alone is not unique in this file: it also occurs inside three top-of-file comments that
# describe the wrapper in prose (the citations for C1/C2/C3), and `.Replace` has no "first match
# only" form, so a non-unique marker would also mangle those comments. Pairing it with the first
# real statement inside the block (its own next line) is unique, confirmed by grep against this
# round's own install.ps1.txt.
$wrapperOpenMarker = "& {`n`$ErrorActionPreference = 'Stop'"
if (-not $installScriptContent.Contains($wrapperOpenMarker)) {
  throw "control 4a's perturbation text ('& { ... `$ErrorActionPreference = ''Stop''') was not found in install.ps1 -- the template changed shape; update this script"
}
$noWrapperContent = $installScriptContent.Replace($wrapperOpenMarker, "`$ErrorActionPreference = 'Stop'")
$trimmedNoWrapperContent = $noWrapperContent.TrimEnd()
if (-not $trimmedNoWrapperContent.EndsWith('}')) {
  throw "control 4a's perturbation could not find install.ps1's own matching closing brace for '& { ... }' at the end of the file -- the template changed shape; update this script"
}
# Removes exactly the one trailing '}' that closed the '& { ... }' wrapper -- every other brace in
# the file (functions, if/else, try/finally, ...) stays balanced; only the wrapper's own open/close
# pair is removed.
$perturbed4aContent = $trimmedNoWrapperContent.Substring(0, $trimmedNoWrapperContent.Length - 1)
$perturbed4aPath = Join-Path $scratchRoot "install-perturbed-control4a.ps1"
Set-Content -Path $perturbed4aPath -Value $perturbed4aContent

$installDir4aRed = Join-Path $scratchRoot "install-control4a-red"
$env:PRIKK_INSTALL_DIR = $installDir4aRed
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18086"
$server4aRed = Start-StaticFileServer -Directory $distDirResolved -Port 18086
try {
  $child4aRedTemplate = @'
$before = $ErrorActionPreference
$scriptText = Get-Content -Path '__INSTALL_SCRIPT_PATH__' -Raw
Invoke-Expression $scriptText
$after = $ErrorActionPreference
Write-Output "PRIKK_BEFORE=$before"
Write-Output "PRIKK_AFTER=$after"
Write-Output "PRIKK_REPO_DEFINED=$(Test-Path Variable:\repo)"
Write-Output "PRIKK_VERSION_DEFINED=$(Test-Path Variable:\version)"
Write-Output "PRIKK_INSTALLDIR_DEFINED=$(Test-Path Variable:\installDir)"
'@
  $child4aRedContent = $child4aRedTemplate.Replace('__INSTALL_SCRIPT_PATH__', $perturbed4aPath)
  $child4aRedPath = Join-Path $childScriptsDir "child-4a-red.ps1"
  Set-Content -Path $child4aRedPath -Value $child4aRedContent

  $output4aRed = & $enginePath -NoProfile -File $child4aRedPath
  Assert-True (Test-Path -Path (Join-Path $installDir4aRed "prikk.exe") -PathType Leaf) "RED: the perturbed install.ps1 (no '& { ... }' wrapper) still installs via iex -- the control can fail"

  $before4aRed = ($output4aRed | Where-Object { $_ -like "PRIKK_BEFORE=*" }) -replace '^PRIKK_BEFORE=', ''
  $after4aRed = ($output4aRed | Where-Object { $_ -like "PRIKK_AFTER=*" }) -replace '^PRIKK_AFTER=', ''
  Assert-True ($after4aRed -eq "Stop") "RED: the perturbed install.ps1's own `$ErrorActionPreference = 'Stop' leaks into the child session ($before4aRed -> $after4aRed) -- the control can fail"

  $repoDefined4aRed = ($output4aRed | Where-Object { $_ -like "PRIKK_REPO_DEFINED=*" }) -replace '^PRIKK_REPO_DEFINED=', ''
  $versionDefined4aRed = ($output4aRed | Where-Object { $_ -like "PRIKK_VERSION_DEFINED=*" }) -replace '^PRIKK_VERSION_DEFINED=', ''
  $installDirDefined4aRed = ($output4aRed | Where-Object { $_ -like "PRIKK_INSTALLDIR_DEFINED=*" }) -replace '^PRIKK_INSTALLDIR_DEFINED=', ''
  Assert-True ($repoDefined4aRed -eq "True") "RED: `$repo leaks into the child session without the wrapper -- the control can fail"
  Assert-True ($versionDefined4aRed -eq "True") "RED: `$version leaks into the child session without the wrapper -- the control can fail"
  Assert-True ($installDirDefined4aRed -eq "True") "RED: `$installDir leaks into the child session without the wrapper -- the control can fail"
} finally {
  Stop-StaticFileServer $server4aRed
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDir4aRed
}

# --- Control 4a GREEN: the real, unperturbed script -- the happy path, evaluated via iex ---------
$installDir4a = Join-Path $scratchRoot "install-control4a"
$env:PRIKK_INSTALL_DIR = $installDir4a
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18082"
$server4a = Start-StaticFileServer -Directory $distDirResolved -Port 18082
try {
  # `Test-Path Variable:\<name>` (the Variable: PSDrive, about_Scopes's own table: "Variable:
  # Variables defined in the current scope") is used to check that $repo/$version/$installDir do
  # not exist in this child session after the one-line install -- not `$null -eq $repo`, which
  # reads $true even for a variable that was never created at all (an undefined variable simply
  # reads as $null in PowerShell, by default, with no error), so it cannot distinguish "never
  # created" from "created and set to $null"; `Test-Path Variable:\repo` can.
  $child4aTemplate = @'
$before = $ErrorActionPreference
$scriptText = Get-Content -Path '__INSTALL_SCRIPT_PATH__' -Raw
Invoke-Expression $scriptText
$after = $ErrorActionPreference
Write-Output "PRIKK_BEFORE=$before"
Write-Output "PRIKK_AFTER=$after"
Write-Output "PRIKK_REPO_DEFINED=$(Test-Path Variable:\repo)"
Write-Output "PRIKK_VERSION_DEFINED=$(Test-Path Variable:\version)"
Write-Output "PRIKK_INSTALLDIR_DEFINED=$(Test-Path Variable:\installDir)"
'@
  $child4aContent = $child4aTemplate.Replace('__INSTALL_SCRIPT_PATH__', $installScriptPath)
  $child4aPath = Join-Path $childScriptsDir "child-4a.ps1"
  Set-Content -Path $child4aPath -Value $child4aContent

  $output4a = & $enginePath -NoProfile -File $child4aPath
  $exitCode4a = $LASTEXITCODE
  Assert-True ($exitCode4a -eq 0) "GREEN: the child session's own process exited 0 after the one-line install via iex"
  Assert-True (Test-Path -Path (Join-Path $installDir4a "prikk.exe") -PathType Leaf) "GREEN: prikk.exe is present after the one-line install via iex"

  $before4a = ($output4a | Where-Object { $_ -like "PRIKK_BEFORE=*" }) -replace '^PRIKK_BEFORE=', ''
  $after4a = ($output4a | Where-Object { $_ -like "PRIKK_AFTER=*" }) -replace '^PRIKK_AFTER=', ''
  Assert-True (($before4a.Length -gt 0) -and ($before4a -eq $after4a)) "GREEN: the child session's own ErrorActionPreference ($before4a) is unchanged after the one-line install via iex"

  $repoDefined4a = ($output4a | Where-Object { $_ -like "PRIKK_REPO_DEFINED=*" }) -replace '^PRIKK_REPO_DEFINED=', ''
  $versionDefined4a = ($output4a | Where-Object { $_ -like "PRIKK_VERSION_DEFINED=*" }) -replace '^PRIKK_VERSION_DEFINED=', ''
  $installDirDefined4a = ($output4a | Where-Object { $_ -like "PRIKK_INSTALLDIR_DEFINED=*" }) -replace '^PRIKK_INSTALLDIR_DEFINED=', ''
  Assert-True ($repoDefined4a -eq "False") "GREEN: `$repo does not exist in the child session after the one-line install via iex"
  Assert-True ($versionDefined4a -eq "False") "GREEN: `$version does not exist in the child session after the one-line install via iex"
  Assert-True ($installDirDefined4a -eq "False") "GREEN: `$installDir does not exist in the child session after the one-line install via iex"
} finally {
  Stop-StaticFileServer $server4a
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDir4a
}

# --- Control 4b RED: the checksum-failure throw replaced with 'exit 1' -- the pre-fix behavior. --
# The sentinel line must then never print, because `exit` kills the child process outright,
# uncatchable by the surrounding try/catch (see Control 4b GREEN's own comment below for the
# about_Try_Catch_Finally citation this depends on).
$checksumThrowMarker = 'throw "prikk-install: checksum verification failed; refusing to install"'
if (-not $installScriptContent.Contains($checksumThrowMarker)) {
  throw "control 4b's perturbation text was not found in install.ps1 -- the template changed shape; update this script"
}
$perturbed4bContent = $installScriptContent.Replace($checksumThrowMarker, 'exit 1')
$perturbed4bPath = Join-Path $scratchRoot "install-perturbed-control4b.ps1"
Set-Content -Path $perturbed4bPath -Value $perturbed4bContent

$installDir4bRed = Join-Path $scratchRoot "install-control4b-red"
$env:PRIKK_INSTALL_DIR = $installDir4bRed
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18087"
$server4bRed = Start-StaticFileServer -Directory $control1Dir -Port 18087
try {
  $child4bRedTemplate = @'
try {
  $scriptText = Get-Content -Path '__INSTALL_SCRIPT_PATH__' -Raw
  Invoke-Expression $scriptText
} catch {
  Write-Output "PRIKK_CAUGHT=true"
}
Write-Output "PRIKK_SENTINEL=reached-after-iex"
'@
  $child4bRedContent = $child4bRedTemplate.Replace('__INSTALL_SCRIPT_PATH__', $perturbed4bPath)
  $child4bRedPath = Join-Path $childScriptsDir "child-4b-red.ps1"
  Set-Content -Path $child4bRedPath -Value $child4bRedContent

  $output4bRed = & $enginePath -NoProfile -File $child4bRedPath
  Assert-True (-not (Test-Path -Path (Join-Path $installDir4bRed "prikk.exe"))) "RED: the one-line install via iex against the corrupted zip still installs nothing with 'exit 1' in place of the throw"

  $sentinel4bRed = $output4bRed -contains "PRIKK_SENTINEL=reached-after-iex"
  Assert-True (-not $sentinel4bRed) "RED: 'exit 1' in place of the checksum throw kills the child process before the sentinel line can print -- the control can fail"
} finally {
  Stop-StaticFileServer $server4bRed
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDir4bRed
}

# --- Control 4b GREEN: the tampered-zip case, in a child session -- the session must survive ----
# Reuses Control 1's own tampered-zip fixture directory (a well-formed zip whose hash is not the published one; only the checksum can refuse it) ($control1Dir) on a fresh port (the
# server that originally served it was already stopped in Control 1's own `finally` block).
# The child script wraps Invoke-Expression in its own try/catch: `throw` (the fix) is a normal
# .NET exception and is caught by it, after which the child process keeps running and prints the
# sentinel below; the old `exit 1` behavior is not a catchable error at all -- about_Try_Catch_
# Finally states plainly "A finally block also runs if an exit keyword stops the script from
# within a catch block", meaning exit stops the script (here, the whole child process, since nothing
# wraps the top level of a `-File` script) even when already inside a catch, i.e. it is not
# something a catch block intercepts -- so if install.ps1 still called `exit`, the child process
# would terminate at that statement and the sentinel line below would never print. This is what
# makes this control genuinely able to fail against the old behavior, not merely "the script no
# longer contains the word exit" (Control 4b RED, above, proves it against the real template text).
$installDir4b = Join-Path $scratchRoot "install-control4b"
$env:PRIKK_INSTALL_DIR = $installDir4b
$env:PRIKK_INSTALL_BASE_URL = "http://localhost:18083"
$server4b = Start-StaticFileServer -Directory $control1Dir -Port 18083
try {
  $child4bTemplate = @'
try {
  $scriptText = Get-Content -Path '__INSTALL_SCRIPT_PATH__' -Raw
  Invoke-Expression $scriptText
} catch {
  Write-Output "PRIKK_CAUGHT=true"
}
Write-Output "PRIKK_SENTINEL=reached-after-iex"
'@
  $child4bContent = $child4bTemplate.Replace('__INSTALL_SCRIPT_PATH__', $installScriptPath)
  $child4bPath = Join-Path $childScriptsDir "child-4b.ps1"
  Set-Content -Path $child4bPath -Value $child4bContent

  $output4b = & $enginePath -NoProfile -File $child4bPath
  Assert-True (-not (Test-Path -Path (Join-Path $installDir4b "prikk.exe"))) "GREEN: the one-line install via iex against the corrupted zip installs nothing"

  $caught4b = $output4b -contains "PRIKK_CAUGHT=true"
  Assert-True $caught4b "GREEN: the failed install's own throw was caught by the child session's try/catch (a catchable error, not a process-killing exit)"

  $sentinel4b = $output4b -contains "PRIKK_SENTINEL=reached-after-iex"
  Assert-True $sentinel4b "GREEN: the child session prints a sentinel after the failed one-line install -- the session survived; the old 'exit 1' behavior would have ended the whole child process before this line, uncatchable by the surrounding try/catch"
} finally {
  Stop-StaticFileServer $server4b
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-UserPathEntryIfPresent $installDir4b
}

# ---------------------------------------------------------------------------
# Control 5 (C2): writing the user PATH must not rewrite entries the installer did not add, and
# must not silently convert the Path value's own registry kind from REG_EXPAND_SZ to REG_SZ.
# Shown red first: install.ps1's own raw-registry calls are perturbed back to the old
# [Environment]::Get/SetEnvironmentVariable pattern (the exact two calls the review identifies as
# the cause) and must be seen to expand/downgrade a seeded, unexpanded %USERPROFILE%\prikk-keep
# entry -- proving the control can fail -- before the real, unperturbed install.ps1 and
# uninstall.ps1 are run against the same setup and must leave it untouched end to end.
#
# The CI runner's own real HKCU\Environment\Path value and kind are saved first and restored in
# `finally` regardless of pass/fail. This control replaces that value with a small, deterministic
# one of its own for the scenario's own duration, rather than appending to whatever is already
# there: a stray leading/trailing/doubled ';' already present in the real runner's own Path
# (something this test does not control and cannot inspect in advance) could otherwise make even a
# *correct* split/filter/rejoin round-trip fail a literal byte-for-byte comparison for reasons
# having nothing to do with this control's own subject.
#
# Part 6a3 (review 0.54.0-step-3-part-6a2-review-v1, conditions C2 and C3): three PATH shapes run
# here now, not one -- Shape A (one existing entry, the original Part 6a2 scenario), Shape B (no
# Path value at all before install), and Shape C (two existing entries, one %VAR%-style and one
# literal) -- because empty and one-item lists are exactly where PowerShell's pipeline unrolling
# bites (install.ps1's own comment above $pathEntries has the about_Arrays citation). The RED
# perturbation (install.ps1's raw-registry calls swapped back for the old Get/SetEnvironmentVariable
# pair) is shown once, against Shape A, since the perturbation itself does not depend on which
# shape is on the PATH; GREEN (the real, unperturbed install.ps1 and uninstall.ps1) runs for all
# three. Every step below also prints the raw Value and Kind it just read or wrote, unconditionally
# -- not only on failure -- so a future failure here is readable straight from the log, the way
# Part 6a2's own Control 5 failure was not: it had to be diagnosed by reading install.ps1's source.
# ---------------------------------------------------------------------------
Write-Section "Control 5: raw PATH registry preservation, unexpanded ExpandString entries (C2/C3, red before green)"

function Write-RawPathState([string]$Step, $Raw) {
  Write-Host "  Control 5 state ($Step): Value='$($Raw.Value)' Kind=$($Raw.Kind) Existed=$($Raw.Existed)"
}

$originalRawPath = Get-RawUserPathForTest
Write-RawPathState "before any scenario (the CI runner's own real value, saved for final restore)" $originalRawPath

$keepEntry = '%USERPROFILE%\prikk-keep'
$installDir5 = Join-Path $scratchRoot "install-control5a"
$installDir5b = Join-Path $scratchRoot "install-control5b"
$installDir5c = Join-Path $scratchRoot "install-control5c"

try {
  # ===== Shape A: one existing entry (the original Part 6a2 scenario) ===========================
  Write-Host "-- Control 5, Shape A: one existing entry --"
  $seededValue = $keepEntry
  Set-RawUserPathForTest -Value $seededValue -Kind ([Microsoft.Win32.RegistryValueKind]::ExpandString)
  $afterSeedRaw = Get-RawUserPathForTest
  Write-RawPathState "Shape A seed" $afterSeedRaw
  Assert-True ($afterSeedRaw.Value -ceq $seededValue) "Shape A setup: the seeded Path value reads back unexpanded, as written"
  Assert-True ($afterSeedRaw.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Shape A setup: the seeded Path value's own registry kind is ExpandString"

  # --- RED: install.ps1, perturbed back to the old API calls -- shown once; the perturbation ----
  # does not depend on which PATH shape is present, so it is not repeated for Shapes B and C.
  $rawReadMarker = '$rawPath = Get-RawUserPathEntry'
  if (-not $installScriptContent.Contains($rawReadMarker)) {
    throw "control 5's read perturbation text was not found in install.ps1 -- the template changed shape; update this script"
  }
  $installWriteMarker = 'Set-RawUserPathEntry -Value $newPath -Kind $rawPath.Kind'
  if (-not $installScriptContent.Contains($installWriteMarker)) {
    throw "control 5's install write perturbation text was not found in install.ps1 -- the template changed shape; update this script"
  }
  $rawReadPerturbed = '$rawPath = @{ Value = [Environment]::GetEnvironmentVariable(''Path'', ''User''); Kind = [Microsoft.Win32.RegistryValueKind]::String }'
  $installWritePerturbed = '[Environment]::SetEnvironmentVariable(''Path'', $newPath, ''User'')'
  $perturbedInstall5Content = $installScriptContent.Replace($rawReadMarker, $rawReadPerturbed).Replace($installWriteMarker, $installWritePerturbed)
  $perturbedInstall5Path = Join-Path $scratchRoot "install-perturbed-control5.ps1"
  Set-Content -Path $perturbedInstall5Path -Value $perturbedInstall5Content

  $env:PRIKK_INSTALL_DIR = $installDir5
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18084"
  $server5 = Start-StaticFileServer -Directory $distDirResolved -Port 18084
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedInstall5Path
    $redRaw = Get-RawUserPathForTest
    Write-RawPathState "Shape A RED (perturbed install)" $redRaw
    $redCorrupted = ($redRaw.Value -cne $seededValue) -or ($redRaw.Kind -ne [Microsoft.Win32.RegistryValueKind]::ExpandString)
    Assert-True $redCorrupted "RED: the perturbed install.ps1 (old Get/SetEnvironmentVariable calls) expands the seeded entry and/or downgrades its registry kind -- the control can fail"
  } finally {
    Stop-StaticFileServer $server5
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
    Remove-Item -Path $installDir5 -Recurse -Force -ErrorAction SilentlyContinue
  }

  # Restore the clean seed before exercising the real scripts.
  Set-RawUserPathForTest -Value $seededValue -Kind ([Microsoft.Win32.RegistryValueKind]::ExpandString)
  $afterRestoreRaw = Get-RawUserPathForTest
  Write-RawPathState "Shape A restored before GREEN" $afterRestoreRaw
  Assert-True ($afterRestoreRaw.Value -ceq $seededValue) "Shape A setup: the seeded Path value is restored before the real install.ps1 runs"

  # --- GREEN: the real, unperturbed install.ps1 -------------------------------------------------
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18085"
  $server5b = Start-StaticFileServer -Directory $distDirResolved -Port 18085
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "Shape A GREEN: the real install.ps1 exits 0 with a seeded ExpandString Path entry present"
    $afterInstallRaw = Get-RawUserPathForTest
    Write-RawPathState "Shape A GREEN install" $afterInstallRaw
    $afterInstallEntries = @($afterInstallRaw.Value -split ';' | Where-Object { $_ -ne '' })
    Assert-True ($afterInstallEntries -ccontains $keepEntry) "Shape A GREEN: the seeded entry is still present, unexpanded, after the real install.ps1 runs"
    Assert-True ($afterInstallRaw.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Shape A GREEN: the Path value's own registry kind is still ExpandString after the real install.ps1 runs"
    Assert-True ($afterInstallEntries -contains $installDir5) "Shape A GREEN: the real install.ps1 still added its own entry to the Path"
  } finally {
    Stop-StaticFileServer $server5b
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }

  # --- GREEN: the real, unperturbed uninstall.ps1 -- byte-for-byte round trip -------------------
  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "Shape A GREEN: the real uninstall.ps1 exits 0"
  $afterUninstallRaw = Get-RawUserPathForTest
  Write-RawPathState "Shape A GREEN uninstall" $afterUninstallRaw
  Assert-True ($afterUninstallRaw.Value -ceq $seededValue) "Shape A GREEN: the raw Path value after uninstall.ps1 is byte-for-byte identical to the seeded value (only this installer's own entry was removed; the seeded entry was completely untouched)"
  Assert-True ($afterUninstallRaw.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Shape A GREEN: the Path value's own registry kind is still ExpandString after the real uninstall.ps1 runs"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item -Path $installDir5 -Recurse -Force -ErrorAction SilentlyContinue

  # ===== Shape B (C2, revised 0.55.0 step 1 item 5): the user Path value is absent entirely
  # before install; after uninstall it must be absent again, not present-and-empty. =============
  Write-Host "-- Control 5, Shape B: Path value absent --"
  Remove-RawUserPathForTest
  $afterRemoveRaw = Get-RawUserPathForTest
  Write-RawPathState "Shape B seed (value deleted)" $afterRemoveRaw
  Assert-True (-not $afterRemoveRaw.Existed) "Shape B setup: the Path value does not exist before install.ps1 runs"

  # --- RED (0.55.0 step 1 item 5): uninstall.ps1 perturbed back to its own pre-fix shape -- the
  # unconditional write this round replaced, which never deleted the registry value outright. ----
  $uninstallDeleteBranch = (@'
      if ($kept.Count -eq 0 -and $createdPathValue) {
        # This install created the Path value from nothing, and removing our own entry leaves it
        # empty: delete the registry value entirely, restoring the pre-install state, rather than
        # leaving an empty value that did not exist before this install ever ran.
        $envKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
        try {
          $envKey.DeleteValue('Path', $false)
        } finally {
          $envKey.Close()
        }
        Send-EnvironmentChangeBroadcast
      } else {
        # Either other entries remain (kept, unchanged from before this item), or this is an older
        # marker that never recorded creating the value (the old behaviour: write it back, possibly
        # empty, never delete it).
        Set-RawUserPathEntry -Value ($kept -join ';') -Kind $rawPath.Kind
      }
'@).Replace("`r`n", "`n").TrimEnd()
  $oldUnconditionalWrite = '      Set-RawUserPathEntry -Value ($kept -join '';'') -Kind $rawPath.Kind'
  $normalizedUninstallContent = $uninstallScriptContent.Replace("`r`n", "`n")
  if (-not $normalizedUninstallContent.Contains($uninstallDeleteBranch)) {
    throw "control 5 Shape B's item-5 write perturbation text was not found in uninstall.ps1 -- the template changed shape; update this script"
  }
  $perturbedUninstall5bContent = $normalizedUninstallContent.Replace($uninstallDeleteBranch, $oldUnconditionalWrite)
  $env:PRIKK_INSTALL_DIR = $installDir5b
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18088"
  $server5redb = Start-StaticFileServer -Directory $distDirResolved -Port 18088
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "Shape B RED setup: the real install.ps1 exits 0 with no Path value present beforehand"
  } finally {
    Stop-StaticFileServer $server5redb
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }
  $perturbedUninstall5bPath = Join-Path $scratchRoot "uninstall-perturbed-control5b.ps1"
  Set-Content -Path $perturbedUninstall5bPath -Value $perturbedUninstall5bContent

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $perturbedUninstall5bPath
  $redRawB = Get-RawUserPathForTest
  Write-RawPathState "Shape B RED (perturbed uninstall)" $redRawB
  Assert-True ($redRawB.Existed -and $redRawB.Value -ceq "") "RED: the perturbed uninstall.ps1 (pre-item-5 unconditional write) leaves the Path value present and empty, where the fixed script deletes it -- the control can fail"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue

  # --- GREEN: the real install.ps1 and uninstall.ps1 ---------------------------------------------
  Remove-RawUserPathForTest
  $env:PRIKK_INSTALL_DIR = $installDir5b
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18088"
  $server5c = Start-StaticFileServer -Directory $distDirResolved -Port 18088
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "Shape B GREEN: the real install.ps1 exits 0 with no Path value present beforehand"
    $afterInstallRawB = Get-RawUserPathForTest
    Write-RawPathState "Shape B GREEN install" $afterInstallRawB
    Assert-True ($afterInstallRawB.Value -ceq $installDir5b) "Shape B GREEN: the Path value holds only this installer's own entry after install.ps1 runs"
  } finally {
    Stop-StaticFileServer $server5c
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "Shape B GREEN: the real uninstall.ps1 exits 0"
  $afterUninstallRawB = Get-RawUserPathForTest
  Write-RawPathState "Shape B GREEN uninstall" $afterUninstallRawB
  # 0.55.0 step 1 item 5: install.ps1's marker now records that it created the Path value from
  # nothing, and uninstall.ps1 reads that back -- removing its own entry leaves nothing else, so the
  # registry value is deleted outright, not written back empty.
  Assert-True (-not $afterUninstallRawB.Existed) "Shape B GREEN: the Path value is absent again after uninstall.ps1 runs (it was absent before install.ps1 ran, and install.ps1's own marker recorded that)"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue

  # ===== Shape D (0.55.0 step 1 item 5): no Path value before install, but another program adds
  # an unrelated entry before uninstall runs -- the value must be kept, holding only that entry. ===
  Write-Host "-- Control 5, Shape D: Path value absent before install, another entry added before uninstall --"
  Remove-RawUserPathForTest
  $afterRemoveRawD = Get-RawUserPathForTest
  Assert-True (-not $afterRemoveRawD.Existed) "Shape D setup: the Path value does not exist before install.ps1 runs"

  $installDir5d = Join-Path $scratchRoot "install-control5d"
  $env:PRIKK_INSTALL_DIR = $installDir5d
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18088"
  $server5d2 = Start-StaticFileServer -Directory $distDirResolved -Port 18088
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "Shape D GREEN: the real install.ps1 exits 0 with no Path value present beforehand"
  } finally {
    Stop-StaticFileServer $server5d2
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }

  # Another program (not this installer) adds its own entry, between install and uninstall.
  $otherEntry = 'C:\some\other\program'
  $afterInstallRawD = Get-RawUserPathForTest
  $combinedValue = "$($afterInstallRawD.Value);$otherEntry"
  Set-RawUserPathForTest -Value $combinedValue -Kind $afterInstallRawD.Kind
  Write-RawPathState "Shape D after another program's own entry" (Get-RawUserPathForTest)

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "Shape D GREEN: the real uninstall.ps1 exits 0"
  $afterUninstallRawD = Get-RawUserPathForTest
  Write-RawPathState "Shape D GREEN uninstall" $afterUninstallRawD
  Assert-True ($afterUninstallRawD.Existed) "Shape D GREEN: the Path value still exists after uninstall.ps1 runs (another entry remains)"
  Assert-True ($afterUninstallRawD.Value -ceq $otherEntry) "Shape D GREEN: the Path value holds only the other program's own entry after uninstall.ps1 runs"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue

  # ===== Old-marker compatibility (0.55.0 step 1 item 5): a marker written by a version before
  # this one has no `created-path-value` line at all -- uninstall.ps1 must treat that exactly as
  # "did not create", the behaviour every install before this one already had. ====================
  Write-Host "-- Control 5, old-marker compatibility: a pre-0.55.0 marker has no created-path-value line --"
  Remove-RawUserPathForTest
  $installDir5e = Join-Path $scratchRoot "install-control5e"
  $env:PRIKK_INSTALL_DIR = $installDir5e
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18088"
  $server5e = Start-StaticFileServer -Directory $distDirResolved -Port 18088
  try {
    # The real install.ps1 builds a genuine install directory and binary; only its own marker is
    # then overwritten below, to the exact pre-0.55.0 shape, rather than hand-building the rest of
    # a real install by hand.
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "old-marker setup: the real install.ps1 exits 0"
  } finally {
    Stop-StaticFileServer $server5e
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }
  # Overwrite the real marker install.ps1 just wrote with the exact free-text shape install.ps1
  # wrote before this item -- no `created-path-value` line at all.
  Set-Content -Path (Join-Path $installDir5e "path-added-by-install.marker") -Value "This file records that install.ps1 added $installDir5e to this user's PATH.`r`nuninstall.ps1 reads it to decide whether to remove that PATH entry.`r`nDelete it only if you understand why." -NoNewline

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "old-marker: the real uninstall.ps1 exits 0 against a pre-0.55.0 marker"
  $afterOldMarkerRaw = Get-RawUserPathForTest
  Write-RawPathState "old-marker after uninstall" $afterOldMarkerRaw
  Assert-True ($afterOldMarkerRaw.Existed) "old-marker: the Path value still exists after uninstall.ps1 runs (no created-path-value line means 'did not create', the pre-0.55.0 behaviour)"
  Assert-True ($afterOldMarkerRaw.Value -ceq "") "old-marker: the Path value is empty, written back exactly as a pre-0.55.0 install's own uninstall.ps1 already did"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item -Path $installDir5e -Recurse -Force -ErrorAction SilentlyContinue

  # ===== Shape C (C2): two existing entries, one %VAR%-style and one literal =====================
  Write-Host "-- Control 5, Shape C: two existing entries, one %VAR%-style and one literal --"
  $seedEntry1 = '%USERPROFILE%\prikk-keep'
  $seedEntry2 = 'C:\some\literal\path'
  $seededValueC = "$seedEntry1;$seedEntry2"
  Set-RawUserPathForTest -Value $seededValueC -Kind ([Microsoft.Win32.RegistryValueKind]::ExpandString)
  $afterSeedRawC = Get-RawUserPathForTest
  Write-RawPathState "Shape C seed" $afterSeedRawC
  Assert-True ($afterSeedRawC.Value -ceq $seededValueC) "Shape C setup: the seeded two-entry Path value reads back unexpanded, as written"

  $env:PRIKK_INSTALL_DIR = $installDir5c
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:18089"
  $server5d = Start-StaticFileServer -Directory $distDirResolved -Port 18089
  try {
    & $enginePath -NoProfile -ExecutionPolicy Bypass -File $installScriptPath
    Assert-True ($LASTEXITCODE -eq 0) "Shape C GREEN: the real install.ps1 exits 0 with two seeded entries present"
    $afterInstallRawC = Get-RawUserPathForTest
    Write-RawPathState "Shape C GREEN install" $afterInstallRawC
    $afterInstallEntriesC = @($afterInstallRawC.Value -split ';' | Where-Object { $_ -ne '' })
    Assert-True ($afterInstallEntriesC.Count -eq 3) "Shape C GREEN: the Path value holds exactly three entries after install.ps1 runs"
    Assert-True ($afterInstallEntriesC[0] -ceq $seedEntry1) "Shape C GREEN: the first seeded entry survives in its original position, byte for byte"
    Assert-True ($afterInstallEntriesC[1] -ceq $seedEntry2) "Shape C GREEN: the second seeded entry survives in its original position, byte for byte"
    Assert-True ($afterInstallEntriesC[2] -ceq $installDir5c) "Shape C GREEN: this installer's own entry is appended last"
    Assert-True ($afterInstallRawC.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Shape C GREEN: the Path value's own registry kind is still ExpandString after install.ps1 runs"
  } finally {
    Stop-StaticFileServer $server5d
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  }

  & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath
  Assert-True ($LASTEXITCODE -eq 0) "Shape C GREEN: the real uninstall.ps1 exits 0"
  $afterUninstallRawC = Get-RawUserPathForTest
  Write-RawPathState "Shape C GREEN uninstall" $afterUninstallRawC
  Assert-True ($afterUninstallRawC.Value -ceq $seededValueC) "Shape C GREEN: the raw Path value after uninstall.ps1 is byte-for-byte identical to the two-entry seed, in order (only this installer's own entry was removed)"
  Assert-True ($afterUninstallRawC.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Shape C GREEN: the Path value's own registry kind is still ExpandString after uninstall.ps1 runs"
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
} finally {
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
  Remove-Item -Path $installDir5 -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -Path $installDir5b -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -Path $installDir5c -Recurse -Force -ErrorAction SilentlyContinue
  # Restore the CI runner's own real Path value and kind regardless of pass/fail.
  Write-RawPathState "restoring the CI runner's own original value" $originalRawPath
  if ($originalRawPath.Existed) {
    Set-RawUserPathForTest -Value $originalRawPath.Value -Kind $originalRawPath.Kind
  } else {
    Remove-RawUserPathForTest
  }
}

# ---------------------------------------------------------------------------
# Control 6 (0.54.1): the architecture decision. install.ps1 decides whether to install, and
# whether to print the ARM64 emulation line, from $env:PROCESSOR_ARCHITEW6432 (when set) or
# $env:PROCESSOR_ARCHITECTURE -- never from .NET's RuntimeInformation.OSArchitecture, which this
# round's own handoff found silently answering nothing on a real Windows 11 machine under Windows
# PowerShell 5.1, so the installer refused an ordinary x64 machine. The child process inherits the
# parent's environment (the same mechanism this file's own Control 1/2+3/4/5 setup already relies
# on for $env:PRIKK_INSTALL_DIR etc.), so each row below sets both variables in this script's own
# session immediately before launching install.ps1, and clears them again right after so later
# rows, and anything after this control, are unaffected. The CI runner's own real values (if any)
# are saved first and restored in `finally` regardless of pass/fail, the same discipline Control 5
# already applies to the Path registry value.
#
# Shown red first, for the two rows whose expected outcome the real CI runner's own .NET
# architecture query cannot produce: install.ps1 is perturbed back to the exact RuntimeInformation-
# based decision this round's fix removed, and run against the ARM64 row and the x86-only row. On
# this runner (an x64 machine, confirmed already by the happy path at Scenario A), .NET's own
# OSArchitecture always answers X64 regardless of what this test sets
# $env:PROCESSOR_ARCHITECTURE/$env:PROCESSOR_ARCHITEW6432 to -- so the perturbed script installs on
# both rows: printing no emulation line on the ARM64 row (which expects one), and not refusing at
# all on the x86-only row (which expects a refusal naming "x86") -- proving each control can fail.
# GREEN then runs the real, unperturbed install.ps1 against all five table rows.
# ---------------------------------------------------------------------------
Write-Section "Control 6: the architecture decision reads only Windows' own variables, never .NET (red before green)"

$originalProcessorArchitecture = $env:PROCESSOR_ARCHITECTURE
$originalProcessorArchitew6432 = $env:PROCESSOR_ARCHITEW6432

$newArchBlock = (@'
$arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }

if ($arch -eq "AMD64") {
  # Install the x64 build, as today.
} elseif ($arch -eq "ARM64") {
  Write-Host "prikk-install: this is ARM64 Windows; installing the x64 build, which runs under Windows' x64 emulation"
} else {
  $archDisplay = if ($arch) { $arch } else { "unknown" }
  Write-Host "prikk-install: download prikk-x86_64-pc-windows-msvc.zip from the release page by hand," -ForegroundColor Yellow
  Write-Host "prikk-install: or run 'cargo install prikk --locked'" -ForegroundColor Yellow
  throw "prikk-install: no prebuilt binary for Windows/$archDisplay (only x86_64 ships one)"
}
'@).Replace("`r`n", "`n").TrimEnd()

$oldArchBlock = (@'
try {
  $isX64 = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq [System.Runtime.InteropServices.Architecture]::X64
} catch {
  $isX64 = $env:PROCESSOR_ARCHITECTURE -eq "AMD64"
}

if (-not $isX64) {
  Write-Host "prikk-install: download prikk-x86_64-pc-windows-msvc.zip from the release page by hand," -ForegroundColor Yellow
  Write-Host "prikk-install: or run 'cargo install prikk --locked'" -ForegroundColor Yellow
  throw "prikk-install: no prebuilt binary for Windows/$([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture) (only x86_64 ships one)"
}
'@).Replace("`r`n", "`n").TrimEnd()

if (-not $installScriptContent.Contains($newArchBlock)) {
  throw "control 6's architecture-block marker was not found in install.ps1 -- the template changed shape; update this script"
}
$perturbedArch6Content = $installScriptContent.Replace($newArchBlock, $oldArchBlock)
$perturbedArch6Path = Join-Path $scratchRoot "install-perturbed-control6.ps1"
Set-Content -Path $perturbedArch6Path -Value $perturbedArch6Content

# Runs install.ps1 (real or perturbed) with the two processor variables set for just this one
# invocation, against a static file server serving $ServeDir, and reports what happened -- without
# leaving any of its own state (env vars, the install directory, the PATH entry) behind for the
# next row.
function Invoke-ArchRow([string]$ScriptPath, [string]$ProcessorArchitecture, [string]$ProcessorArchitew6432, [string]$InstallDir, [int]$Port, [string]$ServeDir) {
  if ($ProcessorArchitecture) { $env:PROCESSOR_ARCHITECTURE = $ProcessorArchitecture } else { Remove-Item Env:\PROCESSOR_ARCHITECTURE -ErrorAction SilentlyContinue }
  if ($ProcessorArchitew6432) { $env:PROCESSOR_ARCHITEW6432 = $ProcessorArchitew6432 } else { Remove-Item Env:\PROCESSOR_ARCHITEW6432 -ErrorAction SilentlyContinue }
  $env:PRIKK_INSTALL_DIR = $InstallDir
  $env:PRIKK_INSTALL_BASE_URL = "http://localhost:$Port"
  $server = Start-StaticFileServer -Directory $ServeDir -Port $Port
  try {
    # 0.54.1b: a refusal row's own install.ps1 prints its `throw`'s error record to stderr and
    # exits non-zero, by design -- that refusal is this control's own point. In Windows PowerShell
    # (5.1 and earlier), redirecting a native process's stderr with `2>&1` turns each stderr line
    # into an ErrorRecord that still obeys $ErrorActionPreference, so this file's own top-of-script
    # `$ErrorActionPreference = 'Stop'` made the capture statement itself a terminating error at the
    # first refusal row CI reached, killing the whole run before it could read $LASTEXITCODE or
    # report anything. PowerShell 7.2+ changed this: a native command's redirected stderr is never
    # subject to $ErrorActionPreference there, only its exit code is (via $LASTEXITCODE, read
    # below) -- so `pwsh` was never affected, but setting 'Continue' here is harmless for it too.
    # 'Continue' applies only around this one capture, restored in its own `finally` regardless of
    # what the row did, so the script-wide 'Stop' still governs everything else in this file.
    $previousEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
      $rowOutput = & $enginePath -NoProfile -ExecutionPolicy Bypass -File $ScriptPath 2>&1
    } finally {
      $ErrorActionPreference = $previousEap
    }
    $rowExitCode = $LASTEXITCODE
    return @{
      Output    = (($rowOutput | ForEach-Object { "$_" }) -join "`n")
      ExitCode  = $rowExitCode
      Installed = (Test-Path -Path (Join-Path $InstallDir "prikk.exe") -PathType Leaf)
    }
  } finally {
    Stop-StaticFileServer $server
    Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:\PRIKK_INSTALL_BASE_URL -ErrorAction SilentlyContinue
    Remove-UserPathEntryIfPresent $InstallDir
  }
}

try {
  # --- RED: the ARM64 row and the x86-only row, against the perturbed (old, .NET-based) script ---
  $redArm64 = Invoke-ArchRow -ScriptPath $perturbedArch6Path -ProcessorArchitecture "ARM64" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-red-arm64") -Port 18090 -ServeDir $distDirResolved
  Assert-True ($redArm64.Installed -and -not ($redArm64.Output -like "*x64 emulation*")) "RED: ARM64 row -- the perturbed install.ps1 (old RuntimeInformation-based check) installs without printing the emulation line, because the real CI runner's own .NET always answers X64 -- the control can fail"

  $redX86Only = Invoke-ArchRow -ScriptPath $perturbedArch6Path -ProcessorArchitecture "x86" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-red-x86") -Port 18091 -ServeDir $distDirResolved
  Assert-True ($redX86Only.Installed) "RED: x86-only row -- the perturbed install.ps1 (old RuntimeInformation-based check) installs where the real script must refuse, because the real CI runner's own .NET always answers X64 -- the control can fail"

  # --- GREEN: all five table rows, against the real, unperturbed install.ps1 -----------------------
  $greenAmd64 = Invoke-ArchRow -ScriptPath $installScriptPath -ProcessorArchitecture "AMD64" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-green-amd64") -Port 18092 -ServeDir $distDirResolved
  Assert-True ($greenAmd64.ExitCode -eq 0) "GREEN: AMD64/unset -- install.ps1 exits 0"
  Assert-True ($greenAmd64.Installed) "GREEN: AMD64/unset -- installs"
  Assert-True (-not ($greenAmd64.Output -like "*x64 emulation*")) "GREEN: AMD64/unset -- no emulation line is printed"

  $greenWow64 = Invoke-ArchRow -ScriptPath $installScriptPath -ProcessorArchitecture "x86" -ProcessorArchitew6432 "AMD64" -InstallDir (Join-Path $scratchRoot "control6-green-wow64") -Port 18093 -ServeDir $distDirResolved
  Assert-True ($greenWow64.ExitCode -eq 0) "GREEN: x86/AMD64 (PROCESSOR_ARCHITEW6432) -- install.ps1 exits 0"
  Assert-True ($greenWow64.Installed) "GREEN: x86/AMD64 (PROCESSOR_ARCHITEW6432) -- installs"
  Assert-True (-not ($greenWow64.Output -like "*x64 emulation*")) "GREEN: x86/AMD64 (PROCESSOR_ARCHITEW6432) -- no emulation line is printed"

  $greenArm64 = Invoke-ArchRow -ScriptPath $installScriptPath -ProcessorArchitecture "ARM64" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-green-arm64") -Port 18094 -ServeDir $distDirResolved
  Assert-True ($greenArm64.ExitCode -eq 0) "GREEN: ARM64/unset -- install.ps1 exits 0"
  Assert-True ($greenArm64.Installed) "GREEN: ARM64/unset -- installs"
  Assert-True ($greenArm64.Output -like "*x64 emulation*") "GREEN: ARM64/unset -- the emulation line is printed"

  $greenX86Only = Invoke-ArchRow -ScriptPath $installScriptPath -ProcessorArchitecture "x86" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-green-x86") -Port 18095 -ServeDir $distDirResolved
  Assert-True ($greenX86Only.ExitCode -ne 0) "GREEN: x86/unset -- install.ps1 exits non-zero"
  Assert-True (-not $greenX86Only.Installed) "GREEN: x86/unset -- installs nothing"
  Assert-True ($greenX86Only.Output -like "*Windows/x86*") "GREEN: x86/unset -- the refusal names x86"

  $greenEmpty = Invoke-ArchRow -ScriptPath $installScriptPath -ProcessorArchitecture "" -ProcessorArchitew6432 "" -InstallDir (Join-Path $scratchRoot "control6-green-empty") -Port 18096 -ServeDir $distDirResolved
  Assert-True ($greenEmpty.ExitCode -ne 0) "GREEN: empty/unset -- install.ps1 exits non-zero"
  Assert-True (-not $greenEmpty.Installed) "GREEN: empty/unset -- installs nothing"
  Assert-True ($greenEmpty.Output -like "*Windows/unknown*") "GREEN: empty/unset -- the refusal names unknown (the empty value, displayed)"
} finally {
  if ($originalProcessorArchitecture) { $env:PROCESSOR_ARCHITECTURE = $originalProcessorArchitecture } else { Remove-Item Env:\PROCESSOR_ARCHITECTURE -ErrorAction SilentlyContinue }
  if ($originalProcessorArchitew6432) { $env:PROCESSOR_ARCHITEW6432 = $originalProcessorArchitew6432 } else { Remove-Item Env:\PROCESSOR_ARCHITEW6432 -ErrorAction SilentlyContinue }
}

# ---------------------------------------------------------------------------
# Control 7 (0.56.0 step U2/U3/U4): the uninstall.ps1 guard added in step U -- `if ($args.Count -gt
# 0) { throw ... }`, sitting outside the `& { ... }` wrapper (see uninstall.ps1.txt's own comment
# for why it has to sit there).
#
# 7a is a real control: `-File uninstall.ps1 -Prefix C:\x` (an argument it does not accept) must
# refuse and remove nothing, the same shape as `install.ps1`'s own argument handling and as
# `uninstall.sh`'s own `unrecognized_argument_refuses_and_removes_nothing` test.
#
# 7b: a caller with its own unbound arguments must still be able to iex the one-line form. The
# worry (review `0.56.0-step-u2-review-v1.md`): Invoke-Expression's own documented behavior is that
# it does not create a new scope for what it runs, so a bare `$args` reference inside the pasted
# text resolves via ordinary PowerShell variable lookup against whatever `$args` already exists in
# the ambient scope -- plausibly the CALLER's own `$args`, which would make the guard throw exactly
# when it must not.
#
# 0.56.0 step U3 turned this into a three-context measurement (printing facts, asserting nothing)
# rather than guess at the answer, because the prediction above was untested against a real
# pwsh/powershell. **Measured on CI** (review `0.56.0-step-u3-review-v1.md`, run `42030109663`,
# both Windows PowerShell 5.1 and PowerShell 7): `$args.Count` inside text run via
# `Invoke-Expression` reads **0**, even when the child script that ran the `iex` itself had two
# arguments (`extra1 extra2`) -- the opposite of what was predicted. Under a direct `-File
# uninstall.ps1 extra1 extra2` invocation (no `iex` involved), `$args.Count` reads **2**, as
# expected. So the guard does not misfire for a real `irm | iex` one-liner run from a caller with
# stray arguments of its own, and needs no change.
#
# 0.56.0 step U4 (this round) turns 7b back into a real, permanent control on that now-measured
# fact -- with one addition the review itself asked for: an input check. The U3 measurement never
# printed the CHILD script's own `$args.Count` before it ran `iex`, so nothing actually confirmed
# `extra1 extra2` reached the child process at all (this project's own "verify the measurement ran"
# discipline: an unapplied input reads identical to a correctly-passing one). 7b's child script now
# prints that count first, and the test asserts it is exactly 2, before trusting anything the
# `iex`'d uninstall itself does. The U3 measurement scaffolding (the instrumented copy of
# uninstall.ps1's own text, the three-context printing, the `param()` probe) is removed -- a
# permanent test file holds controls, not one-time experiments; its facts are preserved in that
# review instead.
# ---------------------------------------------------------------------------
Write-Section "Control 7: the uninstall.ps1 argument guard (7a: an unrecognized argument; 7b: iex from a caller with its own arguments)"

# --- (a): an unexpected -File argument must refuse and remove nothing -------------------------
$installDir7a = Join-Path $scratchRoot "control7a"
New-Item -ItemType Directory -Force -Path $installDir7a | Out-Null
$fakeBinary7a = Join-Path $installDir7a "prikk.exe"
Set-Content -Path $fakeBinary7a -Value "fake prikk binary for Control 7a"
$env:PRIKK_INSTALL_DIR = $installDir7a
try {
  # Same 'Continue' idiom Control 6's Invoke-ArchRow already uses: a refusal row's own `throw`
  # must not itself become a terminating error for this outer test script when its stderr is
  # captured with 2>&1 under Windows PowerShell 5.1.
  $previousEap7a = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $output7a = & $enginePath -NoProfile -ExecutionPolicy Bypass -File $uninstallScriptPath -Prefix C:\x 2>&1
  } finally {
    $ErrorActionPreference = $previousEap7a
  }
  $exitCode7a = $LASTEXITCODE
  Assert-True ($exitCode7a -ne 0) "Control 7a: 'uninstall.ps1 -Prefix C:\x' (an argument it does not accept) exits non-zero"
  Assert-True (Test-Path -Path $fakeBinary7a -PathType Leaf) "Control 7a: the fake binary survives the refusal"
} finally {
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
}

# --- (b): a caller with its own unbound arguments must still be able to iex the one-line form ---
$installDir7b = Join-Path $scratchRoot "control7b"
New-Item -ItemType Directory -Force -Path $installDir7b | Out-Null
$fakeBinary7b = Join-Path $installDir7b "prikk.exe"
Set-Content -Path $fakeBinary7b -Value "fake prikk binary for Control 7b"
$env:PRIKK_INSTALL_DIR = $installDir7b
try {
  # The Control-4 child-process idiom: a genuinely separate PowerShell process (not a nested
  # scriptblock in this test script's own process), built from a here-string with its own
  # placeholder replaced, so the pasted uninstall.ps1 text is evaluated via Invoke-Expression with
  # no wrapping try/catch or scriptblock around the iex call -- the shape the uninstall.ps1 guard
  # must survive for a real `irm | iex` one-liner run from a caller that has stray arguments of
  # its own.
  #
  # 0.56.0 step U4 (review `0.56.0-step-u3-review-v1.md`'s own "verify the measurement ran" gap):
  # the child script prints its own $args.Count FIRST, before it does anything else -- the test
  # below asserts this is exactly 2, so a future change to how this child is invoked can't
  # silently stop passing extra1/extra2 through and have this control still read green for the
  # wrong reason.
  $child7bTemplate = @'
Write-Output "PRIKK_CHILD_ARGSCOUNT=$($args.Count)"
Invoke-Expression (Get-Content -Path '__UNINSTALL_SCRIPT_PATH__' -Raw)
Write-Output "PRIKK_SENTINEL=reached-after-iex"
'@
  $child7bContent = $child7bTemplate.Replace('__UNINSTALL_SCRIPT_PATH__', $uninstallScriptPath)
  $child7bPath = Join-Path $childScriptsDir "child-7b.ps1"
  Set-Content -Path $child7bPath -Value $child7bContent

  # extra1/extra2 are positional arguments to the CHILD script's own invocation -- they populate
  # the child script's own $args, simulating a caller (a wrapper script, a profile function) that
  # has stray arguments of its own, unrelated to anything the user means for uninstall.ps1 to see.
  $previousEap7b = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $output7b = & $enginePath -NoProfile -File $child7bPath extra1 extra2 2>&1
  } finally {
    $ErrorActionPreference = $previousEap7b
  }
  $exitCode7b = $LASTEXITCODE

  $childArgsCount7b = ($output7b | Where-Object { "$_" -like "PRIKK_CHILD_ARGSCOUNT=*" }) -replace '^PRIKK_CHILD_ARGSCOUNT=', ''
  Assert-True ($childArgsCount7b -eq '2') "Control 7b: the input check -- the child script's own `$args.Count is 2 (extra1/extra2 actually reached it), confirmed before trusting anything below"

  Assert-True ($exitCode7b -eq 0) "Control 7b: the child process (invoked with its own extra1/extra2 arguments) exits 0 after iex'ing uninstall.ps1's text"
  Assert-True (-not (Test-Path -Path $fakeBinary7b)) "Control 7b: the fake binary is removed by the iex'd uninstall -- the guard did not mistake the child script's own arguments for the user's"
  $sentinel7b = ($output7b | ForEach-Object { "$_" }) -contains "PRIKK_SENTINEL=reached-after-iex"
  Assert-True $sentinel7b "Control 7b: the sentinel after the iex'd uninstall was reached -- the guard did not throw and kill the child process first"
} finally {
  Remove-Item Env:\PRIKK_INSTALL_DIR -ErrorAction SilentlyContinue
}

Remove-Item -Path $scratchRoot -Recurse -Force -ErrorAction SilentlyContinue

Write-Section "Summary"
if ($script:FailureCount -gt 0) {
  Write-Host "$($script:FailureCount) assertion(s) failed" -ForegroundColor Red
  exit 1
} else {
  Write-Host "All assertions passed" -ForegroundColor Green
  exit 0
}
