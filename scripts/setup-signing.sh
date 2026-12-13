#!/usr/bin/env bash
# 一键初始化「拾光室」本机持久签名（macOS / Linux）
# 生成位置：$HOME/.gleam/gleam-release.jks 与 $HOME/.gleam/signing.properties
set -euo pipefail

GLEAM_DIR="$HOME/.gleam"
JKS_PATH="$GLEAM_DIR/gleam-release.jks"
PROPS_PATH="$GLEAM_DIR/signing.properties"

mkdir -p "$GLEAM_DIR"

if [ -f "$JKS_PATH" ]; then
  echo "[跳过] 检测到已有签名文件：$JKS_PATH（不会覆盖）"
  exit 0
fi

PWD_GEN="$(LC_ALL=C tr -dc 'A-Za-z0-9' </dev/urandom | head -c 20)"

keytool -genkeypair -v \
  -keystore "$JKS_PATH" \
  -keyalg RSA \
  -keysize 2048 \
  -validity 10000 \
  -alias gleam \
  -storepass "$PWD_GEN" \
  -keypass "$PWD_GEN" \
  -dname "CN=Gleam Studio, OU=Mobile, O=GleamStudio, L=Local, ST=Local, C=CN"

cat > "$PROPS_PATH" <<PROPS_END
GLEAM_STORE_FILE=$JKS_PATH
GLEAM_STORE_PASSWORD=$PWD_GEN
GLEAM_KEY_ALIAS=gleam
GLEAM_KEY_PASSWORD=$PWD_GEN
PROPS_END
chmod 600 "$JKS_PATH" "$PROPS_PATH"

echo "[完成] 持久签名已配置到 $PROPS_PATH，此后 debug 与 release 统一签名，直接覆盖安装无需卸载。"
