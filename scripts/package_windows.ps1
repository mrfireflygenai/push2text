<#
.SYNOPSIS
Builds Push2Text Windows bundles (NSIS .exe and/or WiX .msi).
By default bundles offline GigaAM-Dev ONNX RNN-T + Silero VAD models and onnxruntime.dll into resources.
Pass -Lite for a binary-only package.
#>
param(
    [string]$ModelsDir = "",
    [string]$OrtLib = "",
    [string]$Bundles = "nsis,msi",
    [switch]$Lite
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$DesktopDir = Join-Path $RootDir "apps\desktop"

if ([string]::IsNullOrWhiteSpace($ModelsDir)) {
    $LocalModels = Join-Path $RootDir "models"
    if (Test-Path $LocalModels) {
        $ModelsDir = $LocalModels
    } else {
        $ModelsDir = Join-Path $env:LOCALAPPDATA "push2text\Push2Text\data\models"
    }
}

if ([string]::IsNullOrWhiteSpace($OrtLib)) {
    $OrtCandidate = Join-Path $RootDir "onnxruntime.dll"
    if (Test-Path $OrtCandidate) {
        $OrtLib = $OrtCandidate
    } else {
        $OrtLib = Join-Path $env:LOCALAPPDATA "push2text\Push2Text\data\onnxruntime.dll"
    }
}

if (-not $Lite) {
    $CallerDir = (Get-Location).Path
    if (-not [System.IO.Path]::IsPathRooted($ModelsDir)) {
        $ModelsDir = [System.IO.Path]::GetFullPath((Join-Path $CallerDir $ModelsDir))
    } else {
        $ModelsDir = [System.IO.Path]::GetFullPath($ModelsDir)
    }
    if (-not [System.IO.Path]::IsPathRooted($OrtLib)) {
        $OrtLib = [System.IO.Path]::GetFullPath((Join-Path $CallerDir $OrtLib))
    } else {
        $OrtLib = [System.IO.Path]::GetFullPath($OrtLib)
    }
}

Write-Host "[1/3] Building frontend assets..."
Push-Location $DesktopDir
$TmpCfg = $null
try {
    npm run build
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $TauriArgs = @("build", "--bundles", $Bundles)
    if (-not $Lite) {
        $Required = @(
            (Join-Path $ModelsDir "asr\encoder.int8.onnx"),
            (Join-Path $ModelsDir "asr\decoder.onnx"),
            (Join-Path $ModelsDir "asr\joint.onnx"),
            (Join-Path $ModelsDir "asr\vocab.txt"),
            (Join-Path $ModelsDir "asr\config.json"),
            (Join-Path $ModelsDir "vad\silero_vad.onnx"),
            $OrtLib
        )
        foreach ($File in $Required) {
            if (-not (Test-Path $File)) {
                throw "Required runtime asset not found: $File (run scripts/export_models.py or pass -Lite)"
            }
        }

        $ResMap = @{
            (Join-Path $ModelsDir "asr\encoder.int8.onnx") = "models/asr/encoder.int8.onnx"
            (Join-Path $ModelsDir "asr\decoder.onnx") = "models/asr/decoder.onnx"
            (Join-Path $ModelsDir "asr\joint.onnx") = "models/asr/joint.onnx"
            (Join-Path $ModelsDir "asr\vocab.txt") = "models/asr/vocab.txt"
            (Join-Path $ModelsDir "asr\config.json") = "models/asr/config.json"
            (Join-Path $ModelsDir "vad\silero_vad.onnx") = "models/vad/silero_vad.onnx"
            $OrtLib                                   = "onnxruntime.dll"
            (Join-Path $RootDir "THIRD_PARTY_LICENSES.txt") = "THIRD_PARTY_LICENSES.txt"
        }
        $TmpCfg = Join-Path ([System.IO.Path]::GetTempPath()) ("push2text-win-bundle-" + [System.Guid]::NewGuid().ToString() + ".json")
        $CfgObj = @{ bundle = @{ resources = $ResMap } }
        $JsonStr = $CfgObj | ConvertTo-Json -Depth 5
        [System.IO.File]::WriteAllText($TmpCfg, $JsonStr)
        $TauriArgs += @("--config", $TmpCfg)
    }

    Write-Host "[2/3] Building Push2Text Windows bundles ($Bundles)..."
    & "$DesktopDir\node_modules\.bin\tauri.cmd" @TauriArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
finally {
    if ($TmpCfg -and (Test-Path $TmpCfg)) {
        Remove-Item -Force $TmpCfg -ErrorAction SilentlyContinue
    }
    Pop-Location
}

Write-Host "[3/3] Generated Windows installers:"
$BundleRoot = Join-Path $DesktopDir "src-tauri\target\release\bundle"
foreach ($SubDir in @("nsis", "msi")) {
    $Dir = Join-Path $BundleRoot $SubDir
    if (Test-Path $Dir) {
        Get-ChildItem -Path $Dir -File | ForEach-Object {
            $Hash = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLower()
            Write-Host ("{0}  {1} ({2:N2} MiB)" -f $Hash, $_.FullName, ($_.Length / 1MB))
        }
    }
}
