[CmdletBinding()]
param([string]$RuntimeRoot,[string]$ToolsRoot,[switch]$SkipTests,[switch]$SkipInstaller)
$ErrorActionPreference='Stop'
$project=[IO.Path]::GetFullPath($PSScriptRoot)
$parent=Split-Path $project
Set-Location $project
if(!$ToolsRoot){$ToolsRoot=Join-Path $parent '.tools'}
if(!$RuntimeRoot){$RuntimeRoot=Join-Path $parent 'runtime'}
$ToolsRoot=[IO.Path]::GetFullPath($ToolsRoot)
$RuntimeRoot=[IO.Path]::GetFullPath($RuntimeRoot)
$lock=Get-Content (Join-Path $parent 'dependencies.lock.json') -Raw|ConvertFrom-Json
New-Item -ItemType Directory -Force $ToolsRoot,(Join-Path $project 'dist')|Out-Null
function Fetch([string]$url,[string]$path,[string]$hash){if(!(Test-Path -LiteralPath $path)){Invoke-WebRequest $url -OutFile $path};if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash){throw 'Dependency SHA-256 mismatch'}}
if(!$SkipTests){& cargo test --locked;if($LASTEXITCODE){throw 'Rust background tests failed'}}
$previousFlags=$env:CARGO_ENCODED_RUSTFLAGS
try{
    # Strip build-machine paths from panic/source references in the shared executable.
    $env:CARGO_ENCODED_RUSTFLAGS=(@("--remap-path-prefix=$parent=/source","--remap-path-prefix=$env:USERPROFILE=/user") -join [char]31)
    & cargo build --release --locked
    if($LASTEXITCODE){throw 'Rust application build failed'}
}finally{$env:CARGO_ENCODED_RUSTFLAGS=$previousFlags}
$stage=Join-Path $project ('target\package-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage|Out-Null
Copy-Item -LiteralPath (Join-Path $project 'target\release\LlamaLauncherRust.exe') -Destination $stage
# Reconstruct official engines from pinned release ZIPs, never from user settings.
$engineStage=Join-Path $stage '.engine-source'
foreach($asset in $lock.engineAssets){$file=Join-Path $ToolsRoot $asset.name;Fetch $asset.browser_download_url $file ($asset.digest -replace '^sha256:','');$backend=if($asset.name -match 'cpu'){'cpu'}elseif($asset.name -match 'vulkan'){'vulkan'}else{'cuda'};Expand-Archive -LiteralPath $file -DestinationPath (Join-Path $engineStage $backend) -Force}
foreach($backend in 'cpu','cuda','vulkan'){$dest=Join-Path $stage "runtime\bundled\$backend";New-Item -ItemType Directory -Force $dest|Out-Null;Get-ChildItem -LiteralPath (Join-Path $engineStage $backend) -File|Where-Object {$_.Extension -eq '.dll' -or $_.Name -eq 'llama-server.exe' -or $_.Name -like 'LICENSE*'}|Copy-Item -Destination $dest}
# The experimental CUDA build is optional on a clean source checkout.
$experimental=Join-Path $RuntimeRoot 'experimental\turboquant-cuda-b10726'
if(Test-Path -LiteralPath (Join-Path $experimental 'runtime-manifest.json')){
    $manifest=Get-Content (Join-Path $experimental 'runtime-manifest.json') -Raw|ConvertFrom-Json
    $dest=Join-Path $stage 'runtime\experimental\turboquant-cuda-b10726';New-Item -ItemType Directory -Force $dest|Out-Null
    Get-ChildItem -LiteralPath $experimental -File|Where-Object {$_.Extension -eq '.dll' -or $_.Name -eq 'llama-server.exe' -or $_.Name -like 'LICENSE*' -or $_.Name -eq 'runtime-manifest.json'}|ForEach-Object{if($_.Name -ne 'runtime-manifest.json'){$entry=@($manifest.files|Where-Object name -eq $_.Name);if($entry.Count -ne 1 -or (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash -ne $entry[0].sha256){throw 'Experimental runtime SHA-256 mismatch'}};Copy-Item -LiteralPath $_.FullName -Destination $dest}
}
$resolvedStage=[IO.Path]::GetFullPath($stage)
$resolvedEngine=[IO.Path]::GetFullPath($engineStage)
if(!$resolvedEngine.StartsWith($resolvedStage+[IO.Path]::DirectorySeparatorChar)){throw 'Unexpected staging path'}
Remove-Item -LiteralPath $resolvedEngine -Recurse -Force
New-Item -ItemType Directory -Force (Join-Path $stage 'licenses')|Out-Null
& (Join-Path $project 'scripts\Write-Licenses.ps1') -Output (Join-Path $stage 'licenses\Rust-THIRD-PARTY.md')
Get-ChildItem -LiteralPath (Join-Path $parent 'licenses') -File|Where-Object {$_.Name -notlike 'dotnet-*'}|Copy-Item -Destination (Join-Path $stage 'licenses')
Copy-Item -LiteralPath (Join-Path $parent 'LICENSE'),(Join-Path $project 'README.md'),(Join-Path $project 'INSTALL.md'),(Join-Path $project 'ACCEPTANCE.md') -Destination $stage
$manifest=[ordered]@{};Get-ChildItem -LiteralPath (Join-Path $stage 'runtime\bundled') -File -Recurse|ForEach-Object{$relative=[IO.Path]::GetRelativePath((Join-Path $stage 'runtime\bundled'),$_.FullName).Replace('\','/');$manifest[$relative]=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash};$manifest|ConvertTo-Json -Depth 4|Set-Content (Join-Path $stage 'runtime\bundled\manifest.json')
$forbidden=Get-ChildItem -LiteralPath $stage -File -Recurse|Where-Object {$_.Extension -in '.gguf','.pdb','.log','.ps1' -or $_.Name -match 'settings|profile|qwen-sync|engine-state|runtimeconfig|deps.json'}
if($forbidden){throw 'Unexpected private or managed-runtime file in release payload'}
& (Join-Path $project 'scripts\Assert-CleanPayload.ps1') -Root $stage -Workspace $parent
$publish=Join-Path $project 'publish'
if(Test-Path -LiteralPath $publish){if((Get-Item -LiteralPath $publish).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Publish is a link'};Move-Item -LiteralPath $publish -Destination (Join-Path $project ('target\previous-publish-'+[Guid]::NewGuid().ToString('N')))}
Move-Item -LiteralPath $stage -Destination $publish
if(!$SkipInstaller){
    Fetch $lock.sdkUrl (Join-Path $ToolsRoot 'dotnet-sdk.zip') $lock.sdkSha256
    if(!(Test-Path (Join-Path $ToolsRoot 'dotnet\dotnet.exe'))){Expand-Archive -LiteralPath (Join-Path $ToolsRoot 'dotnet-sdk.zip') -DestinationPath (Join-Path $ToolsRoot 'dotnet') -Force}
    $dotnet=Join-Path $ToolsRoot 'dotnet\dotnet.exe';$wix=Join-Path $ToolsRoot 'wix\wix.exe'
    if(!(Test-Path -LiteralPath $wix)){& $dotnet tool install wix --version $lock.wixVersion --tool-path (Join-Path $ToolsRoot 'wix');if($LASTEXITCODE){throw 'WiX install failed'}}
    foreach($extension in 'WixToolset.Bal.wixext','WixToolset.Util.wixext'){& $wix extension add "$extension/$($lock.wixVersion)";if($LASTEXITCODE){throw 'WiX extension install failed'}}
    Fetch $lock.vcUrl (Join-Path $ToolsRoot 'vc_redist.x64.exe') $lock.vcSha256
    & $wix build installer\Package.wxs -arch x64 -d "PublishDir=$publish" -o dist\LlamaLauncherRust.msi -pdbtype none -sw1076 -cc (Join-Path $project 'target\cabcache')
    if($LASTEXITCODE){throw 'MSI build failed'}
    $bal=Join-Path $project ".wix\extensions\WixToolset.Bal.wixext\$($lock.wixVersion)\wixext5\WixToolset.BootstrapperApplications.wixext.dll"
    $util=Join-Path $project ".wix\extensions\WixToolset.Util.wixext\$($lock.wixVersion)\wixext5\WixToolset.Util.wixext.dll"
    & $wix build installer\Bundle.wxs -arch x64 -ext $bal -ext $util -d "LicenseFile=$parent\installer\license.rtf" -d "VCRedist=$ToolsRoot\vc_redist.x64.exe" -d "Package=$project\dist\LlamaLauncherRust.msi" -o dist\LlamaLauncherRustInstaller.exe -pdbtype none
    if($LASTEXITCODE){throw 'Installer build failed'}
}
Copy-Item -LiteralPath INSTALL.md,ACCEPTANCE.md -Destination dist
$files=Get-ChildItem dist -File|Where-Object {$_.Name -in 'LlamaLauncherRustInstaller.exe','LlamaLauncherRust.msi','INSTALL.md','ACCEPTANCE.md'}
$files|ForEach-Object {"$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash)  $($_.Name)"}|Set-Content dist\SHA256SUMS.txt
Write-Output 'Rust build complete. Share dist\LlamaLauncherRustInstaller.exe with dist\INSTALL.md.'
