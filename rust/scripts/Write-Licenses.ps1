param([Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
$metadata=& cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc
if($LASTEXITCODE){throw 'Cargo license metadata failed'}
$metadata=($metadata -join [Environment]::NewLine)|ConvertFrom-Json
$reachable=@{};foreach($node in $metadata.resolve.nodes){$reachable[$node.id]=$true}
$notice=[Collections.Generic.List[string]]::new()
$notice.Add('# Rust dependency notices')
$notice.Add('')
$notice.Add('The following crates are used by the Windows x64 Rust launcher. License identifiers are declared by their publishers. Available license texts follow the inventory. Source is available at the repository links and crates.io package pages.')
$notice.Add('')
$notice.Add('| Crate | Version | License | Source |')
$notice.Add('| --- | --- | --- | --- |')
$packages=@($metadata.packages|Where-Object {$reachable.ContainsKey($_.id) -and $_.name -ne 'llama-launcher-rust'}|Sort-Object name)
foreach($package in $packages){$license=$package.license -replace '\|','or';$notice.Add("| $($package.name) | $($package.version) | $license | https://crates.io/crates/$($package.name)/$($package.version) |")}
foreach($package in $packages){$folder=Split-Path $package.manifest_path;$files=@(Get-ChildItem -LiteralPath $folder -File|Where-Object {$_.Name -match '^(LICENSE|LICENCE|COPYING)([-.]|$)'});if(!$files){continue};$notice.Add('');$notice.Add("## $($package.name) $($package.version)");foreach($file in $files){$notice.Add('');$notice.Add("### $($file.Name)");$notice.Add('');$notice.Add('```text');$notice.Add([IO.File]::ReadAllText($file.FullName));$notice.Add('```')}}
[IO.File]::WriteAllLines([IO.Path]::GetFullPath($Output),$notice)
