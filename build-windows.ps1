# PowerShell 7, MSVC + Windows SDK, Rust and NSIS 3.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$version = (Get-Content Cargo.toml | Select-String '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$rc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\rc.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (!$rc) { throw 'Install the Windows SDK.' }
$nsis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (!$nsis) { $nsis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
if (!(Test-Path $nsis)) { throw 'Install NSIS 3.' }
New-Item -ItemType Directory -Force dist, target/windows-resources | Out-Null
$res = "$PWD\target\windows-resources\StackPier.res"
Push-Location packaging
try { & $rc.FullName /nologo /c65001 /fo $res StackPier.rc } finally { Pop-Location }

# webview2-com-sys statically links the loader for MSVC. Keep the CRT static too.
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$digest = (Get-FileHash $res).Hash
$inputRes = "target/windows-resources/$digest.res"
Copy-Item $res $inputRes -Force
cargo rustc --locked --release --target $target -- -C "link-arg=$inputRes"
$payload = Join-Path $PSScriptRoot 'dist\StackPier-Windows-x64.exe'
Copy-Item "target/$target/release/stackpier.exe" -Destination $payload -Force
if (!(Test-Path -LiteralPath $payload -PathType Leaf)) { throw "Missing $payload" }
Push-Location packaging
try {
    & $nsis /V3 /WX /INPUTCHARSET UTF8 "/DVERSION=$version" "/DPAYLOAD=$payload" StackPier.nsi
} finally { Pop-Location }
