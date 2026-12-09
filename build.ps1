# Builds bagel.exe with Rust (target x86_64-pc-windows-gnullvm) linked by LLVM-MinGW
# (winget: Rustlang.Rustup and MartinStorsjo.LLVM-MinGW.UCRT; then: rustup target add x86_64-pc-windows-gnullvm).
# -test builds and runs the self-check instead (exit code = failed checks).
param([string]$out = 'build/bagel.exe', [switch]$test)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    if (-not (Test-Path "$cargoBin\cargo.exe")) { throw 'cargo not found. Install Rust with: winget install Rustlang.Rustup' }
    $env:PATH = "$cargoBin;$env:PATH"
}
# the gnullvm target links with x86_64-w64-mingw32-clang; build.rs runs windres; the guard runs llvm-objdump
if (-not (Get-Command x86_64-w64-mingw32-clang -ErrorAction SilentlyContinue)) {
    $pkg = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter 'MartinStorsjo.LLVM-MinGW*' | Select-Object -First 1
    if (-not $pkg) { throw 'LLVM-MinGW not found. Install it with: winget install MartinStorsjo.LLVM-MinGW.UCRT' }
    $bin = (Get-ChildItem $pkg.FullName -Recurse -Filter x86_64-w64-mingw32-clang.exe | Select-Object -First 1).DirectoryName
    $env:PATH = "$bin;$env:PATH"
}

$features = @()
if ($test) { $out = 'build/bagel-test.exe'; $features = @('--features', 'selftest') }
cargo build --release --locked @features
if ($LASTEXITCODE) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
Copy-Item target/x86_64-pc-windows-gnullvm/release/bagel.exe $out -Force

# Import guard: the exe may only load DLLs that ship with Windows (no Rust std, no libunwind, no MinGW
# runtime DLLs). A crate or a std import would show up here as a new DLL.
$allowed = 'KERNEL32.dll', 'USER32.dll', 'GDI32.dll', 'COMCTL32.dll', 'SHELL32.dll', 'SHLWAPI.dll', 'ole32.dll',
           'OLEAUT32.dll', 'PROPSYS.dll', 'MFPlat.DLL', 'UxTheme.dll', 'dwmapi.dll', 'WINHTTP.dll', 'gdiplus.dll'
$dlls = llvm-objdump -p $out | Select-String 'DLL Name: (\S+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }
$foreign = $dlls | Where-Object { $_ -notin $allowed -and $_ -notlike 'api-ms-win-crt-*' }
if ($foreign) {
    Remove-Item $out
    "Import guard FAILED: the exe imports non-system DLLs: $($foreign -join ', ')"
    exit 1
}

if ($test) {
    $p = Start-Process $out -Wait -PassThru
    Remove-Item $out   # rebuilt on every -test run; no need to keep it around
    if ($p.ExitCode) { "Self-check FAILED: $($p.ExitCode) check(s)"; exit 1 }
    'Self-check passed'
    exit 0
}

$size = (Get-Item $out).Length / 1KB
"Built $out ({0:N0} KB)" -f $size
