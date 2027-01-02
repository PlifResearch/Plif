# Instala a Plif no Windows. Uso: irm https://raw.githubusercontent.com/PlifResearch/Plif/main/install/install.ps1 | iex
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = if ($env:PLIF_REPO) { $env:PLIF_REPO } else { 'PlifResearch/Plif' }
$Version = if ($env:PLIF_VERSION) { $env:PLIF_VERSION } else { 'latest' }
$InstallDir = if ($env:PLIF_INSTALL_DIR) { $env:PLIF_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\Plif' }
$BinDir = Join-Path $InstallDir 'bin'
$Headers = @{ 'User-Agent' = 'plif-installer' }

function Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }
function Ok($text) { Write-Host "✓ $text" -ForegroundColor Green }
function Warn($text) { Write-Host "! $text" -ForegroundColor Yellow }
function Fail($text) { throw $text }

function Set-UserPath($dir, [bool]$add) {
  $current = [Environment]::GetEnvironmentVariable('Path', 'User')
  $parts = @()
  if ($current) { $parts = @($current -split ';' | Where-Object { $_ }) }
  if ($add) {
    if ($parts -contains $dir) { return }
    [Environment]::SetEnvironmentVariable('Path', (($parts + $dir) -join ';'), 'User')
  } else {
    [Environment]::SetEnvironmentVariable('Path', (($parts | Where-Object { $_ -ne $dir }) -join ';'), 'User')
  }
}

function Install-Plif {
  Step 'Identificando o sistema'
  $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  switch ($arch) {
    'AMD64' { $archName = 'x86_64' }
    'ARM64' { $archName = 'x86_64'; Warn 'Windows ARM64: vou usar o binário x64, que roda pela emulação do Windows.' }
    default { Fail "arquitetura não suportada: $arch" }
  }
  Ok "Windows $archName (PowerShell $($PSVersionTable.PSVersion))"

  $asset = 'plif-windows-x86_64.zip'

  Step 'Procurando a versão'
  if ($Version -eq 'latest') {
    $tag = (Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $Headers).tag_name
  } else {
    $tag = $Version
  }
  if (-not $tag) { Fail "não encontrei uma release em github.com/$Repo" }
  Ok "versão $tag"

  $base = "https://github.com/$Repo/releases/download/$tag"
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('plif-' + [guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $tmp | Out-Null
  try {
    $zip = Join-Path $tmp $asset
    Step "Baixando $asset"
    Invoke-WebRequest -Uri "$base/$asset" -OutFile $zip -Headers $Headers -UseBasicParsing

    $sums = $null
    try { $sums = (Invoke-WebRequest -Uri "$base/SHA256SUMS" -Headers $Headers -UseBasicParsing).Content } catch { $sums = $null }
    if ($sums) {
      $line = ($sums -split "`n" | Where-Object { $_ -match [regex]::Escape($asset) } | Select-Object -First 1)
      $expected = if ($line) { ($line.Trim() -split '\s+')[0].ToLower() } else { '' }
      $got = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash.ToLower()
      if (-not $expected -or $expected -ne $got) { Fail "a soma SHA-256 não confere para $asset" }
      Ok 'integridade conferida (SHA-256)'
    } else {
      Warn 'esta release não traz SHA256SUMS; a integridade do arquivo não foi conferida'
    }

    Step "Instalando em $InstallDir"
    $extract = Join-Path $tmp 'extract'
    Expand-Archive -Path $zip -DestinationPath $extract -Force
    $exe = Join-Path $extract 'plif.exe'
    if (-not (Test-Path $exe)) { Fail 'o pacote não traz plif.exe' }

    $versionDir = Join-Path $InstallDir $tag
    New-Item -ItemType Directory -Force -Path $versionDir, $BinDir | Out-Null
    $versioned = Join-Path $versionDir 'plif.exe'
    Copy-Item -Force $exe $versioned
    Ok "binário em $versioned"

    $link = Join-Path $BinDir 'plif.exe'
    if (Test-Path $link) { Remove-Item -Force $link }
    try {
      New-Item -ItemType SymbolicLink -Path $link -Target $versioned | Out-Null
      Ok "atalho em $link (link simbólico)"
    } catch {
      Copy-Item -Force $versioned $link
      Ok "atalho em $link (cópia, o Windows não deu permissão para link simbólico)"
    }

    & $link --help | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail 'o plif instalado não executa' }
    Ok 'plif executa'

    Set-UserPath $BinDir $true
    if (-not (($env:Path -split ';') -contains $BinDir)) { $env:Path = "$env:Path;$BinDir" }
    Ok "$BinDir está no PATH do usuário"
    Ok "Plif $tag instalada. Abra um novo terminal e rode: plif --help"
    Write-Host 'Na primeira abertura, a Plif pede o provedor, o modelo e a chave.'
  } finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
  }
}

if ($env:PLIF_UNINSTALL -eq '1') {
  Step 'Removendo a Plif'
  if (Test-Path $InstallDir) { Remove-Item -Recurse -Force $InstallDir }
  Set-UserPath $BinDir $false
  Ok 'Plif removida. Abra um novo terminal.'
} else {
  Install-Plif
}
