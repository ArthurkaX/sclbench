<#
.SYNOPSIS
  Imports a sclbench build into a STEP 7 project: the symbol table, then every source of the
  build compiled in the order of its order.txt. The blocks the build lists as copy stay as the
  project holds them.

.DESCRIPTION
  Run it on a COPY of the project the build was made from (the upload project, say): each block
  the build has a source for is removed right before its source compiles, as the SCL compiler
  asks in a dialog before it writes over a block (the oracle's runs hung on it in session 0).
  The sources stay in the program's Sources folder: they are what the project is maintained
  with afterwards.

  A merged build (`sclbench merge build`) is imported into a copy of the OFFLINE project with
  -Other naming the upload project: its copy-other blocks are copied from there, its
  generate-other blocks too (and compiled from their generated sources for the SCL naming them,
  the upload's block put back at the end), its drop blocks removed after every compile. Consecutive sources of one kind compile as one source (batchNNN), which stays
  there in their place; -SourcePerBlock adds each block's own source as well.

  Then compare the result with the original before loading it into the PLC:
    sclbench verify ORIGINAL_PROJECT THIS_PROJECT

  STEP 7's COM server is 32-bit: the script starts itself again in 32-bit PowerShell when it
  runs in a 64-bit one.

.PARAMETER Project
  The project folder (the one holding the .s7p file), or the .s7p file.
.PARAMETER Build
  The build's folder for this program: OUT\<plc> of sclbench build, holding order.txt.
.PARAMETER Program
  The S7 program's name in the project. Without it, the program whose Blocks folder holds the
  most of order.txt's blocks; two programs holding as many (an upload station beside the
  offline one) must be told apart by name.
.PARAMETER Original
  The project the copy was made from: a block whose source does not compile is copied back from
  it (from the program of the same name), so the result holds every block, if not every name.
.PARAMETER Other
  The other project of a merged build (the upload, the copy being of the offline project): the
  blocks order.txt lists as copy-other and generate-other are copied from it. It is only read:
  never saved, and never removed from STEP 7's list (Projects.Remove deletes the project from
  disk). Without it a merged build's order.txt (copy-other, generate-other or drop lines, or the
  first line merge build writes) is refused before anything changes.
.PARAMETER OtherProgram
  The S7 program's name in -Other (default: the one named like -Program's, else the only one
  with a Blocks folder).
.PARAMETER OrderFile
  The order file in the build's folder (default: order.txt). patch.txt of `sclbench build --patch BASE`
  compiles only the blocks changed since BASE and the ones naming them: run it on a copy of the
  project BASE's import made, -Original still the project that import started from.
.PARAMETER BatchBytes
  The most bytes of sources one batch compiles (default 4 MB). Each compile costs about 13 s
  whatever its size (a real import: 424 compiles of batches capped at 60 KB, 92 of its 168 min);
  the sources with Scl_CreateDebugInfo stay under 60 KB together in any case.
.PARAMETER Log
  The log, one line per step, written as it goes (default: import.log in the build folder).
.PARAMETER SourcePerBlock
  Every block compiled in a batch also gets its own source in the Sources folder (not compiled
  again). Adding a source took 6 to 10 s in a project of 500 blocks (import of testproj/mega),
  as long as compiling it in a batch.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File import_build.ps1 -Project C:\S7Proj\plant_copy -Build C:\build\plc1
#>
param(
  [Parameter(Mandatory = $true)] [string] $Project,
  [Parameter(Mandatory = $true)] [string] $Build,
  [string] $Program,
  [string] $Original,
  [string] $Other,
  [string] $OtherProgram,
  [string] $Log,
  [string] $OrderFile = 'order.txt',
  [int] $BatchBytes = 4MB,
  [switch] $SourcePerBlock
)
$ErrorActionPreference = 'Stop'

if ([IntPtr]::Size -ne 4) {
  $ps32 = "$env:WINDIR\SysWOW64\WindowsPowerShell\v1.0\powershell.exe"
  $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-Project', $Project, '-Build', $Build)
  if ($Program) { $a += @('-Program', $Program) }
  if ($Original) { $a += @('-Original', $Original) }
  if ($Other) { $a += @('-Other', $Other) }
  if ($OtherProgram) { $a += @('-OtherProgram', $OtherProgram) }
  if ($Log) { $a += @('-Log', $Log) }
  $a += @('-OrderFile', $OrderFile, '-BatchBytes', $BatchBytes)
  if ($SourcePerBlock) { $a += '-SourcePerBlock' }
  & $ps32 @a
  exit $LASTEXITCODE
}

