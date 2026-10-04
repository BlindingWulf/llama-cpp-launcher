[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SourceRoot,
    [Parameter(Mandatory)][string]$ToolkitRoot,
    [string]$CacheRoot = (Join-Path $env:SystemDrive 'LlamaLauncherBuild'),
    [int]$Jobs = 8
)
$ErrorActionPreference = 'Stop'
$cache = [IO.Path]::GetFullPath($CacheRoot)
if ($cache -match '(?i)[\\/]Users[\\/]' -or $cache.StartsWith($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Use a generic build directory outside user profiles: assertion strings can embed source paths.'
}
$parent = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$source = Join-Path $cache 'source'
$toolkit = Join-Path $cache 'cuda'
if ((Test-Path -LiteralPath $source) -or (Test-Path -LiteralPath $toolkit)) { throw 'Use an empty build cache for verified inputs.' }
$revision = (& git -C $SourceRoot rev-parse HEAD).Trim()
if ($LASTEXITCODE -or $revision -ne '407f3237bfb3eeaff61546797de3d8c1a96be748') { throw 'Experimental source revision differs from the pinned runtime.' }
$changed = @(& git -C $SourceRoot diff --name-only)
if ($LASTEXITCODE -or @($changed | Where-Object { $_ -ne 'src/models/qwen4exp.cpp' }).Count) { throw 'Unexpected experimental source modifications.' }
New-Item -ItemType Directory -Force $cache | Out-Null
Copy-Item -LiteralPath $SourceRoot -Destination $source -Recurse
Copy-Item -LiteralPath $ToolkitRoot -Destination $toolkit -Recurse
& (Join-Path $PSScriptRoot 'Build-TurboQuantRuntime.ps1') -SourceRoot $source -ToolkitRoot $toolkit -BuildRoot (Join-Path $cache 'build') -OutputRoot (Join-Path $cache 'runtime\experimental\turboquant-cuda-b10726') -PatchPath (Join-Path $parent 'patches\turboquant-qwen4exp-lazy-ple.patch') -Jobs $Jobs -ServerOnly
if ($LASTEXITCODE) { throw 'Experimental runtime build failed.' }
& (Join-Path $PSScriptRoot 'Assert-CleanPayload.ps1') -Root (Join-Path $cache 'runtime') -Workspace $parent
Write-Output "Verified experimental RuntimeRoot: $(Join-Path $cache 'runtime')"
