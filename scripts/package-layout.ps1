# Single source for the layout of a runnable Windows package, shared by the
# nightly archive, the installer build and the app update archive check.
# Dot-source this file instead of repeating the list. Paths are relative to the
# app directory and written with forward slashes, matching zip entry names.

$PackageLayoutAppRoot = 'Genshin-Go'

$PackageLayoutRequiredFiles = [ordered]@{
    Launcher        = 'Genshin-Go.exe'
    Bytecode        = 'nsh/bundle.nshc'
    AppManifest     = 'nsh/app.json'
    UpdaterManifest = 'nsh/assets/nsh-updater.json'
    Icon            = 'nsh/icon.ico'
    Agent           = 'GenshinGoAgent/GenshinGoAgent.dll'
}

# Zip-style entry path for a file below the app directory.
function Get-PackageEntryPath([string]$RelativePath) {
    return "$PackageLayoutAppRoot/$($RelativePath.Replace('\', '/'))"
}
