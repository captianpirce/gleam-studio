# 一键初始化「拾光室」本机持久签名（Windows PowerShell）
# 生成位置：$HOME\.gleam\gleam-release.jks 与 $HOME\.gleam\signing.properties
# 位于源码仓库之外，永不误提交；以后每次解压新版源码都自动复用同一签名，直接覆盖安装无需卸载。

$ErrorActionPreference = "Stop"
$gleamDir = Join-Path $env:USERPROFILE ".gleam"
$jksPath = Join-Path $gleamDir "gleam-release.jks"
$propsPath = Join-Path $gleamDir "signing.properties"

if (-not (Test-Path $gleamDir)) {
    New-Item -ItemType Directory -Path $gleamDir | Out-Null
}

if (Test-Path $jksPath) {
    Write-Host "[跳过] 检测到已有签名文件：$jksPath（不会覆盖，保护现有证书）" -ForegroundColor Yellow
    if (Test-Path $propsPath) {
        Write-Host "[就绪] 签名配置已存在：$propsPath" -ForegroundColor Green
    } else {
        Write-Host "[提示] 请在 $propsPath 中填写已有密钥的密码与别名。" -ForegroundColor Cyan
    }
    exit 0
}

$chars = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789"
$rng = New-Object System.Security.Cryptography.RNGCryptoServiceProvider
$bytes = New-Object byte[] 20
$rng.GetBytes($bytes)
$pwd = -join ($bytes | ForEach-Object { $chars[$_ % $chars.Length] })

Write-Host "正在生成 2048-bit RSA 签名密钥：$jksPath ..." -ForegroundColor Cyan
keytool -genkeypair -v `
    -keystore $jksPath `
    -keyalg RSA `
    -keysize 2048 `
    -validity 10000 `
    -alias gleam `
    -storepass $pwd `
    -keypass $pwd `
    -dname "CN=Gleam Studio, OU=Mobile, O=GleamStudio, L=Local, ST=Local, C=CN"

$escapedPath = $jksPath.Replace("\", "/")
@"
GLEAM_STORE_FILE=$escapedPath
GLEAM_STORE_PASSWORD=$pwd
GLEAM_KEY_ALIAS=gleam
GLEAM_KEY_PASSWORD=$pwd
"@ | Set-Content -Path $propsPath -Encoding UTF8

Write-Host ""
Write-Host "[完成] 持久签名已配置完毕：" -ForegroundColor Green
Write-Host "  密钥文件：$jksPath"
Write-Host "  配置文件：$propsPath"
Write-Host "此后无论编 debug 还是 release、或解压新版源码，都将使用同一把签名，手机直接覆盖安装无需卸载！" -ForegroundColor Green
