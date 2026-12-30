# Instala o actualiza uBlock Origin Lite. Sus filtros solo cambian con la version de la extension:
# si caduca, YouTube muestra anuncios o deja los videos congelados.
param([string]$Extensiones = "$PSScriptRoot\..\target\release\extensiones")
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (Get-Process brandino -ErrorAction SilentlyContinue) { throw 'Cierra Brandino antes de actualizar.' }

$version = Invoke-RestMethod 'https://api.github.com/repos/uBlockOrigin/uBOL-home/releases/latest'
$archivo = $version.assets | Where-Object name -like '*.chromium.zip'
$tmp = Join-Path ([IO.Path]::GetTempPath()) "ubol-$([guid]::NewGuid())"
New-Item -ItemType Directory $tmp, $Extensiones -Force | Out-Null
try {
    Invoke-WebRequest $archivo.browser_download_url -OutFile "$tmp\ubol.zip" -UseBasicParsing
    if ("sha256:$((Get-FileHash "$tmp\ubol.zip").Hash)" -ne $archivo.digest) { throw 'El SHA-256 de la descarga no coincide.' }
    Expand-Archive "$tmp\ubol.zip" "$tmp\ubol"
    if (-not (Test-Path "$tmp\ubol\manifest.json")) { throw 'La descarga no contiene la extension.' }
    # Misma ruta = mismo id de extension: conserva los ajustes del usuario.
    if (Test-Path "$Extensiones\ubol") { Remove-Item "$Extensiones\ubol" -Recurse -Force }
    Move-Item "$tmp\ubol" "$Extensiones\ubol"
} finally { Remove-Item $tmp -Recurse -Force }
"uBlock Origin Lite $($version.tag_name) instalado. Abre Brandino."