$Build = (Resolve-Path $Build).Path
if (-not $Log) { $Log = Join-Path $Build 'import.log' }
Set-Content -Path $Log -Value @() -Encoding UTF8
$started = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
$blockMap = [ordered]@{}
$done = 0; $failed = @(); $kept = 0; $compiled = 0; $dropped = 0
# the order.txt verb each block's line names (a source file: 'source'), kept beside its outcome
$verbOf = @{}
function Record-Block($item, $outcome, $note) {
  $verb = if ($script:verbOf.ContainsKey($item)) { $script:verbOf[$item] } else { '' }
  $script:blockMap[$item] = [ordered]@{ item = $item; verb = $verb; outcome = $outcome; note = "$note" }
}
function Write-Summary($err = '') {
  $summary = [ordered]@{
    kind     = 'import'
    project  = $(if ($script:proj) { $script:proj.LogPath } else { $Project })
    build    = $Build
    started  = $started
    finished = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    compiled = $script:done
    failed   = $script:failed.Count
    kept     = $script:kept
    dropped  = $script:dropped
    blocks   = [object[]]@($script:blockMap.Values)
  }
  if ($err) { $summary['error'] = $err }
  $utf8 = New-Object Text.UTF8Encoding($false)
  [IO.File]::WriteAllText((Join-Path $Build 'import.json'), ($summary | ConvertTo-Json -Depth 5) + "`n", $utf8)
}
# A guest's clock set right by a jump back mid-run (12 h, testproj/mega import lu3) leaves an FB
# compiled before it newer than an FB compiled after it that holds it as a multi-instance: STEP 7
# then refuses the latter's instance DB ("Time stamp of the FB ... is more recent"). Said once.
$lastTime = Get-Date
# Windows PowerShell's Add-Content fails while another program holds the file (the host's look at
# a log, a virus scanner): tried again, and never thrown, as a lost line must not end an import
function Append-Log($line) {
  for ($i = 0; $i -lt 10; $i++) {
    try { Add-Content -Path $Log -Value $line -Encoding UTF8 -ErrorAction Stop; return }
    catch { Start-Sleep -Milliseconds 300 }
  }
}
function Say($s) {
  $now = Get-Date
  if ($now -lt $script:lastTime.AddMinutes(-1)) {
    $w = "$(Get-Date -Format HH:mm:ss) WARNING the clock went back from $($script:lastTime.ToString('HH:mm:ss')): the instance DBs of FBs holding multi-instances compiled before may fail on time stamps; run the import again"
    Append-Log $w; Write-Host $w
  }
  $script:lastTime = $now
  $line = "$(Get-Date -Format HH:mm:ss) $s"; Append-Log $line; Write-Host $line
}
function Fail($s) { Say "ERROR $s"; Write-Summary $s; exit 2 }

# order.txt: BLOCK<TAB>FILE per line, BLOCK<TAB>copy for a block kept as the project holds it,
# BLOCK<TAB>generate for a copied block compiled first from the source STEP 7 generates for it,
# a third word 'original' for a block whose original goes back in at the end (the instance DB
# of a generated FB, compiled from its source only for the SCL calling through it),
# BLOCK<TAB>library for a system block the program lacks, taken from the Standard Library first,
# BLOCK<TAB>copy-other / generate-other / drop for a merged build relative to an offline copy,
# 'names' lines for the names a copied block keeps (information only)
$orderPath = Join-Path $Build $OrderFile
if (-not (Test-Path $orderPath)) { Fail "no $OrderFile in $Build" }
$order = @()
foreach ($line in Get-Content $orderPath) {
  $w = $line -split "\t"
  if ($w.Count -lt 2 -or $w[0] -eq 'names') { continue }
  $order += , @($w[0].Trim(), $w[1].Trim(), $(if ($w.Count -gt 2) { $w[2].Trim() } else { '' }))
}
$blocks = @($order | % { $_[0] })
$verbs = @('copy', 'generate', 'library', 'restore', 'copy-other', 'generate-other', 'drop')
foreach ($o in $order) { $verbOf[$o[0]] = $(if ($verbs -contains $o[1]) { $o[1] } else { 'source' }) }
# the verbs of a merged build need the other project: refused before anything changes
$otherVerbs = @('copy-other', 'generate-other', 'drop')
$needOther = @($order | ? { $otherVerbs -contains $_[1] } | % { "$($_[0]) $($_[1])" })
if ($needOther.Count -and -not $Other) {
  Fail "$OrderFile is a merged build's ($($needOther.Count) lines need -Other, the upload project: $($needOther -join ', ')); run again with -Other"
}
# one with none of those lines still takes blocks from the upload as sources: a failed one comes
# back from -Other, and without it from the original, the offline project (sclbench's MERGED_MARK)
if (-not $Other -and (@(Get-Content $orderPath -TotalCount 1)[0] -like '# sclbench merge build*')) {
  Fail "$OrderFile is a merged build's: a failed source's block comes back from the upload; run again with -Other"
}
# the blocks taken from -Other: copy-other and generate-other
$otherSet = @{}; foreach ($o in @($order | ? { $_[1] -eq 'copy-other' -or $_[1] -eq 'generate-other' })) { $otherSet[$o[0]] = $o[1] }

