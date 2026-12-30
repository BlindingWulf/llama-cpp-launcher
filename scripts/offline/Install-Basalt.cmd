@echo off
title Install Basalt without internet
set "SELF=%~f0"
rem PowerShell 7 passes on module folders that Windows PowerShell cannot use.
set "PSModulePath="
powershell -NoProfile -ExecutionPolicy Bypass -Command "$t=[IO.File]::ReadAllText($env:SELF); Invoke-Expression $t.Substring($t.IndexOf('#PS'+'START'))"
set "RESULT=%ERRORLEVEL%"
if not defined KIT_NO_PAUSE pause
exit /b %RESULT%
#PSSTART
# Installs Basalt 0.12.0 for the launcher from the files next to this one. Uses no internet.
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
function Say($text){Write-Host "`n== $text" -ForegroundColor Cyan}
function Sha($file){(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash}
$code=1
try{
    $kit=Split-Path $env:SELF
    $sums=Join-Path $kit 'files.sha256'
    if(-not(Test-Path -LiteralPath $sums)){throw 'The other files are missing. Right-click the zip, choose Extract All, and run this from the extracted folder.'}

    Say 'Checking the download'
    $required=@('basalt-v0.12.0-windows-x64.zip','python.zip','requirements.txt')
    foreach($line in Get-Content -LiteralPath $sums){
        if(-not $line.Trim()){continue}
        $hash,$name=$line -split '\s+',2
        if($hash -notmatch '^[0-9a-f]{64}$' -or ($name -notin $required -and $name -notmatch '^wheels\\[\w.+-]+\.whl$')){throw 'Invalid files.sha256 entry.'}
        $required=@($required | Where-Object {$_ -ne $name})
        $file=Join-Path $kit $name
        if(-not(Test-Path -LiteralPath $file)){throw "Missing: $name. Extract the whole zip again."}
        if((Sha $file) -ne $hash){throw "Damaged: $name. Copy or download the zip again."}
    }
    if($required.Count){throw "Missing checksum for $($required[0]). Extract the kit again."}
    Write-Host 'All files are complete.'

    Say 'Checking the launcher'
    $app=Join-Path $env:LOCALAPPDATA 'Programs\LlamaLauncher'
    $exe=Join-Path $app 'LlamaLauncher.exe'
    $setup=Join-Path $kit 'LlamaLauncher-Setup.exe'
    function AppVersion{if(Test-Path -LiteralPath $exe){[version]((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -replace '[^\d.].*$','')}else{[version]'0.0.0'}}
    if((AppVersion) -lt [version]'1.4.0' -and (Test-Path -LiteralPath $setup)){
        Write-Host 'Installing the launcher...'
        Start-Process -FilePath $setup -Wait
    }
    if((AppVersion) -lt [version]'1.4.0'){throw 'Launcher 1.4.0 is not installed. Put LlamaLauncher-Setup.exe in this folder, or install it first, then run this again.'}
    Write-Host "Launcher $(AppVersion) is installed."

    Say 'Installing Basalt 0.12.0'
    $base=Join-Path $env:LOCALAPPDATA 'Basalt'
    $root=Join-Path $base 'basalt-v0.12.0-windows-x64'
    New-Item -ItemType Directory -Force $base|Out-Null
    Expand-Archive -LiteralPath (Join-Path $kit 'basalt-v0.12.0-windows-x64.zip') -DestinationPath $base -Force
    $python=Join-Path $root 'python\python.exe'
    Expand-Archive -LiteralPath (Join-Path $kit 'python.zip') -DestinationPath $root -Force
    foreach($dll in 'cublas64_13.dll','cublasLt64_13.dll'){Copy-Item -LiteralPath (Join-Path $app "runtime\bundled\cuda\$dll") -Destination (Join-Path $root "bin\$dll") -Force}
    & $python -m venv --clear (Join-Path $root '.venv')
    if($LASTEXITCODE){throw 'Python could not be set up.'}
    $venv=Join-Path $root '.venv\Scripts\python.exe'
    & $venv -m pip install --quiet --disable-pip-version-check --no-index --no-deps --require-hashes --find-links (Join-Path $kit 'wheels') -r (Join-Path $kit 'requirements.txt')
    if($LASTEXITCODE){throw 'The Python parts could not be installed.'}
    Push-Location -LiteralPath $root
    try{& $venv -m serve.server --help|Out-Null}finally{Pop-Location}
    if($LASTEXITCODE){throw 'The Basalt server CLI could not load.'}
    Write-Host 'Basalt is installed and the server CLI loads.'

    Say 'Checking your Qwen 4 35B file'
    $known=@{
        'Qwen4-35B-A3B-NVFP4.basalt'='09bc931b1a7b8e2544fcc2b9d8c567f72e778fd4b4cbad0d7c21f7a74e3d07c0'
        'Qwen4-35B-A3B-MXFP8.basalt'='70435cdeaa6df633b8244d4b0ae115926338e8c713f7007f22d8def74e6b73c6'
    }
    $size=@{'Qwen4-35B-A3B-NVFP4.basalt'=34384266513;'Qwen4-35B-A3B-MXFP8.basalt'=61871688510}
    $models=@()
    foreach($folder in $kit,(Split-Path $kit),(Join-Path $env:USERPROFILE 'Downloads'),(Join-Path $env:USERPROFILE 'Documents')){
        if($folder){$models+=@(Get-ChildItem -LiteralPath $folder -Filter '*.basalt' -File -ErrorAction SilentlyContinue|ForEach-Object FullName)}
    }
    $settings=Join-Path $env:LOCALAPPDATA 'LlamaLauncher\settings.json'
    if(Test-Path -LiteralPath $settings){
        try{foreach($p in (Get-Content -LiteralPath $settings -Raw -Encoding UTF8|ConvertFrom-Json).Models){$models+=@($p.Path,$p.BasaltPack)|Where-Object {$_ -like '*.basalt'}}}catch{}
    }
    $models=@($models|Where-Object {$_ -and (Test-Path -LiteralPath $_)}|Sort-Object -Unique)
    if(-not $models.Count){Write-Host 'No .basalt file found. To have it checked, put it in this folder and run this again.' -ForegroundColor Yellow}
    $bad=$false
    foreach($model in $models){
        $name=Split-Path $model -Leaf
        if(-not $known.ContainsKey($name)){Write-Host "$name is not one of the official Qwen 4 35B files, so it cannot be compared."; continue}
        if((Get-Item -LiteralPath $model).Length -ne $size[$name]){$bad=$true; Write-Host "$name is incomplete or an older version. Download it again." -ForegroundColor Yellow; continue}
        Write-Host "Checking $name, this takes a few minutes..."
        if((Sha $model) -eq $known[$name]){Write-Host "$name is complete and up to date." -ForegroundColor Green}
        else{$bad=$true; Write-Host "$name is damaged or an older version. Download it again." -ForegroundColor Yellow}
    }

    Say 'Basalt checks this PC'
    & (Join-Path $root 'bin\basalt.exe') doctor
    $doctor=$LASTEXITCODE
    Write-Host ''
    if($doctor){$code=2; Write-Host 'Basalt is installed, but its check of this PC found a problem. Read the lines above.' -ForegroundColor Yellow}
    elseif($bad){$code=3; Write-Host 'Basalt is ready, but the model file needs to be downloaded again.' -ForegroundColor Yellow}
    else{$code=0; Write-Host 'READY. Basalt works without internet.' -ForegroundColor Green}
    Write-Host "Basalt folder: $root"
    Write-Host 'In the launcher, open Engines and point Basalt to that folder. Then start Qwen 4 35B.'
}catch{
    Write-Host "`nSTOPPED: $($_.Exception.Message)" -ForegroundColor Red
}
exit $code
