# setup-dev-env.ps1 — Windows equivalent of scripts/setup-dev-env.sh
#
# Downloads bge-small-en-v1.5 model.onnx + tokenizer.json + ONNX Runtime
# Windows DLL into crates/vault-embedding/test-fixtures/bge-small-en-v1.5/.
# Verifies SHA-256 of model.onnx against the canonical hash in
# crates/vault-embedding/src/integrity.rs.
#
# Idempotent: skips downloads if files exist with the correct hash.
# Re-run safely.
#
# ----------------------------------------------------------------------
# ORT_VERSION <-> ort crate version coupling - READ BEFORE BUMPING EITHER
# ----------------------------------------------------------------------
# The `ort` Rust crate (workspace dep, currently `=2.0.0-rc.10`) binds to
# a specific major-minor of the ONNX Runtime native library. The expected
# version is encoded in `ort_sys::ORT_API_VERSION` and surfaced at runtime
# as: "expected GetVersionString to return '1.{N}.x'".
#
# Discovered loudly via the T0.1.7 Phase 1 runtime confirmation
# (HANDOFF.md "Phase 1 runtime confirmation finding"): the script
# initially picked ORT 1.20.0 arbitrarily, ort rc.10 rejected it.
#
# Current pinning:
#   ort        = "=2.0.0-rc.10"  (workspace Cargo.toml)
#   $OrtVersion = "1.22.0"        (this script - must match ort's expected major-minor)
#
# **When bumping `ort`**: check the ort release notes for the new bundled
# ONNX Runtime version and update $OrtVersion here AND in setup-dev-env.sh.
# The recurring monthly ort-RC-policy check (HANDOFF.md tech-debt) naturally
# catches this - when bumping ort, also verify this script's $OrtVersion.
# ----------------------------------------------------------------------

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Resolve-Path (Join-Path $ScriptDir "..")
$FixtureDir = Join-Path $RepoRoot "crates\vault-embedding\test-fixtures\bge-small-en-v1.5"

$ExpectedModelSha256 = "828e1496d7fabb79cfa4dcd84fa38625c0d3d21da474a00f08db0f559940cf35"
$ModelUrl = "https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/main/onnx/model.onnx?download=true"
$TokenizerUrl = "https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/main/tokenizer.json"

$OrtVersion = "1.22.0"  # MUST match ort crate version's bundled ORT (see header above).
# Source: Microsoft's official NuGet package (s131). The GitHub release
# archives (github.com/microsoft/onnxruntime) have answered 404 since
# 2026-11-17/18 when Microsoft's repository disappeared. NuGet packages are
# immutable. s131 proof: this package's win-x64 onnxruntime.dll is
# byte-identical to the DLL from the GitHub release archive (SHA-256 below,
# the same as the founder's May 2025 fixture), and the package's SHA-512
# equals nuget.org's catalog record (published 2025-05-09 by Microsoft).
$OrtAsset = "microsoft.ml.onnxruntime.${OrtVersion}.nupkg"
$OrtUrl = "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/${OrtVersion}/${OrtAsset}"
$ExpectedOrtSha256 = "d571e63a2329baacb713f441e65ad75284de354db6e1ac435fe4bebbb417986a"
$OrtInnerPath = "runtimes/win-x64/native/onnxruntime.dll"
# SHA-256 of the DLL itself, checked again after extraction.
$ExpectedOrtLibSha256 = "579b636403983254346a5c1d80bd28f1519cd1e284cd204f8d4ff41f8d711559"

New-Item -ItemType Directory -Path $FixtureDir -Force | Out-Null
Set-Location $FixtureDir

function Sha256OfFile($path) {
    return (Get-FileHash -Path $path -Algorithm SHA256).Hash.ToLower()
}

function Download-IfNeeded($file, $url, $expectedSha256) {
    if (Test-Path $file) {
        if ($expectedSha256) {
            $actual = Sha256OfFile $file
            if ($actual -eq $expectedSha256) {
                Write-Host "  OK $file (already present, SHA-256 matches)"
                return
            } else {
                Write-Host "  WARN $file SHA-256 mismatch - re-downloading"
                Write-Host "       expected: $expectedSha256"
                Write-Host "       actual:   $actual"
                Remove-Item $file
            }
        } else {
            Write-Host "  OK $file (already present)"
            return
        }
    }

    Write-Host "  -> downloading $file from $url"
    Invoke-WebRequest -Uri $url -OutFile $file -UseBasicParsing

    if ($expectedSha256) {
        $actual = Sha256OfFile $file
        if ($actual -ne $expectedSha256) {
            Write-Error "SHA-256 mismatch after download for $file`n       expected: $expectedSha256`n       actual:   $actual`n       This may indicate the upstream file changed - verify against MODEL_PROVENANCE.md"
            exit 1
        }
        Write-Host "  OK $file (SHA-256 verified)"
    }
}

Write-Host "vault-embedding dev fixtures -> $FixtureDir"
Write-Host ""

Write-Host "Model + tokenizer:"
Download-IfNeeded "model.onnx" $ModelUrl $ExpectedModelSha256
Download-IfNeeded "tokenizer.json" $TokenizerUrl $null

$TokenizerSha256 = Sha256OfFile "tokenizer.json"
Write-Host "  tokenizer.json SHA-256 = $TokenizerSha256"
Write-Host "  (paste into BGE_SMALL_EN_V1_5_TOKENIZER_SHA256 in src/integrity.rs if still placeholder)"
Write-Host ""

Write-Host "ONNX Runtime native lib (v${OrtVersion}):"
if (Test-Path "onnxruntime.dll") {
    Write-Host "  OK onnxruntime.dll (already present)"
} else {
    Write-Host "  -> downloading $OrtAsset from $OrtUrl"
    Invoke-WebRequest -Uri $OrtUrl -OutFile $OrtAsset -UseBasicParsing
    # The runtime ships inside the installer, so the archive is checked like
    # the model (security audit s89). A new $OrtVersion needs a new hash.
    $OrtActual = Sha256OfFile $OrtAsset
    if ($OrtActual -ne $ExpectedOrtSha256) {
        Remove-Item $OrtAsset
        Write-Error "SHA-256 mismatch for $OrtAsset`n       expected: $ExpectedOrtSha256`n       actual:   $OrtActual"
        exit 1
    }
    Write-Host "  OK $OrtAsset (SHA-256 verified)"
    # A .nupkg is a zip; Expand-Archive refuses the extension, so read the one entry directly.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $Zip = [System.IO.Compression.ZipFile]::OpenRead((Join-Path (Get-Location) $OrtAsset))
    try {
        $Entry = $Zip.GetEntry($OrtInnerPath)
        if ($null -eq $Entry) {
            Write-Error "$OrtInnerPath not found inside $OrtAsset"
            exit 1
        }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($Entry, (Join-Path (Get-Location) "onnxruntime.dll"), $true)
    } finally {
        $Zip.Dispose()
    }
    Remove-Item $OrtAsset
    $OrtLibActual = Sha256OfFile "onnxruntime.dll"
    if ($OrtLibActual -ne $ExpectedOrtLibSha256) {
        Remove-Item "onnxruntime.dll"
        Write-Error "SHA-256 mismatch for onnxruntime.dll`n       expected: $ExpectedOrtLibSha256`n       actual:   $OrtLibActual"
        exit 1
    }
    Write-Host "  OK onnxruntime.dll (downloaded + extracted, SHA-256 verified)"
}

Write-Host ""
Write-Host "Done. vault-embedding tests can now run via:"
Write-Host "  cargo test -p vault-embedding"