# STEP 7 opens these for writing on every change of a project (a block or source added or
# removed): one the user may not write is retried 5 times with a 250 ms sleep, 2.6 s each,
# so an Add took 10.4 s and a Remove 5.3 s instead of 0.2 s (the guest granted Users only
# reading them; a stack sample of the sleep named them)
$s7dir = Join-Path ${env:ProgramFiles(x86)} 'Siemens\Step7'
foreach ($f in 'NotiFile.dat', 'RegFile.dat') {
  $path = Join-Path $s7dir $f
  if (-not (Test-Path $path)) { continue }
  try { $h = [IO.File]::Open($path, 'Open', 'ReadWrite', 'ReadWrite'); $h.Close() }
  catch {
    Say "WARNING $path is not writable by $env:USERNAME: each change of the project waits 2.6 s for it; as an administrator: icacls `"$path`" /grant *S-1-5-32-545:(M)"
  }
}
$s = New-Object -ComObject Simatic.Simatic
# no dialogs where STEP 7 can do without them; the SCL compiler's own ones are avoided below
$s.UnattendedServerMode = $true
function Open-Project($path) {
  $s7p = if ($path -like '*.s7p') { $path } else { @(Get-ChildItem $path -Filter *.s7p)[0].FullName }
  if (-not $s7p) { Fail "no .s7p in $path" }
  $dir = Split-Path $s7p
  foreach ($p in $s.Projects) { if ($p.LogPath -eq $dir) { return $p } }
  return $s.Projects.Add($s7p)
}
$proj = Open-Project $Project
Say "project $($proj.Name) ($($proj.LogPath))"

# the program's folders under their English or German names
function Child($prog, $names) { @($prog.Next | ? { $names -contains $_.Name })[0] }
# The folders by their COM type, as a project may name them otherwise (the oracle template's
# program holds "Sources Files", 1122308, beside "Blocks", 1138689).
$BlocksType = 1138689; $SourcesType = 1122308
function Folder($prog, $type, $names) {
  $f = @($prog.Next | ? { [int]$_.ConcreteType -eq $type })[0]
  if ($f) { $f } else { Child $prog $names }
}
$best = -1; $tie = $false; $pr = $null
foreach ($prog in @($proj.Programs)) {
  if ($Program -and $prog.Name -ne $Program) { continue }
  $b = Folder $prog $BlocksType @('Blocks', 'Bausteine')
  if (-not $b) { continue }
  $have = @{}; foreach ($x in $b.Next) { $have[$x.Name] = $true }
  $hits = @($blocks | ? { $have.ContainsKey($_) }).Count
  if ($hits -gt $best) { $best = $hits; $pr = $prog; $tie = $false } elseif ($hits -eq $best) { $tie = $true }
}
if (-not $pr) { Fail "no S7 program$(if ($Program) { " named $Program" }) with a Blocks folder" }
if ($tie) { Fail "several programs hold $best of the build's blocks: name one with -Program" }
$blk = Folder $pr $BlocksType @('Blocks', 'Bausteine')
$src = Folder $pr $SourcesType @('Sources', 'Quellen')
if (-not $src) { Fail "program $($pr.Name) has no Sources folder: add one in SIMATIC Manager (Insert > S7 Software > Source Folder) and run again" }
Say "program $($pr.Name): $best of $($blocks.Count) blocks of the build there"
# Blocks and sources looked up by name in tables: a pass over the folder's COM items took seconds
# with 500 blocks and 300 sources, several times a source (import of testproj/mega: 18 s a source).
# The block table is read again after each compile and copy, the source table kept as sources are added.
function Read-Blocks { $script:blkMap = @{}; foreach ($x in $blk.Next) { $script:blkMap[$x.Name] = $x } }
function Has($name) { $blkMap.ContainsKey($name) }
function Remove-Block($name) { if ($blkMap.ContainsKey($name)) { $blkMap[$name].Remove() | Out-Null; $blkMap.Remove($name) } }
$srcMap = @{}; foreach ($x in $src.Next) { $srcMap[$x.Name] = $x }
function Add-Source($base, $path) {
  if ($srcMap.ContainsKey($base)) { $srcMap[$base].Remove() | Out-Null; $srcMap.Remove($base) }
  $x = $src.Next.Add($base, 65, $path); $srcMap[$base] = $x; $x
}
Read-Blocks
$origBlk = $null
if ($Original) {
  $op = Open-Project $Original
  if ($op.LogPath -eq $proj.LogPath) { Fail "-Original is the project itself" }
  $oprog = @($op.Programs | ? { $_.Name -eq $pr.Name })[0]
  if (-not $oprog) { Fail "the original has no program named $($pr.Name)" }
  $origBlk = Folder $oprog $BlocksType @('Blocks', 'Bausteine')
}
$origMap = @{}; if ($origBlk) { foreach ($x in $origBlk.Next) { $origMap[$x.Name] = $x } }
# The other project of a merged build (the upload): only read, its blocks copied into the program.
# It may be the project itself when one project holds both programs, never the same program.
$otherMap = @{}
if ($Other) {
  $xp = Open-Project $Other
  $xname = if ($OtherProgram) { $OtherProgram } else { $pr.Name }
  if ($xp.LogPath -eq $proj.LogPath -and $xname -eq $pr.Name) { Fail "-Other is the project itself with the same program: name the upload's program with -OtherProgram" }
  $xprog = @($xp.Programs | ? { $_.Name -eq $xname })[0]
  if (-not $xprog -and -not $OtherProgram) {
    $withBlocks = @($xp.Programs | ? { Folder $_ $BlocksType @('Blocks', 'Bausteine') })
    if ($withBlocks.Count -eq 1) { $xprog = $withBlocks[0] }
  }
  if (-not $xprog) { Fail "-Other has no program named $xname$(if (-not $OtherProgram) { ' and not just one with a Blocks folder: name it with -OtherProgram' })" }
  $otherBlk = Folder $xprog $BlocksType @('Blocks', 'Bausteine')
  if (-not $otherBlk) { Fail "-Other's program $($xprog.Name) has no Blocks folder" }
  foreach ($x in $otherBlk.Next) { $otherMap[$x.Name] = $x }
  Say "other project $($xp.Name) ($($xp.LogPath)), program $($xprog.Name): $($otherMap.Count) blocks, $($otherSet.Count) taken from it"
}
# A block whose source wrote none goes back as it was: from -Other when the merged build takes it
# from there ($fromOther), else from the original.
function Restore($name, $fromOther = $false) {
  if (Has $name) { return '' }
  if ($fromOther -and $otherMap.ContainsKey($name)) {
    try { $otherMap[$name].Copy($blk) | Out-Null; Read-Blocks; return "; the other project's block copied back" } catch { return "; copying it back failed: $_" }
  }
  if (-not $origBlk) { return '' }
  $x = $origMap[$name]
  if (-not $x) { return '; not in the original either' }
  try { $x.Copy($blk) | Out-Null; Read-Blocks; return '; the original block copied back' } catch { return "; copying it back failed: $_" }
}

$sdf = Join-Path $Build 'Symbols.sdf'
if (Test-Path $sdf) {
  # 2 = S7SymImportOverwriteOperandLeading: an address the table names already takes the build's
  # name (oracle symimp3: flags 0 and 1 gave the address a second symbol)
  try { $n = $pr.SymbolTable.Import($sdf, 2); Say "symbols imported ($n new)" } catch { Fail "symbol import: $_" }
}

$session = [Diagnostics.Process]::GetCurrentProcess().SessionId
# STEP 7 shows the import's log in Notepad (S7Tmp\sym_imp.txt), a window left open on the user's
# desktop after every import: closed here, only that one, as it may open a moment after Import returns
if (Test-Path $sdf) {
  for ($i = 0; $i -lt 10; $i++) {
    $symView = @(Get-WmiObject Win32_Process -Filter "Name='notepad.exe'" -ErrorAction SilentlyContinue |
      ? { $_.SessionId -eq $session -and $_.CommandLine -like '*\S7Tmp\sym_imp.txt*' })
    if ($symView.Count) { $symView | % { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }; break }
    Start-Sleep -Milliseconds 500
  }
}
function Stop-Editors($all) {
  $names = if ($all) { @('s7elonls64', 's7sclapx', 'S7kafapx') } else { @('s7elonls64', 'S7kafapx') }
  Get-Process -Name $names -ErrorAction SilentlyContinue | ? SessionId -eq $session | Stop-Process -Force -ErrorAction SilentlyContinue
  # a killed STL editor can leave its window state corrupt, and then every STL compile fails
  Remove-Item 'HKCU:\Software\Siemens\STEP7\2.0\Applications\S7KAFAPX' -Recurse -Force -ErrorAction SilentlyContinue
}

# A merged build's blocks taken from -Other, before anything compiles, as the sources may name them:
# each removed first (copying over a block asks in a hidden dialog whether to overwrite it), UDTs
# and code blocks before DBs, so an instance DB comes after the FB it is of. A generate-other block
# is compiled from its generated source further on, like a generate one, and put back from -Other.
function Other-Rank($name) { if ($name -like 'UDT*') { 0 } elseif ($name -like 'DB*') { 2 } else { 1 } }
foreach ($name in @($otherSet.Keys | Sort-Object { Other-Rank $_ }, { $_ })) {
  $x = $otherMap[$name]
  if (-not $x) { Say "$name COPY FAILED: not in the other project"; $failed += $name; Record-Block $name 'failed' 'COPY FAILED: not in the other project'; continue }
  Remove-Block $name
  try { $x.Copy($blk) | Out-Null; Say "$name copied from the other project"; Record-Block $name 'kept' 'copied from the other project' }
  catch { Say "$name COPY FAILED $_"; $failed += $name; Record-Block $name 'failed' "COPY FAILED $_" }
}
if ($otherSet.Count) { Read-Blocks }

# System blocks the sources call that the program lacks (an upload need not hold every system
# block its code calls): copied from STEP 7's Standard Library, as SCL calls only a block the program holds
# ("Function not defined", import of a rebuilt upload). One the program holds is an upload's, without
# its declaration (testproj/mega: SFC58 held, "Function not defined"): replaced, and put back at the end.
$libReplaced = @()
$fromLib = @($order | ? { $_[1] -eq 'library' } | % { $_[0] })
if ($fromLib.Count) {
  $lib = @($s.Projects | ? { $_.LogPath -like '*\S7libs\stdlib30' })[0]
  if (-not $lib) { Say "no Standard Library (S7libs\stdlib30): $($fromLib -join ' ') not copied" }
  else {
    $libBlocks = @(foreach ($p in @($lib.Programs)) { $b = Folder $p $BlocksType @('Blocks', 'Bausteine'); if ($b) { , @($p.Name, $b) } })
    foreach ($name in $fromLib) {
      $x = $null; $from = ''
      foreach ($lb in $libBlocks) { $x = @($lb[1].Next | ? { $_.Name -eq $name })[0]; if ($x) { $from = $lb[0]; break } }
      if (-not $x) { Say "$name not in the Standard Library"; continue }
      # copying over a block asks in a hidden dialog whether to overwrite it
      if (Has $name) { Remove-Block $name; $libReplaced += $name }
      try { $x.Copy($blk) | Out-Null; Say "$name copied from the Standard Library ($from)"; Record-Block $name 'kept' "copied from the Standard Library ($from)" } catch { Say "$name COPY FAILED $_"; $failed += $name; Record-Block $name 'failed' "COPY FAILED $_" }
    }
    Read-Blocks
  }
}

# A copied FC or FB without its declaration (an upload's) that the SCL calls or declares as a
# multi-instance: compiled from the source STEP 7 generates for it, which declares it, before the
# sources naming it; the original goes back in at the end, as some generated sources compile to
# other code (an upload gate round: 12 of 27).
$genDir = Join-Path $Build 'generated'
New-Item -ItemType Directory -Force $genDir | Out-Null
$generated = @($libReplaced)
# A know-how protected block's generated source has neither its code nor its static variables
# (renprobe: TSEND, LEN, F-blocks): the build's declarations go in, the code stays empty; only
# the interface matters to the sources naming the block, and its original goes back at the end.
function Declare($path, $decl) {
  if (-not (Test-Path $decl)) { return "know-how protected and the build has no declarations for it: kept as it is" }
  $enc = [Text.Encoding]::Default
  $t = [IO.File]::ReadAllText($path, $enc) -split "\r?\n"
  $begin = [Array]::IndexOf(@($t | % { $_.Trim() }), 'BEGIN')
  if ($begin -lt 1) { return "know-how protected, and its generated source has no BEGIN: kept as it is" }
  $first = $begin; for ($i = 0; $i -lt $begin; $i++) { if ($t[$i] -match '^\s*VAR') { $first = $i; break } }
  # KNOW_HOW_PROTECT and STANDARD in the header, or BEGIN right before END_FUNCTION, make the
  # source compile to no block (oracle awlp1, LEN's generated source)
  $head = @($t[0..($first - 1)] | ? { $_.Trim() -notin @('KNOW_HOW_PROTECT', 'STANDARD') })
  $end = @($t[($begin + 1)..($t.Count - 1)] | ? { $_.Trim() -match '^END_' } | Select-Object -First 1)
  $text = ($head + @([IO.File]::ReadAllLines($decl, $enc)) + @('BEGIN', 'NETWORK', 'TITLE =', '') + $end) -join "`r`n"
  [IO.File]::WriteAllText($path, $text + "`r`n", $enc)
  return ''
}
# STEP 7 generates no source for an uploaded block without its interface text (testproj/mega: FC64,
# FB105, E_FAIL each time): its declarations as the build decoded them with an empty body, enough
# for the sources calling it; the original goes back at the end like every generated block's.
function Declared-Only($name, $path, $why) {
  $decl = Join-Path $Build "decl\$name.txt"
  if (-not (Test-Path $decl)) { return "$why, and the build has no declarations for it" }
  $enc = [Text.Encoding]::Default
  $ret = Join-Path $Build "decl\$name.ret"
  $n = $name -replace '^\D+', ''
  $head, $end = if ($name -like 'FB*') { "FUNCTION_BLOCK FB $n", 'END_FUNCTION_BLOCK' }
    else { "FUNCTION FC $n : $(if (Test-Path $ret) { ([IO.File]::ReadAllText($ret)).Trim() } else { 'VOID' })", 'END_FUNCTION' }
  # BEGIN right before END_FUNCTION compiles to no block (oracle awlp1): one empty network
  $text = (@($head, 'TITLE =', 'VERSION : 0.1', '') + @([IO.File]::ReadAllLines($decl, $enc)) +
    @('BEGIN', 'NETWORK', 'TITLE =', '', $end)) -join "`r`n"
  [IO.File]::WriteAllText($path, $text + "`r`n", $enc)
  Say "$name generated: $why; written from the build's declarations, the body empty"
  return ''
}
# Every source generated before any compiles: a block compiled again has a newer interface, and
# the source STEP 7 generates for a block holding it as a multi-instance then calls it by UC with
# members it does not have (import of a rebuilt upload: #STAT8.IN10 in place of #STAT8.IN1).
function Write-Generated($name) {
  $x = $blkMap[$name]
  if (-not $x) { return "not in the project" }
  $path = Join-Path $genDir "$name.awl"
  Remove-Item $path -ErrorAction SilentlyContinue
  # E_FAIL now and then from an editor left open: once more, the editors closed
  for ($try = 0; $try -lt 2; $try++) {
    try { $x.GenerateSource($path, 0) | Out-Null; $why = ''; break } catch { $why = "no source generated: $_" }
    Stop-Editors $true; Start-Sleep -Seconds 2
  }
  if ($why -or -not (Test-Path $path)) { return Declared-Only $name $path "$(if ($why) { $why } else { 'no source generated' })" }
  $decl = Join-Path $Build "decl\$name.txt"
  if ($x.KnowHowProtection) { return Declare $path $decl }
  # STEP 7's generated source of an uploaded block carries no initial values (megaimp9: FB301's
  # 108 bytes), and a block holding it as a multi-instance compiles without them: the build's
  # declarations, which write the values the record holds, take the generated source's place.
  if ((Test-Path $decl) -and (Select-String -Path $decl -Pattern ':=' -Quiet)) {
    Say "$name generated: its record holds initial values, which STEP 7's source lacks; the build's declarations used"
    return Declare $path $decl
  }
  # An upload's IEC stub (FC6 DT_DATE): STEP 7 declares it positionally (IN0), the lifted SCL
  # calls it by the library's names (IN), which the build's declarations carry (megaimp13: FC73,
  # FC254 and four more "Invalid input, in/out, or output parameter")
  if ((Test-Path $decl) -and (Test-Path (Join-Path $Build "decl\$name.lib"))) {
    Say "$name generated: an IEC function the SCL calls by the library's names; the build's declarations used"
    return Declare $path $decl
  }
  return ''
}
$unwritten = @{}
foreach ($o in @($order | ? { $_[1] -eq 'generate' -or $_[1] -eq 'generate-other' })) {
  $why = Write-Generated $o[0]
  if ($why) { $unwritten[$o[0]] = $why }
}
Stop-Editors $false

$sclwins = Join-Path $PSScriptRoot 'sclwins.ps1'
# The SCL compiler keeps each source it compiled open; past a hundred or so it writes no block
# (oracle lift gate rounds on real projects): started fresh every 40 compiles.
function Count-Compile { $script:compiled++; if ($script:compiled % 40 -eq 0) { Stop-Editors $true; Start-Sleep -Seconds 2 } }
# E_FAIL now and then from a compiler kept open on a source it compiles fresh (liftgate14)
function Compile-Source($source) {
  $st = $null
  for ($try = 0; $try -lt 3; $try++) {
    try { $source.Compile() | Out-Null; $st = 'ok'; break } catch { $st = "$_" }
    if ($st -notmatch 'E_FAIL') { break }
    Stop-Editors $true; Start-Sleep -Seconds 2
  }
  Stop-Editors $false
  Read-Blocks
  $st
}
# The block's own source in the Sources folder, named after its file; a name STEP 7 finds too long
# (import of a rebuilt upload: 34 characters and more refused, 17 taken) falls back to the block's own.
function Add-Own($o) {
  $name = $o[0]; $path = Join-Path $Build $o[1]; $why = ''
  $bases = if ($o[2] -eq 'generate') { @("gen_$name") } else { @([IO.Path]::GetFileNameWithoutExtension($o[1]), $name) }
  foreach ($base in $bases) {
    # two values out, taken apart by `$source, $why = Add-Own`: a pair wrapped as one value
    # (, @(...)) went whole into $source, and Compile() on it ran on the '' too
    try { $x = Add-Source $base $path; return $x, '' } catch { $why = "$_" }
  }
  $null, $why
}
function Compiled($o) {
  if ($o[2] -eq 'generate') { $script:generated += $o[0]; Say "$($o[0]) generated: ok"; Record-Block $o[0] 'kept' 'generated: ok'; return }
  $script:done++; Say "$($o[0]) ok ($($o[1]))"; Record-Block $o[0] 'compiled' $o[1]
  if ($o[2] -eq 'original') { $script:generated += $o[0] }
}
function Compile-One($o) {
  $name = $o[0]; $file = $o[1]
  Count-Compile
  $source, $why = Add-Own $o
  if (-not $source) { Say "$name NOT ADDED ($file): $why; the block stays as it was"; $script:failed += $name; Record-Block $name 'failed' "NOT ADDED ($file): $why"; return }
  # removed only now, with its source in place: compiling over a block, the SCL compiler asks
  # in a dialog whether to overwrite it
  Remove-Block $name
  $st = Compile-Source $source
  # an open compiler can answer ok and write nothing (liftgate16b): once more, started fresh
  if ($st -eq 'ok' -and -not (Has $name)) {
    Stop-Editors $true; Start-Sleep -Seconds 2
    try { $source.Compile() | Out-Null } catch { $st = "$_" }
    Stop-Editors $false
    Read-Blocks
  }
  # a source still writing no block names its cause in the SCL compiler's error list, read from
  # its windows (sclwins.ps1 beside this script)
  $firstErr = ''
  if (-not (Has $name) -and $file -like '*.scl' -and (Test-Path $sclwins)) {
    try {
      # the first 8 taken by index: Select-Object -First stops the pipeline, which the transcript
      # logs as TerminatingError "The pipeline has been stopped." (pair 3 merge, harmless)
      $errs = @(@(& $sclwins) | % { [regex]::Matches($_, '([EW]: (L \d+ C \d+: )?[^.]*|Result: [^.]*)') | % { $_.Value } } |
        Select-Object -Unique)
      if ($errs.Count -gt 8) { $errs = $errs[0..7] }
      foreach ($e in $errs) {
        if (-not $firstErr) { $firstErr = $e }
        Say "  $name error: $e"
      }
    } catch { Say "  $name errors unread: $_" }
  }
  if (Has $name) { Compiled $o }
  elseif ($o[2] -eq 'generate') {
    # A generated source that compiles with every block there to no block (a real upload's FC
    # calls SFB 13 with DBs the upload holds as global DBs): its declarations with an empty body
    # give the sources calling it its interface; its original goes back at the end.
    $stub = "generated\$name.stub.awl"
    if ($file -ne $stub -and -not (Declared-Only $name (Join-Path $Build $stub) 'the generated source wrote no block')) {
      Compile-One @($name, $stub, 'generate'); return
    }
    Say "$name generated: the generated source wrote no block$(Restore $name $otherSet.ContainsKey($name))"
    Record-Block $name 'kept' 'generated: wrote no block'
  }
  else {
    $script:failed += $name
    $failNote = if ($firstErr) { $firstErr } elseif ($st -ne 'ok') { $st } else { 'no block written' }
    Record-Block $name 'failed' $failNote
    Say "$name FAILED ($file): $(if ($st -ne 'ok') { $st } else { 'no block written; open the source in SIMATIC Manager and compile it to see the errors' })$(Restore $name ([bool]$Other))"
  }
}
# Consecutive sources of one kind compile as one source, as the oracle's do: one Compile() a source
# took 18 s in a project of 500 blocks (import of testproj/mega), in a batch about 6 s.
# Each source keeps its option line right before its block. The batch's source stays in the
# Sources folder; a batch that wrote some of its blocks is put back without the others, which
# compile again as a batch of their own; one that wrote none (an STL source with an error writes
# no block at all, testproj/mega) is split in halves; a single source compiles alone, which names
# its errors. A batch stays under -BatchBytes, and its sources with Scl_CreateDebugInfo under 60 KB
# together: such a source holds at most 64 KB of debug info (mkpack.py); the others, STL ones and
# SCL without it, make none.
$batchDir = Join-Path $Build 'batch'
$batchNo = 0
function Write-Batch($items) {
  $script:batchNo++
  New-Item -ItemType Directory -Force $batchDir | Out-Null
  $file = Join-Path $batchDir ('batch{0:d3}{1}' -f $script:batchNo, [IO.Path]::GetExtension($items[0][1]))
  $crlf = [byte[]](13, 10)
  $bytes = New-Object Collections.Generic.List[byte]
  foreach ($o in $items) { $bytes.AddRange([IO.File]::ReadAllBytes((Join-Path $Build $o[1]))); $bytes.AddRange($crlf) }
  [IO.File]::WriteAllBytes($file, $bytes.ToArray())
  $file
}
function Drop-Source($base) { try { $srcMap[$base].Remove() | Out-Null; $srcMap.Remove($base) } catch { } }
function Compile-Batch($items) {
  if ($items.Count -eq 1) { Compile-One $items[0]; return }
  $file = Write-Batch $items
  $base = [IO.Path]::GetFileNameWithoutExtension($file)
  Count-Compile
  try { $source = Add-Source $base $file } catch { Say "batch $base not added: $_; its sources compile alone"; foreach ($o in $items) { Compile-One $o }; return }
  foreach ($o in $items) { Remove-Block $o[0] }
  $st = Compile-Source $source
  $written = @($items | ? { Has $_[0] })
  $left = @($items | ? { -not (Has $_[0]) })
  Say "batch $base of $($items.Count): $st, not written $($left.Count)"
  if ($left.Count) {
    Drop-Source $base
    if ($written.Count) {
      # the source as it compiled, without the blocks it did not write
      $part = Write-Batch $written
      try { Add-Source ([IO.Path]::GetFileNameWithoutExtension($part)) $part | Out-Null } catch { Say "  batch of the written blocks not added: $_" }
    }
  }
  foreach ($o in $written) {
    if ($SourcePerBlock) {
      $own, $why = Add-Own $o
      if (-not $own) { Say "  $($o[0]): its own source not added ($why)" }
    }
    Compiled $o
  }
  if (-not $left.Count) { return }
  if ($written.Count -or $left.Count -eq 1) { Compile-Batch $left; return }
  $half = [int][Math]::Ceiling($left.Count / 2)
  Compile-Batch @($left[0..($half - 1)])
  Compile-Batch @($left[$half..($left.Count - 1)])
}
# An instance DB a generated source calls through that the program lacks (an upload holds only
# what was downloaded: a real upload's FC calls SFB 12 with 20 such DBs) makes its CALL fail and
# the source compile to no block: an empty instance of that FB or SFB is compiled first, all in
# one source, as each compile starts the STL editor again, and then each one the source did
# not write alone, as one error writes no block of a source; the upload holds none of them, and
# they go at the end with their sources. With the build's symbols imported the generated source
# names such a DB by its symbol (CALL "BSEND" , "DB_INST_SFB12_PLC1"): Symbols.sdf gives its number.
$dbOfSymbol = @{}
if (Test-Path $sdf) {
  foreach ($line in [IO.File]::ReadAllLines($sdf, [Text.Encoding]::Default)) {
    if ($line -match '^"([^"]*)","DB\s+(\d+)\s*"') { $dbOfSymbol[$Matches[1].Trim()] = $Matches[2] }
  }
}
$instStubs = @(); $instText = @{}
foreach ($o in @($order | ? { ($_[1] -eq 'generate' -or $_[1] -eq 'generate-other') -and -not $unwritten.ContainsKey($_[0]) })) {
  $path = Join-Path $genDir "$($o[0]).awl"
  if (-not (Test-Path $path)) { continue }
  $text = [IO.File]::ReadAllText($path, [Text.Encoding]::Default)
  foreach ($m in [regex]::Matches($text, '\bCALL\s+("[^"\r\n]+"|S?FB\s*\d+)\s*,\s*(?:DB\s*(\d+)|"([^"\r\n]+)")')) {
    $number = if ($m.Groups[2].Success) { $m.Groups[2].Value } else { $dbOfSymbol[$m.Groups[3].Value] }
    if (-not $number) { continue }
    $db = "DB$number"
    if ((Has $db) -or $blocks -contains $db -or $instStubs -contains $db) { continue }
    $instText[$db] = @("DATA_BLOCK DB $number", 'VERSION : 0.1', '', " $($m.Groups[1].Value)", 'BEGIN', 'END_DATA_BLOCK', '')
    $instStubs += $db
  }
}
$instSources = @()
function Compile-Instances($base, $dbs) {
  $path = Join-Path $genDir "$base.awl"
  $text = @($dbs | % { $instText[$_] })
  [IO.File]::WriteAllText($path, ($text -join "`r`n") + "`r`n", [Text.Encoding]::Default)
  $script:instSources += $base
  try { Compile-Source (Add-Source $base $path) } catch { "$_" }
}
if ($instStubs.Count) {
  $st = Compile-Instances 'gen_instances' $instStubs
  foreach ($db in @($instStubs | ? { -not (Has $_) })) { $null = Compile-Instances "gen_inst_$db" @($db) }
  $lack = @($instStubs | ? { -not (Has $_) })
  Say "empty instances for the generated sources ($st): $($instStubs -join ' ')$(if ($lack.Count) { "; not written: $($lack -join ' ')" })"
}
$pending = @(); $pendingBytes = 0; $pendingDebug = 0
function Flush {
  if ($script:pending.Count) { Compile-Batch $script:pending }
  $script:pending = @(); $script:pendingBytes = 0; $script:pendingDebug = 0
}
# an SCL source's option line is its first: without one the editor's settings may create debug info
function Debug-Bytes($path, $size) {
  if ([IO.Path]::GetExtension($path) -ne '.scl') { return 0 }
  $head = Get-Content -Path $path -TotalCount 1
  if ($head -match "Scl_CreateDebugInfo\s*:=\s*'n'") { 0 } else { $size }
}
foreach ($o in $order) {
  $name = $o[0]; $file = $o[1]
  if ($file -eq 'copy' -or $file -eq 'library' -or $file -eq 'copy-other') {
    $kept++
    if (-not $blockMap.Contains($name)) { Record-Block $name 'kept' $file }
    continue
  }
  # patch.txt: compiled by the import it patches, a copy now: the original again
  # removed after every compile, below
  if ($file -eq 'drop') { continue }
  if ($file -eq 'restore') { $kept++; Remove-Block $name; Say "$name restored$(Restore $name)"; Record-Block $name 'put-back' 'restored'; continue }
  # a generated source compiles like the build's own, its block marked to be put back at the end
  if ($file -eq 'generate' -or $file -eq 'generate-other') {
    $kept++
    if ($unwritten.ContainsKey($name)) { Say "$name generated: $($unwritten[$name])"; Record-Block $name 'kept' "generated: $($unwritten[$name])"; continue }
    if (-not (Has $name)) { Say "$name generated: not in the project"; Record-Block $name 'kept' 'generated: not in the project'; continue }
    $o = @($name, "generated\$name.awl", 'generate'); $file = $o[1]
  }
  $path = Join-Path $Build $file
  if (-not (Test-Path $path)) { Say "$name MISSING SOURCE $file"; $failed += $name; Record-Block $name 'failed' "MISSING SOURCE $file"; continue }
  $size = (Get-Item $path).Length; $debug = Debug-Bytes $path $size
  # another kind, too large, or the same block twice (an FB's declarations first, a DB ahead): a new batch
  if ($pending.Count -and ([IO.Path]::GetExtension($pending[0][1]) -ne [IO.Path]::GetExtension($file) -or
      $pendingBytes + $size -gt $BatchBytes -or $pendingDebug + $debug -gt 60KB -or
      @($pending | ? { $_[0] -eq $name }).Count)) { Flush }
  $pending += , $o; $pendingBytes += $size; $pendingDebug += $debug
}
Flush
Stop-Editors $true
# the uploaded code back: the sources naming them are compiled
# a generate-other block's from -Other, the block the merged build takes
foreach ($name in $generated) {
  $fromOther = $otherSet.ContainsKey($name)
  $whence = if ($fromOther) { ' (from the other project)' } else { '' }
  if (-not $fromOther -and -not $origBlk) { Say "$name stays as compiled from its generated source (no -Original to put back)"; Record-Block $name 'kept' 'stays as compiled from generated source'; continue }
  $x = if ($fromOther) { $otherMap[$name] } else { $origMap[$name] }
  if (-not $x) {
    $as = if ($libReplaced -contains $name) { 'copied from the Standard Library' } else { 'generated' }
    Say "$name not in the original: stays as $as"; Record-Block $name 'kept' "stays as $as"; continue
  }
  Remove-Block $name
  try { $x.Copy($blk) | Out-Null; Say "$name original put back$whence"; Record-Block $name 'put-back' "original put back$whence" } catch { Say "$name PUT BACK FAILED $_"; $failed += $name; Record-Block $name 'failed' "PUT BACK FAILED $_" }
}
# A merged build's dropped blocks, after every compile and put-back: no source compiled names
# them (merge build's dependency audit refuses a kept block naming a dropped one).
$toDrop = @($order | ? { $_[1] -eq 'drop' } | % { $_[0] })
if ($toDrop.Count) { Read-Blocks }
foreach ($name in $toDrop) {
  if (-not (Has $name)) { Say "$name dropped: not in the project"; Record-Block $name 'dropped' 'not in the project'; continue }
  try { Remove-Block $name; $dropped++; Say "$name dropped"; Record-Block $name 'dropped' 'removed from the project' }
  catch { Say "$name DROP FAILED $_"; $failed += $name; Record-Block $name 'failed' "DROP FAILED $_" }
}
foreach ($db in $instStubs) { if (Has $db) { Remove-Block $db; Say "$db (an empty instance) removed" } }
foreach ($base in $instSources) { Drop-Source $base }
Say "compiled $done, failed $($failed.Count), kept $kept$(if ($toDrop.Count) { ", dropped $dropped" })"
Write-Summary
# the end of the transcript, said by the script itself: `Stop-Transcript` writes a footer in the
# console's language, and the host waits for this line (old copies say only the footer)
Write-Host 'sclb-import-done'
if ($failed.Count) { Say "failed: $($failed -join ' ')"; exit 1 }
exit 0
