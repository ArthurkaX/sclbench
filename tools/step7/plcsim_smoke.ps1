<#
.SYNOPSIS
  PLCSIM smoke test of a STEP 7 project: memory reset, download, RUN for some seconds, the CPU's mode
  and its diagnostic buffer, each step logged with its result or its error.

.DESCRIPTION
  Compares a rebuilt project with its original in the simulator: run it on both and compare the
  `download blocks` line, the mode at the end and the two buffers without their time stamps.
  A block whose download fails on the connection ("Online: Connection aborted", seen once at OB1 and
  gone on the next run) is downloaded again over a newly opened project, at most twice, each time
  logged as `retry BLOCK: error`; the line ends `retries N`. Any other error fails the block at once.
  A buffer holds the last 120 events; with no I/O present a program fills it with access errors
  of its last scan, the same in both when the code is the same.

  Runs in 32-bit PowerShell (Simatic COM) in the interactive session PLCSIM's window is in
  (a scheduled task of the user), never in session 0: STEP 7 and PLCSIM open dialogs there no one sees.

  A PLCSIM left running from another project (another CPU, another interface) takes the pick of an
  interface without applying it: every download then fails on an empty logical device ("Registry
  entry 'Software\Siemens\SINEC\LogDevices\\L4_PROTOCOL' not found") while RUN and the buffer look
  fine. PLCSIM is therefore always started again. Read the `download blocks : ok N` line.

  STEP 7 waits 2.6 s on each change of a project and each download when the user may not write
  NotiFile.dat and RegFile.dat beside it (see import_build.ps1): a download of 750 blocks then
  takes hours instead of minutes.

.PARAMETER Project
  The project folder (with its .s7p).
.PARAMETER Out
  The log. The diagnostic buffer goes to OUT.diag.txt.
.PARAMETER Seconds
  How long the CPU runs before its mode is read.
.PARAMETER ProgramPath
  The LogPath of the S7 program; without it the program with the most blocks.
.PARAMETER Template
  A project folder whose station has a CPU that goes online to PLCSIM without a password (MPI 2):
  the program's blocks are copied into its first program and downloaded from there, without system
  data. For an upload whose station goes online through a network or a password. Without it the
  program's own station is used: its system data are downloaded first (an S7-400 upload, its CPU on DP).
.PARAMETER Iface
  The item of PLCSIM's interface combo to pick (plcsim_combo.ps1): 0 PLCSIM(MPI), 1 PLCSIM(PROFIBUS).
.PARAMETER Keep
  Leave PLCSIM running with the program, for an upload from it. Without it PLCSIM is stopped at the
  end: a running PLCSIM holds a STEP 7 licence key, and the next SCL compile (oracle, import) then
  waits on a licence dialog no one sees.
.PARAMETER TestAbort
  For a test of the retry only: the first download of this block fails as a lost connection would,
  without reaching STEP 7; the retry and the reopened project are real.
#>
param(
  [Parameter(Mandatory = $true)] [string] $Project,
  [Parameter(Mandatory = $true)] [string] $Out,
  [int] $Seconds = 20,
  [string] $ProgramPath = '',
  [string] $Template = '',
  [int] $Iface = 0,
  [switch] $Keep,
  [string] $TestAbort = ''
)
$started = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
$script:steps = New-Object Collections.ArrayList
$script:dlOk = 0; $script:dlFailed = 0
$script:retries = 0; $script:gaveUp = 0
# the connection's errors, worth a second try; any other is the block's own
$connectionError = '(?i)\bconnection\b.*\b(aborted|lost)\b|\b(aborted|lost)\b.*\bconnection\b|\btime[ -]?out\b|\btimed out\b'
$script:stateEnd = ''; $script:modState = $null
"start $(Get-Date -f HH:mm:ss) $Project" | Set-Content $Out -Encoding UTF8
# an Add-Content can fail while another program holds the file (the host's look at the log, a virus
# scanner: the suspected loss of `done` on 12-07, not shown): tried again, and never thrown
function say($t) {
  $line = "$(Get-Date -f HH:mm:ss) $t"
  for ($i = 0; $i -lt 10; $i++) {
    try { Add-Content -Path $Out -Value $line -Encoding UTF8 -ErrorAction Stop; return }
    catch { Start-Sleep -Milliseconds 300 }
  }
}
function Step($name, [scriptblock]$body) {
  try {
    $r = & $body
    say "OK  $name : $r"
    [void]$script:steps.Add([ordered]@{ item = $name; outcome = 'ok'; note = "$r" })
  } catch {
    $msg = $_.Exception.Message
    say "ERR $name : $msg"
    [void]$script:steps.Add([ordered]@{ item = $name; outcome = 'fail'; note = "$msg" })
  }
}
$code = '^(OB|FC|FB|DB|UDT|SFC|SFB|VAT)\d+$'
function Blocks($program) { @($program.Next | Where-Object { $_.Name -in 'Blocks', 'Bausteine' })[0] }
# the program blocks to download, by name, in the order STEP 7 lists them
function Block-Table {
  $t = [ordered]@{}
  foreach ($b in @($script:blk.Next)) { if ($b.Name -match '^(OB|FC|FB|DB)\d+$') { $t[$b.Name] = $b } }
  $t
}
# A new Simatic server and the online project opened again, as plcsim_diag.ps1 does after a close;
# PLCSIM is left as it is, with the blocks downloaded so far. Never Projects.Remove: it deletes.
function Reopen-Online {
  # Close fails at times after an online call
  try { [void]$script:s.Close() } catch { }
  $script:s = New-Object -ComObject Simatic.Simatic
  $script:s.UnattendedServerMode = $true
  $s7p = @(Get-ChildItem $script:online -Filter *.s7p)[0].FullName
  $opened = @($script:s.Projects | Where-Object { $_.LogPath -eq (Split-Path $s7p) })[0]
  if (-not $opened) { $opened = $script:s.Projects.Add($s7p) }
  $program = @($opened.Programs) | Where-Object { $_.LogPath -eq $script:onlineProgram } | Select-Object -First 1
  if (-not $program) { throw "no S7 program $($script:onlineProgram) in $s7p" }
  $script:p = $opened; $script:pr = $program; $script:blk = Blocks $program
  $script:byName = Block-Table
}
# one block, again after a connection error; throws what is left
function Download-Block($name) {
  for ($attempt = 0; ; $attempt++) {
    try {
      if ($name -eq $TestAbort -and $attempt -eq 0) { throw 'Online: Connection aborted (-TestAbort)' }
      [void]$script:byName[$name].Download(1)
      return
    } catch {
      $msg = $_.Exception.Message
      if ($msg -notmatch $connectionError) { throw }
      # three blocks lost for good: the connection is gone, no more waiting for it
      if ($attempt -ge 2 -or $script:gaveUp -ge 3) { $script:gaveUp++; throw }
      $script:retries++
      say "retry ${name}: $($msg -replace '\s+', ' ')"
      Start-Sleep 5
      try { Reopen-Online } catch { say "  reopen failed: $($_.Exception.Message)" }
    }
  }
}
function Pick-Iface($tag) {
  $f = "$Out.combo.txt"
  Step $tag { & (Join-Path $PSScriptRoot 'plcsim_combo.ps1') -Index $Iface -Out $f; (Get-Content $f) -join ' ## ' }
}

Step 'stop old PLCSIM' { $old = @(Get-Process s7wsvapx -EA 0); $old | Stop-Process -Force; Start-Sleep 3; "$($old.Count) stopped" }
Step 'prosim' { $script:ps = New-Object -ComObject S7wspsmx.S7ProSim; $script:ps.StartPLCSim(''); 'started' }
Start-Sleep 3
Step 'connect' { $script:ps.Connect(); "state $($script:ps.GetState())" }
Step 'stop' { $script:ps.SetState('STOP'); $script:ps.GetState() }
Step 'mres' { $script:ps.SetState('MRES'); Start-Sleep 3; $script:ps.GetState() }
Step 'stop2' { $script:ps.SetState('STOP'); $script:ps.GetState() }
# PLCSIM starts, and MRES puts it back, on TCP/IP
Pick-Iface 'iface'

Step 'simatic' { $script:s = New-Object -ComObject Simatic.Simatic; $script:s.UnattendedServerMode = $true; 'ok' }
Step 'open' { $script:p = $script:s.Projects.Add((Get-ChildItem $Project -Filter *.s7p)[0].FullName); $script:p.Name }
Step 'program' {
  $script:pr = @($script:p.Programs) | Where-Object { -not $ProgramPath -or $_.LogPath -eq $ProgramPath } |
    Sort-Object { -@((Blocks $_).Next).Count } | Select-Object -First 1
  $script:blk = Blocks $script:pr
  "$($script:pr.LogPath) blocks $(@($script:blk.Next).Count)"
}
$script:online = $Project; $script:onlineProgram = $script:pr.LogPath
if ($Template) {
  # about 1 s a block from there (from a program without a station 11 s)
  Step 'template' {
    $h = $script:s.Projects.Add((Get-ChildItem $Template -Filter *.s7p)[0].FullName)
    $hp = @($h.Programs) | Select-Object -First 1
    $hb = Blocks $hp
    @($hb.Next) | Where-Object { $_.Name -match $code } | ForEach-Object { $_.Remove() }
    $n = 0; $bad = @()
    foreach ($b in @($script:blk.Next)) {
      if ($b.Name -notmatch '^(OB|FC|FB|DB|UDT|SFC|SFB)\d+$') { continue }
      try { [void]$b.Copy($hb); $n++ } catch { $bad += "$($b.Name): $($_.Exception.Message)" }
    }
    $bad | Select-Object -First 20 | ForEach-Object { say "  copy failed $_" }
    $script:pr = $hp; $script:blk = $hb
    $script:online = $Template; $script:onlineProgram = $hp.LogPath
    "$($hp.LogPath) copied $n failed $($bad.Count) now $(@($hb.Next).Count)"
  }
} else {
  Step 'download sysdata' {
    $n = 0
    foreach ($b in @($script:blk.Next)) { if ($b.Name -match $code) { continue }; $b.Download(1); $n++ }
    "$n items"
  }
  # the system data of a CPU on DP move PLCSIM's interface
  Pick-Iface 'iface after sysdata'
}
Step 'module' { "$($script:pr.Module.Name)" }
# block by block: an upload's own system data may protect the CPU with a password
Step 'download blocks' {
  $ok = 0; $bad = @()
  $script:byName = Block-Table
  foreach ($name in @($script:byName.Keys)) {
    try { Download-Block $name; $ok++ } catch { $bad += "${name}: $($_.Exception.Message)" }
    if ((($ok + $bad.Count) % 50) -eq 0) { say "  ... $($ok + $bad.Count) $name" }
  }
  $bad | Select-Object -First 20 | ForEach-Object { say "  failed $_" }
  if ($ok -eq 0) { say 'WARNING no block was downloaded: RUN and the buffer below say nothing of the program' }
  $script:dlOk = $ok; $script:dlFailed = $bad.Count
  "ok $ok failed $($bad.Count) retries $($script:retries)"
}
Step 'online count by kind' { (@($script:pr.OnlineBlocks) | ForEach-Object { $_.Name -replace '\d+$', '' } | Group-Object | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ' ' }

Step 'scanmode' { $script:ps.SetScanMode(1); $script:ps.GetScanMode() }
Step 'run' { $script:ps.SetState('RUN_P'); Start-Sleep 2; $script:ps.GetState() }
Start-Sleep $Seconds
Step 'state end' { $st = $script:ps.GetState(); $script:stateEnd = "$st"; $st }
Step 'modstate end' { $ms = $script:pr.ModuleState; $script:modState = [int]$ms; $ms }
Step 'stop end' { $script:ps.SetState('STOP'); $script:ps.GetState() }
# Close fails with E_FAIL after every online session; nothing after it needs the project closed
Step 'close' { try { $script:s.Close(); 'closed' } catch { "not closed: $($_.Exception.Message)" } }
Step 'diag buffer' { & (Join-Path $PSScriptRoot 'plcsim_diag.ps1') -Project $script:online -ProgramPath $script:onlineProgram -Out "$Out.diag.txt" }
if (-not $Keep) {
  Step 'stop PLCSIM' { $left = @(Get-Process s7wsvapx -EA 0); $left | Stop-Process -Force; "$($left.Count) stopped" }
}
$diagLines = @()
if (Test-Path "$Out.diag.txt") {
  $diagLines = @(Get-Content "$Out.diag.txt" | Where-Object { $_ -and $_ -notmatch '^\d{2}:\d{2}:\d{2}\.\d{3}' } | ForEach-Object { $_.TrimEnd() })
}
# a line before each of the last steps: a job that stops among them says where
say "diag lines $($diagLines.Count)"
$summary = [ordered]@{
  kind         = 'smoke'
  project      = $Project
  started      = $started
  finished     = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  download     = [ordered]@{ ok = $script:dlOk; failed = $script:dlFailed; retries = $script:retries }
  state_end    = $script:stateEnd
  module_state = $script:modState
  steps        = [object[]]@($script:steps)
  diag         = [object[]]$diagLines
}
$utf8 = New-Object Text.UTF8Encoding($false)
try {
  $json = ($summary | ConvertTo-Json -Depth 5) + "`n"
  say "summary $($json.Length) characters"
  [IO.File]::WriteAllText("$Out.json", $json, $utf8)
  say 'summary written'
} catch { say "ERR summary : $($_.Exception.Message)" }
# after the json is whole: the host stops the launcher's tree at this line
say 'done'
