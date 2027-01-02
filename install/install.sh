#!/bin/sh
set -eu

REPO="${PLIF_REPO:-PlifResearch/Plif}"
VERSION="${PLIF_VERSION:-latest}"
INSTALL_DIR="${PLIF_INSTALL_DIR:-$HOME/.local/share/plif}"
BIN_DIR="${PLIF_BIN_DIR:-$HOME/.local/bin}"
ACTION=install

for arg in "$@"; do
  case "$arg" in
    --uninstall) ACTION=uninstall ;;
    --version=*) VERSION="${arg#--version=}" ;;
    -h|--help)
      printf '%s\n' "Uso: install.sh [--version=vX.Y.Z] [--uninstall]" \
        "Variáveis: PLIF_VERSION, PLIF_INSTALL_DIR, PLIF_BIN_DIR, PLIF_REPO"
      exit 0 ;;
    *) printf 'opção desconhecida: %s\n' "$arg" >&2; exit 2 ;;
  esac
done

if [ -t 1 ]; then
  BOLD=$(printf '\033[1m'); GREEN=$(printf '\033[32m'); YELLOW=$(printf '\033[33m')
  RED=$(printf '\033[31m'); RESET=$(printf '\033[0m')
else
  BOLD=''; GREEN=''; YELLOW=''; RED=''; RESET=''
fi

step() { printf '%s==>%s %s\n' "$BOLD" "$RESET" "$1"; }
ok() { printf '%s✓%s %s\n' "$GREEN" "$RESET" "$1"; }
warn() { printf '%s!%s %s\n' "$YELLOW" "$RESET" "$1" >&2; }
die() { printf '%sx%s %s\n' "$RED" "$RESET" "$1" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT INT TERM

path_line() {
  if [ "$1" = fish ]; then
    printf 'fish_add_path "%s"' "$BIN_DIR"
  else
    printf 'export PATH="%s:$PATH"' "$BIN_DIR"
  fi
}

add_to_path() {
  SHELL_NAME=$(basename "${SHELL:-sh}")
  case "$SHELL_NAME" in
    zsh) PROFILE="$HOME/.zshrc" ;;
    bash)
      if [ "$OS" = macos ]; then PROFILE="$HOME/.bash_profile"; else PROFILE="$HOME/.bashrc"; fi ;;
    fish) PROFILE="$HOME/.config/fish/config.fish" ;;
    *) PROFILE="$HOME/.profile" ;;
  esac
  LINE=$(path_line "$SHELL_NAME")
  mkdir -p "$(dirname "$PROFILE")"
  touch "$PROFILE"
  if grep -qxF "$LINE" "$PROFILE"; then
    ok "PATH já configurado em $PROFILE"
  else
    printf '\n%s\n' "$LINE" >> "$PROFILE"
    ok "PATH configurado em $PROFILE"
  fi
  warn "abra um novo terminal, ou rode agora: $LINE"
}

remove_from_profiles() {
  for f in "$HOME/.zshrc" "$HOME/.bashrc" "$HOME/.bash_profile" "$HOME/.profile" "$HOME/.config/fish/config.fish"; do
    [ -f "$f" ] || continue
    for kind in sh fish; do
      line=$(path_line "$kind")
      awk -v line="$line" '$0 != line' "$f" > "$TMP/profile" && cat "$TMP/profile" > "$f"
    done
  done
}

uninstall_plif() {
  step "Removendo a Plif"
  if [ -e "$BIN_DIR/plif" ] || [ -L "$BIN_DIR/plif" ]; then
    rm -f "$BIN_DIR/plif"
    ok "atalho removido de $BIN_DIR"
  fi
  if [ -d "$INSTALL_DIR" ]; then
    rm -rf "$INSTALL_DIR"
    ok "arquivos removidos de $INSTALL_DIR"
  fi
  remove_from_profiles
  ok "Plif removida. Abra um novo terminal."
}

