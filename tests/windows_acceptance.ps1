# Run with PowerShell 7 in a graphical Windows x64 session.
param(
    [Parameter(Mandatory)][string]$Output,
    [switch]$Performance
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Windows is required' }
Push-Location (Split-Path $PSScriptRoot)
try {
    $out = (New-Item -ItemType Directory -Path $Output).FullName
    $env:PYTHONUTF8 = '1'
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    function Run([string]$Name, [scriptblock]$Test) {
        Write-Host "Running $Name"
        & $Test *> "$out\$Name.log"
        $code = $LASTEXITCODE
        Get-Content "$out\$Name.log" -Tail 8
        if ($code) { throw "$Name failed with exit code $code. See $out\$Name.log" }
    }
    $target = (cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json).target_directory
    if ($LASTEXITCODE) { throw 'Cargo metadata failed' }
    Run format { cargo fmt --all --check }
    Run lintdefault { cargo clippy --locked --all-targets -- -D warnings }
    Run default { cargo test --locked --no-fail-fast }
    Run lint { cargo clippy --locked --all-targets --features driver -- -D warnings }
    Run tests { cargo test --locked --features driver --no-fail-fast }
    Run fixtures { python tests\fixtures.py }
    $env:GROVE_FIXTURE = Join-Path (Get-Content "$out\fixtures.log" -First 1) 'workspace'
    Run inventory { cargo test --locked --features driver --test snapshot -- --ignored }
    if ($Performance) {
        Run optimized { cargo build --locked --release --features driver,gpui-kit/driver-in-release }
        $bin = "$target\release\grove.exe"
    } else {
        Run driver { cargo build --locked --features driver }
        $bin = "$target\debug\grove.exe"
    }
    Run windows { python tests\windows_smoke.py $bin "$out\windows" --layout }
    Run main { python tests\native.py $bin $env:GROVE_FIXTURE "$out\main" }
    foreach ($case in 'task-toggle','favorites','iteration','workspace','window','shortcuts',
                        'hub','resume','sessions','multi-ai','care','batch','windows-ides') {
        Run $case { python tests\native.py $bin $env:GROVE_FIXTURE "$out\$case" "--$case" }
    }
    # Reuse the isolated Codex database from --sessions. Never read a user's chat history.
    $env:CODEX_HOME = "$out\sessions\codex-home"
    $env:CODEX_THREAD_ID = '00000001-1111-4222-8333-123456789abc'
    $env:GROVE_TEST_ROOT = "$env:GROVE_FIXTURE\Worktrees\atlas-api-export-orders"
    Run index { cargo test --locked --features driver --test sessions -- --ignored }
    if ($Performance) {
        $profileDir = (Get-Content "$out\sessions.log" -First 1)
        Run startup { python tests\native_startup.py "$profileDir\Grove.sqlite3" $bin --probe --rounds 1 }
        $timings = @(Get-Content "$out\startup.log" | ConvertFrom-Json)
        if ($timings.Count -ne 2 -or @($timings | Where-Object { !$_.same_inventory -or $_.trees -ne 108 }).Count) {
            throw 'The empty and cached scans must both match the 108-tree fixture'
        }
        Run interactive { python tests\native_scale.py $bin }
        Run scale { cargo test --locked --release --test scale -- --ignored --test-threads=1 --nocapture }
    }
    Write-Host "PASS Windows acceptance. Reports in $out"
} finally {
    Pop-Location
}
