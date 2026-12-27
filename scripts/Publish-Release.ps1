# Builds the installer, runs the self-tests and publishes the GitHub release for the version in Launcher.csproj.
# Needs Windows, PowerShell 7 and the GitHub CLI (gh auth login). Run: pwsh -File scripts\Publish-Release.ps1
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot)
$repo='BlindingWulf/llama-cpp-launcher'
$version=(Select-Xml -Path src/Launcher.csproj -XPath '//Version').Node.InnerText
$tag="v$version"
$notes="docs/releases/$version.md"
if(-not(Test-Path -LiteralPath $notes)){throw "Missing release notes: $notes"}
if(-not(Get-Command gh -ErrorAction SilentlyContinue)){throw 'GitHub CLI is missing. Run: winget install GitHub.cli   then: gh auth login'}
gh auth status | Out-Null
if($LASTEXITCODE){throw 'GitHub CLI is not signed in. Run: gh auth login'}
if(git status --porcelain --untracked-files=no){throw 'There are uncommitted changes; commit or undo them first.'}
$commit=git rev-parse HEAD
git fetch --quiet origin
if($LASTEXITCODE){throw 'Could not reach GitHub.'}
if(-not(git branch -r --contains $commit)){throw 'This commit is not on GitHub yet; push it first.'}
$existing=@(gh release list --repo $repo --limit 100 --json tagName --jq '.[].tagName')
if($LASTEXITCODE){throw 'Could not read the existing releases.'}
if($existing -contains $tag){throw "$tag already exists on GitHub."}

# The TurboQuant runtime is not in git. If this PC no longer has it, take the saved copy.
if(-not(Test-Path -LiteralPath 'runtime/experimental/turboquant-cuda-b10726/runtime-manifest.json')){
    $name='LlamaLauncher-turboquant-runtime-b10726.zip'
    New-Item -ItemType Directory -Force .tools|Out-Null
    gh release download snapshot-2026-11-13 --repo BlindingWulf/llama-launcher-restore --pattern $name --dir .tools --clobber
    if($LASTEXITCODE){throw 'Could not download the TurboQuant runtime.'}
    if((Get-FileHash ".tools/$name" -Algorithm SHA256).Hash -ne 'ed3ca03aada558751a823ba366a11fbbf79137165ef0b8f9b32ddc52e925cae0'){throw 'TurboQuant runtime hash mismatch.'}
    Expand-Archive -LiteralPath ".tools/$name" -DestinationPath . -Force
}

& ./build.ps1

$out=Join-Path (Get-Location) '.tools/github-release'
New-Item -ItemType Directory -Force $out|Out-Null
Copy-Item "dist/clean-release-$version/Setup.exe" "$out/LlamaLauncher-Setup.exe" -Force
Copy-Item docs/INSTALL.md "$out/INSTALL.md" -Force
$sums=foreach($name in 'INSTALL.md','LlamaLauncher-Setup.exe'){"$((Get-FileHash "$out/$name" -Algorithm SHA256).Hash.ToLowerInvariant())  $name"}
[IO.File]::WriteAllText("$out/SHA256SUMS.txt",($sums -join "`n")+"`n")
gh release create $tag "$out/LlamaLauncher-Setup.exe" "$out/INSTALL.md" "$out/SHA256SUMS.txt" --repo $repo --target $commit --title "llama.cpp Launcher $version" --notes-file $notes --latest
if($LASTEXITCODE){throw 'Publishing failed. If a draft was left on the Releases page, delete it before trying again.'}
Write-Output "Published. Download: https://github.com/$repo/releases/download/$tag/LlamaLauncher-Setup.exe"