install_plif() {
  step "Identificando o sistema"
  OS_RAW=$(uname -s)
  ARCH_RAW=$(uname -m)
  case "$OS_RAW" in
    Linux) OS=linux ;;
    Darwin) OS=macos ;;
    *) die "sistema não suportado por este instalador: $OS_RAW. No Windows, use install.ps1." ;;
  esac
  case "$ARCH_RAW" in
    x86_64|amd64) ARCH=x86_64 ;;
    arm64|aarch64) ARCH=arm64 ;;
    *) die "arquitetura não suportada: $ARCH_RAW" ;;
  esac
  ok "$OS $ARCH (shell: ${SHELL:-desconhecido})"

  case "$OS-$ARCH" in
    linux-x86_64) ASSET=plif-linux-x86_64.tar.gz ;;
    macos-arm64) ASSET=plif-macos-arm64.tar.gz ;;
    *) die "ainda não há build para $OS $ARCH. Compile pelo código: cargo install --git https://github.com/$REPO plif-cli" ;;
  esac

  if [ "$OS" = linux ] && ldd --version 2>&1 | grep -qi musl; then
    die "esta distribuição usa musl (como o Alpine). A release é para glibc. Compile pelo código: cargo install --git https://github.com/$REPO plif-cli"
  fi

  command -v curl >/dev/null 2>&1 || die "preciso do curl instalado"

  step "Procurando a versão"
  if [ "$VERSION" = latest ]; then
    TAG=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
      | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1) || true
  else
    TAG=$VERSION
  fi
  [ -n "${TAG:-}" ] || die "não encontrei uma release em github.com/$REPO"
  ok "versão $TAG"

  BASE="https://github.com/$REPO/releases/download/$TAG"

  step "Baixando $ASSET"
  curl -fL --progress-bar -o "$TMP/$ASSET" "$BASE/$ASSET" || die "falha ao baixar $BASE/$ASSET"

  if curl -fsSL -o "$TMP/SHA256SUMS" "$BASE/SHA256SUMS" 2>/dev/null; then
    EXPECTED=$(awk -v f="$ASSET" '$2 == f { print $1 }' "$TMP/SHA256SUMS")
    if command -v sha256sum >/dev/null 2>&1; then
      GOT=$(sha256sum "$TMP/$ASSET" | awk '{ print $1 }')
    else
      GOT=$(shasum -a 256 "$TMP/$ASSET" | awk '{ print $1 }')
    fi
    [ -n "$EXPECTED" ] && [ "$EXPECTED" = "$GOT" ] || die "a soma SHA-256 não confere para $ASSET"
    ok "integridade conferida (SHA-256)"
  else
    warn "esta release não traz SHA256SUMS; a integridade do arquivo não foi conferida"
  fi

  step "Instalando em $INSTALL_DIR"
  mkdir -p "$TMP/extract"
  tar -xzf "$TMP/$ASSET" -C "$TMP/extract" || die "o pacote $ASSET está corrompido"
  [ -f "$TMP/extract/plif" ] || die "o pacote não traz o executável plif"

  VERSION_DIR="$INSTALL_DIR/$TAG"
  mkdir -p "$VERSION_DIR" "$BIN_DIR"
  install -m 755 "$TMP/extract/plif" "$VERSION_DIR/plif"
  ln -sfn "$VERSION_DIR/plif" "$BIN_DIR/plif"
  ok "binário em $VERSION_DIR/plif"
  ok "atalho em $BIN_DIR/plif"

  "$BIN_DIR/plif" --help >/dev/null 2>&1 || die "o plif instalado não executa"
  ok "plif executa"

  case ":$PATH:" in
    *":$BIN_DIR:"*) ok "$BIN_DIR já está no PATH" ;;
    *) add_to_path ;;
  esac

  ok "Plif $TAG instalada. Rode: plif --help"
  printf '%s\n' "Na primeira abertura, a Plif pede o provedor, o modelo e a chave."
}

case "$ACTION" in
  install) install_plif ;;
  uninstall) uninstall_plif ;;
esac
