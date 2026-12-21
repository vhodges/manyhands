# TEMPORARY (Wave 08 Cycle 06, design Part A): measures the speed candidates on
# a GitHub runner. Build's `trial` input runs it in place of nextest, and
# uploads `trial-out/` as `trial-<target>`. A later task deletes this file.
#
# It continues past a failing build or variant, records the failure in
# `trial-out/trial.json`, and exits non-zero at the end if anything failed.
# Run it from the repository's root. PowerShell 7 on every platform.
param(
    [Parameter(Mandatory = $true)][string]$Target
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Continue'

# The six entry-limit tests, as .config/nextest.toml's Windows override
# ("The entry-limit tests on Windows") names them. Keep the two in step.
$EntryLimitFilter = @'
binary_id(manyhands) & (
    test(=repository::discovery::tests::reports_worktree_base_entry_overflow_without_descending_into_candidates)
    | test(=repository::discovery::tests::reports_ticket_directory_entry_limit_overflow)
    | test(=repository::discovery::tests::reports_comment_directory_entry_limit_overflow))
  | binary_id(manyhands::local_authoring) & (
    test(=context_rejects_ticket_directories_exceeding_the_traversal_entry_limit_without_mutation)
    | test(=context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation))
  | binary_id(manyhands::read_items) & test(=a_refresh_that_stops_at_its_entry_limit_leaves_the_lists_incomplete)
'@
$SubsetFilter = "not ($($EntryLimitFilter -replace '\s+', ' '))"
$EntryLimitTest = 'binary_id(=manyhands::local_authoring) & test(=context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation)'

$Workspace = (Get-Location).Path
$OutDir = Join-Path $Workspace 'trial-out'
$JunitPath = Join-Path $Workspace 'target/nextest/regression/junit.xml'
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$script:Failed = $false
$script:Failures = New-Object System.Collections.Generic.List[string]
$Trial = [ordered]@{
    target     = $Target
    image      = [ordered]@{ ImageOS = $env:ImageOS; ImageVersion = $env:ImageVersion }
    free_bytes = [ordered]@{ before = $null; after_builds = @() }
    builds     = @()
    variants   = @()
    failures   = @()
}

function Save-Trial {
    $Trial.failures = @($script:Failures)
    $Trial | ConvertTo-Json -Depth 10 | Set-Content -Path (Join-Path $OutDir 'trial.json') -Encoding utf8
}

function Add-Failure([string]$What) {
    $script:Failed = $true
    $script:Failures.Add($What)
    Write-Host "FAILED: $What"
}

function Get-FreeBytes {
    try {
        if ($IsWindows) {
            $root = [System.IO.Path]::GetPathRoot($Workspace)
            return [int64][System.IO.DriveInfo]::new($root).AvailableFreeSpace
        }
        $fields = (& df -Pk $Workspace | Select-Object -Last 1) -split '\s+'
        return [int64]$fields[3] * 1024
    } catch {
        return $null
    }
}

function Get-DirectorySize([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $sum = (Get-ChildItem -LiteralPath $Path -Recurse -Force -File -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    return [int64]$sum
}

# Sets an environment variable, or removes it when $Value is $null.
# [Environment]::SetEnvironmentVariable($name, $null) would set it to an empty
# string in PowerShell (a $null argument becomes ""), and a child that sees an
# empty CARGO_TARGET_DIR or CARGO_PROFILE_DEV_DEBUG fails at start.
function Set-EnvironmentValue([string]$Name, $Value) {
    if ($null -eq $Value) {
        Remove-Item -LiteralPath "Env:$Name" -ErrorAction SilentlyContinue
    } else {
        [Environment]::SetEnvironmentVariable($Name, [string]$Value)
    }
}

# Runs a program with extra environment variables (restored afterwards),
# printing its arguments and exit code. -Capture returns its output too.
function Invoke-Logged {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [string[]]$ArgumentList = @(),
        [System.Collections.IDictionary]$Environment = @{},
        [switch]$Capture
    )
    $saved = @{}
    $assignments = ($Environment.Keys | ForEach-Object { "$_=$($Environment[$_])" }) -join ' '
    Write-Host "+ $assignments $Exe $($ArgumentList -join ' ')"
    $output = ''
    $code = -1
    try {
        # Remember each variable as it was (absent, or its exact value), then
        # set it for this child alone.
        foreach ($name in @($Environment.Keys)) {
            $present = Test-Path -LiteralPath "Env:$name"
            $saved[$name] = [pscustomobject]@{
                Present = $present
                Value   = if ($present) { [Environment]::GetEnvironmentVariable($name) } else { $null }
            }
            Set-EnvironmentValue $name $Environment[$name]
        }
        $global:LASTEXITCODE = 0
        if ($Capture) {
            $output = (& $Exe @ArgumentList 2>&1 | Out-String)
            Write-Host $output
        } else {
            & $Exe @ArgumentList | Out-Host
        }
        $code = $global:LASTEXITCODE
    } catch {
        $output = "$output$_"
        Write-Host "error running ${Exe}: $_"
    } finally {
        foreach ($name in @($saved.Keys)) {
            Set-EnvironmentValue $name $(if ($saved[$name].Present) { $saved[$name].Value } else { $null })
        }
    }
    Write-Host "exit code: $code"
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

function Get-JunitWallSeconds([string]$Path) {
    try {
        if (-not (Test-Path -LiteralPath $Path)) { return $null }
        [xml]$document = Get-Content -LiteralPath $Path -Raw
        return [double]$document.testsuites.time
    } catch {
        return $null
    }
}

# 1. The runner.
Write-Host "== 1. The runner"
$Trial.free_bytes.before = Get-FreeBytes
$Trial['workspace'] = $Workspace
$Trial['os'] = [System.Runtime.InteropServices.RuntimeInformation]::OSDescription
if ($IsWindows) {
    $defender = [ordered]@{ realtime = $null; exclusions = $null; error = $null }
    try {
        $defender.realtime = (Get-MpComputerStatus).RealTimeProtectionEnabled
        $defender.exclusions = @((Get-MpPreference).ExclusionPath | Where-Object { $_ })
    } catch {
        $defender.error = "$_"
    }
    $Trial['defender'] = $defender
    $Trial['temp_at_start'] = [ordered]@{ TMP = $env:TMP; TEMP = $env:TEMP; RUNNER_TEMP = $env:RUNNER_TEMP }
}

function Get-EightDotThreeQueries {
    $queries = [ordered]@{}
    foreach ($scope in @(@('system', @()), @('C', @('C:')), @('D', @('D:')))) {
        $result = Invoke-Logged -Exe 'fsutil' -ArgumentList (@('8dot3name', 'query') + $scope[1]) -Capture
        $queries[$scope[0]] = [ordered]@{ output = $result.Output; exit_code = $result.ExitCode }
    }
    return $queries
}

if ($IsWindows) {
    $Trial['eight_dot_three'] = [ordered]@{ before = Get-EightDotThreeQueries }
}
Save-Trial

# 2. cargo fetch.
Write-Host "== 2. cargo fetch"
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$fetch = Invoke-Logged -Exe 'cargo' -ArgumentList @('fetch', '--locked')
$clock.Stop()
$Trial['fetch'] = [ordered]@{ seconds = $clock.Elapsed.TotalSeconds; exit_code = $fetch.ExitCode }
if ($fetch.ExitCode -ne 0) { Add-Failure 'cargo fetch' }
Save-Trial

$CommonArguments = @('nextest', 'run', '--profile', 'regression', '--all-features', '--locked', '--target', $Target)

# 3. The builds. Candidates go into target-trial and are deleted after; A,
# today's settings, goes into target, where the later steps run from.
Write-Host "== 3. The builds"
$linkerName = "CARGO_TARGET_$($Target.ToUpperInvariant().Replace('-', '_'))_LINKER"
$builds = @()
if ($IsWindows) {
    $builds += @{ Name = 'B'; Dir = 'target-trial'; Settings = [ordered]@{ CARGO_PROFILE_DEV_DEBUG = 'line-tables-only'; $linkerName = 'rust-lld' } }
    $builds += @{ Name = "B'"; Dir = 'target-trial'; Settings = [ordered]@{ CARGO_PROFILE_DEV_DEBUG = 'line-tables-only' } }
} else {
    $builds += @{ Name = 'B'; Dir = 'target-trial'; Settings = [ordered]@{ CARGO_PROFILE_DEV_DEBUG = 'line-tables-only' } }
}
$builds += @{ Name = 'A'; Dir = 'target'; Settings = [ordered]@{} }

# rust-lld ships with the toolchain but is not on PATH; give the child the
# directory that holds it so `linker=rust-lld` can find it (recorded below).
$lldDirectory = $null
if ($IsWindows) {
    try {
        $sysroot = (& rustc --print sysroot).Trim()
        $candidate = Join-Path $sysroot "lib/rustlib/$Target/bin"
        if (Get-ChildItem -Path $candidate -Filter 'rust-lld*' -ErrorAction SilentlyContinue) { $lldDirectory = $candidate }
    } catch {
        Write-Host "could not locate rust-lld: $_"
    }
}
$Trial['rust_lld_directory'] = $lldDirectory

foreach ($build in $builds) {
    Write-Host "-- build $($build.Name) into $($build.Dir)"
    $environment = [ordered]@{ CARGO_TARGET_DIR = $build.Dir }
    foreach ($name in $build.Settings.Keys) { $environment[$name] = $build.Settings[$name] }
    if ($build.Settings.Contains($linkerName) -and $lldDirectory) {
        $environment['PATH'] = "$lldDirectory$([System.IO.Path]::PathSeparator)$env:PATH"
    }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $result = Invoke-Logged -Exe 'cargo' -ArgumentList ($CommonArguments + '--no-run') -Environment $environment
    $clock.Stop()
    $size = Get-DirectorySize (Join-Path $Workspace $build.Dir)
    $free = Get-FreeBytes
    $settings = ($build.Settings.Keys | ForEach-Object { "$_=$($build.Settings[$_])" }) -join ' '
    $entry = [ordered]@{
        name             = $build.Name
        settings         = $settings
        seconds          = $clock.Elapsed.TotalSeconds
        exit_code        = $result.ExitCode
        size_bytes       = $size
        free_bytes_after = $free
        deleted          = $null
    }
    $Trial.builds += $entry
    $Trial.free_bytes.after_builds += [ordered]@{ name = $build.Name; free_bytes = $free }
    if ($result.ExitCode -ne 0) { Add-Failure "build $($build.Name)" }
    if ($build.Dir -eq 'target-trial') {
        # A surviving directory would let the next candidate reuse its rlibs.
        $trialDir = Join-Path $Workspace 'target-trial'
        Remove-Item -LiteralPath $trialDir -Recurse -Force -ErrorAction SilentlyContinue
        $entry['deleted'] = -not (Test-Path -LiteralPath $trialDir)
        if (-not $entry['deleted']) { Add-Failure "delete target-trial after $($build.Name)" }
    }
    Save-Trial
}

# One nextest run from build A, with its JUnit file copied to trial-out.
function Invoke-Nextest {
    param(
        [string]$Name,
        [string[]]$ExtraArguments,
        [hashtable]$Environment = @{}
    )
    Remove-Item -LiteralPath $JunitPath -Force -ErrorAction SilentlyContinue
    $arguments = $CommonArguments + $ExtraArguments
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $result = Invoke-Logged -Exe 'cargo' -ArgumentList $arguments -Environment $Environment
    $clock.Stop()
    $junit = $null
    if (Test-Path -LiteralPath $JunitPath) {
        $junit = "$Name.xml"
        Copy-Item -LiteralPath $JunitPath -Destination (Join-Path $OutDir $junit) -Force
    }
    return [pscustomobject]@{
        ExitCode = $result.ExitCode
        Seconds  = $clock.Elapsed.TotalSeconds
        Wall     = Get-JunitWallSeconds $JunitPath
        Junit    = $junit
        Arguments = $arguments
    }
}

# 4 and 5. Windows' entry-limit test, without and then with a short name.
$shortTemp = $null
if ($IsWindows) {
    Write-Host "== 4. The entry-limit test without a short name"
    $Trial['entry_limit'] = @()
    $plain = Join-Path $env:RUNNER_TEMP 'manyhands-plain'
    New-Item -ItemType Directory -Force -Path $plain | Out-Null
    $entryArguments = @('--no-fail-fast', '--ignore-default-filter', '-E', $EntryLimitTest)
    $run = Invoke-Nextest -Name 'E0' -ExtraArguments $entryArguments -Environment @{ TMP = $plain; TEMP = $plain }
    $Trial.entry_limit += [ordered]@{ name = 'E0'; temp = $plain; seconds = $run.Seconds; exit_code = $run.ExitCode; wall_seconds = $run.Wall; junit = $run.Junit }
    if ($run.ExitCode -ne 0) { Add-Failure 'entry-limit test E0' }
    Save-Trial

    Write-Host "== 5. Windows' 8.3 names"
    $eight = $Trial['eight_dot_three']
    $eight['sets'] = @()
    $systemOutput = $eight.before.system.output
    $systemValue = $null
    if ($systemOutput -match '(?i)\bis:?\s*(\d)\b') { $systemValue = [int]$Matches[1] }
    $eight['system_value_before'] = $systemValue
    if ($systemValue -ne 0 -and $systemValue -ne 2) {
        $set = Invoke-Logged -Exe 'fsutil' -ArgumentList @('8dot3name', 'set', '2') -Capture
        $eight.sets += [ordered]@{ command = 'fsutil 8dot3name set 2'; output = $set.Output; exit_code = $set.ExitCode }
        if ($set.ExitCode -ne 0) { Add-Failure 'fsutil 8dot3name set 2' }
    }
    $set = Invoke-Logged -Exe 'fsutil' -ArgumentList @('8dot3name', 'set', 'D:', '0') -Capture
    $eight.sets += [ordered]@{ command = 'fsutil 8dot3name set D: 0'; output = $set.Output; exit_code = $set.ExitCode }
    if ($set.ExitCode -ne 0) { Add-Failure 'fsutil 8dot3name set D: 0' }
    $eight['after'] = Get-EightDotThreeQueries

    $long = Join-Path $env:RUNNER_TEMP 'manyhands-temporary'
    New-Item -ItemType Directory -Force -Path $long | Out-Null
    $short = $null
    try {
        $short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($long).ShortPath
    } catch {
        Write-Host "no short spelling: $_"
    }
    $eight['temp_drive'] = [System.IO.Path]::GetPathRoot($long)
    $eight['long'] = $long
    $eight['short'] = $short
    $eight['short_differs'] = [bool]($short -and $short -ne $long)
    $shortTemp = if ($short) { $short } else { $long }
    Save-Trial

    $run = Invoke-Nextest -Name 'E1' -ExtraArguments $entryArguments -Environment @{ TMP = $shortTemp; TEMP = $shortTemp }
    $Trial.entry_limit += [ordered]@{ name = 'E1'; temp = $shortTemp; seconds = $run.Seconds; exit_code = $run.ExitCode; wall_seconds = $run.Wall; junit = $run.Junit }
    if ($run.ExitCode -ne 0) { Add-Failure 'entry-limit test E1' }
    Save-Trial
}

# 6. The subset runs, from build A. Every variant leaves out the six
# entry-limit tests, and takes one slice of the run.
Write-Host "== 6. The subset runs"
if ($IsWindows) {
    $slice = 'slice:1/10'
    $variants = @(
        @{ Name = 'W0'; Threads = 4; Temp = $null },
        @{ Name = 'W1'; Threads = 4; Temp = $shortTemp },
        @{ Name = 'W2'; Threads = 8; Temp = $shortTemp },
        @{ Name = 'W3'; Threads = 8; Temp = $null },
        @{ Name = 'W4'; Threads = 4; Temp = $null }
    )
} elseif ($IsMacOS) {
    $slice = 'slice:1/5'
    $variants = @(
        @{ Name = 'M0'; Threads = 3; Temp = $null },
        @{ Name = 'M1'; Threads = 6; Temp = $null },
        @{ Name = 'M2'; Threads = 3; Temp = $null }
    )
} else {
    $slice = 'slice:1/5'
    $variants = @(
        @{ Name = 'L0'; Threads = 4; Temp = $null },
        @{ Name = 'L1'; Threads = 8; Temp = $null },
        @{ Name = 'L2'; Threads = 4; Temp = $null }
    )
}
foreach ($variant in $variants) {
    Write-Host "-- variant $($variant.Name)"
    $environment = @{}
    if ($variant.Temp) { $environment = @{ TMP = $variant.Temp; TEMP = $variant.Temp } }
    $tempVariable = if ($IsWindows) { 'TMP' } else { 'TMPDIR' }
    $tempShown = if ($variant.Temp) { $variant.Temp } else { [Environment]::GetEnvironmentVariable($tempVariable) }
    $extra = @('--no-fail-fast', '--test-threads', [string]$variant.Threads, '--partition', $slice, '-E', $SubsetFilter)
    $run = Invoke-Nextest -Name $variant.Name -ExtraArguments $extra -Environment $environment
    $Trial.variants += [ordered]@{
        name           = $variant.Name
        temp           = $tempShown
        temp_variable  = $tempVariable
        threads        = $variant.Threads
        arguments      = $run.Arguments
        exit_code      = $run.ExitCode
        wall_seconds   = $run.Wall
        stopwatch_seconds = $run.Seconds
        junit          = $run.Junit
    }
    if ($run.ExitCode -ne 0) { Add-Failure "variant $($variant.Name)" }
    Save-Trial
}

# 7. trial.json.
Write-Host "== 7. trial.json"
Save-Trial
Write-Host (Get-Content -LiteralPath (Join-Path $OutDir 'trial.json') -Raw)
if ($script:Failed) {
    Write-Host "Failures: $($script:Failures -join '; ')"
    exit 1
}
exit 0
