# Kurulum dosyasını gerçek Windows'ta dener: yayındaki son sürümün üstüne güncelleme, açılış, kaldırma, temiz kurulum;
# sonra tüm kullanıcılar için kurulum, tek kullanıcıdan ona geçiş ve masaüstü kısayolu.
# Yalnızca GitHub'ın deneme makinelerinde çalıştır; kurulu bir TuneBolt'u kaldırır.
param([Parameter(Mandatory)] [string] $Setup, [Parameter(Mandatory)] [string] $Version)
$ErrorActionPreference = "Stop"
$name = "TuneBolt for YouTube Music"
$log = "$env:LOCALAPPDATA\TuneBolt\tunebolt.log"
$uninstall = "Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
$me = @{
    folder = "$env:LOCALAPPDATA\$name"; entry = "HKCU:\$uninstall"
    links = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"; desktop = [Environment]::GetFolderPath("Desktop")
}
$all = @{
    folder = "$env:ProgramFiles\$name"; entry = "HKLM:\$uninstall"
    links = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs"; desktop = "$env:PUBLIC\Desktop"
}

function Check($what, $right) {
    if (-not $right) { throw "Olmadı: $what" }
    Write-Host "tamam: $what"
}
function Run($file, $arguments) {
    $process = Start-Process $file $arguments -PassThru
    if (-not $process.WaitForExit(120000)) { throw "$file iki dakikada bitmedi" }
    Check "$(Split-Path $file -Leaf) $arguments" ($process.ExitCode -eq 0)
}
function Links($scope) { @(Get-ChildItem $scope.links, $scope.desktop -Recurse -Filter "TuneBolt*.lnk" -ErrorAction SilentlyContinue) }
function Gone($scope) { -not (Test-Path $scope.folder) -and -not (Test-Path $scope.entry) -and (Links $scope).Count -eq 0 }
function Installed($scope, $other, [int] $links) {
    Check "sürüm $Version" ((Get-ItemProperty $scope.entry).DisplayVersion -eq $Version)
    Check "exe'nin sürümü" ((Get-Item "$($scope.folder)\TuneBolt.exe").VersionInfo.ProductVersion -like "$Version*")
    Check "$links kısayol" ((Links $scope).Count -eq $links)
    $link = (New-Object -ComObject Shell.Application).Namespace($scope.links).ParseName("TuneBolt.lnk")
    Check "kısayolun kimliği" ($link.ExtendedProperty("System.AppUserModel.ID") -eq "TuneBolt")
    Check "öteki kapsamda kopya yok" (Gone $other)
}
function Opens {
    for ($i = 0; $i -lt 60 -and -not ((Test-Path $log) -and (Select-String -Quiet "hazır" $log -Encoding utf8)); $i++) { Start-Sleep -Milliseconds 500 }
    if (Test-Path $log) { Get-Content $log -Encoding utf8 | Select-Object -First 20 }
    $running = Get-Process TuneBolt -ErrorAction SilentlyContinue
    Check "uygulama açıldı" ($running -and (Select-String -Quiet "hazır" $log -Encoding utf8))
    $running | Stop-Process -Force
    Start-Sleep 1
}
function Remove($scope) {
    Run "$($scope.folder)\uninstall.exe" "/S"
    for ($i = 0; $i -lt 40 -and -not (Gone $scope); $i++) { Start-Sleep -Milliseconds 500 }
    Check "kaldırma" (Gone $scope)
}

$Setup = (Resolve-Path $Setup).Path
gh release download --pattern "TuneBolt-setup.exe" --dir old
Run (Get-ChildItem old\*.exe).FullName "/S"
Check "yayındaki sürüm $((Get-ItemProperty $me.entry).DisplayVersion) kuruldu" (Test-Path $me.entry)
# 0.1 sürümlerinin güncelleyicisi kurulum dosyasını böyle çağırır.
Run $Setup "/P /R /UPDATE /ARGS"
Installed $me $all 1
Opens
Remove $me
Check "kaldırınca ayarlar durur" (Test-Path $log)
Remove-Item $log
Run $Setup "/S /DESKTOP"
Installed $me $all 2
Start-Process "$($me.folder)\TuneBolt.exe"
Opens

# Tüm kullanıcılar: kendi kopyasının yerine geçer, sonraki kurulum da orada kalır.
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if (-not (Test-Path $run)) { New-Item $run -Force | Out-Null }
Set-ItemProperty $run TuneBolt "`"$($me.folder)\TuneBolt.exe`" --tray"
Run $Setup "/S /ALLUSERS"
Installed $all $me 2
Check "Windows açılınca yeni kopya başlar" ((Get-ItemProperty $run).TuneBolt -eq "`"$($all.folder)\TuneBolt.exe`" --tray")
Run $Setup "/S"
Installed $all $me 2
Remove-Item $log
Start-Process "$($all.folder)\TuneBolt.exe"
Opens
# Güncellemeyi yazan yetkili kopya, imzası olmayan dosyayı almaz.
$before = (Get-FileHash "$($all.folder)\TuneBolt.exe").Hash
New-Item -ItemType Directory fake | Out-Null
Set-Content fake\TuneBolt.new "sahte"
Set-Content fake\TuneBolt.json '{"version":"99.0.0","signature":"c2FodGU="}'
$process = Start-Process "$($all.folder)\TuneBolt.exe" "--replace `"$((Resolve-Path fake).Path)`"" -PassThru -Wait
Check "imzasız güncelleme geri çevrildi" ($process.ExitCode -eq 1 -and (Get-FileHash "$($all.folder)\TuneBolt.exe").Hash -eq $before)
Remove $all
Check "başlangıç kaydı kalktı" (-not (Get-ItemProperty $run).TuneBolt)
