# Kurulum dosyasını gerçek Windows'ta dener: yayındaki son sürümün üstüne güncelleme, açılış, kaldırma ve temiz kurulum.
# Yalnızca GitHub'ın deneme makinelerinde çalıştır; kurulu bir TuneBolt'u kaldırır.
param([Parameter(Mandatory)] [string] $Setup, [Parameter(Mandatory)] [string] $Version)
$ErrorActionPreference = "Stop"
$name = "TuneBolt for YouTube Music"
$folder = "$env:LOCALAPPDATA\$name"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
$links = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$log = "$env:LOCALAPPDATA\TuneBolt\tunebolt.log"

function Check($what, $right) {
    if (-not $right) { throw "Olmadı: $what" }
    Write-Host "tamam: $what"
}
function Run($file, $arguments) {
    $process = Start-Process $file $arguments -PassThru
    if (-not $process.WaitForExit(120000)) { throw "$file iki dakikada bitmedi" }
    Check "$(Split-Path $file -Leaf) $arguments" ($process.ExitCode -eq 0)
}
function Installed {
    Check "sürüm $Version" ((Get-ItemProperty $entry).DisplayVersion -eq $Version)
    Check "exe'nin sürümü" ((Get-Item "$folder\TuneBolt.exe").VersionInfo.ProductVersion -like "$Version*")
    Check "tek kısayol" (@(Get-ChildItem $links -Recurse -Filter "TuneBolt*.lnk").Count -eq 1)
    $link = (New-Object -ComObject Shell.Application).Namespace($links).ParseName("TuneBolt.lnk")
    Check "kısayolun kimliği" ($link.ExtendedProperty("System.AppUserModel.ID") -eq "TuneBolt")
}
function Opens {
    for ($i = 0; $i -lt 60 -and -not ((Test-Path $log) -and (Select-String -Quiet "hazır" $log -Encoding utf8)); $i++) { Start-Sleep -Milliseconds 500 }
    if (Test-Path $log) { Get-Content $log -Encoding utf8 | Select-Object -First 20 }
    $running = Get-Process TuneBolt -ErrorAction SilentlyContinue
    Check "uygulama açıldı" ($running -and (Select-String -Quiet "hazır" $log -Encoding utf8))
    $running | Stop-Process -Force
    Start-Sleep 1
}
function Remove {
    Run "$folder\uninstall.exe" "/S"
    for ($i = 0; $i -lt 40 -and (Test-Path $folder); $i++) { Start-Sleep -Milliseconds 500 }
    Check "kaldırma" (-not (Test-Path $folder) -and -not (Test-Path $entry) -and -not (Get-ChildItem $links -Recurse -Filter "TuneBolt*.lnk"))
}

$Setup = (Resolve-Path $Setup).Path
gh release download --pattern "TuneBolt-setup.exe" --dir old
Run (Get-ChildItem old\*.exe).FullName "/S"
Check "yayındaki sürüm $((Get-ItemProperty $entry).DisplayVersion) kuruldu" (Test-Path $entry)
# 0.1 sürümlerinin güncelleyicisi kurulum dosyasını böyle çağırır.
Run $Setup "/P /R /UPDATE /ARGS"
Installed
Opens
Remove
Check "kaldırınca ayarlar durur" (Test-Path $log)
Remove-Item $log
Run $Setup "/S"
Installed
Start-Process "$folder\TuneBolt.exe"
Opens
Remove
