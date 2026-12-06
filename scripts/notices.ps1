# Writes assets\THIRD_PARTY_NOTICES.txt: every crate that goes into the exe, with the licence and
# copyright text it ships. The file is built into the exe, because an update replaces only the exe, so
# run this after changing a dependency. release.ps1 fails if the file is out of date.
#   powershell -ExecutionPolicy Bypass -File scripts\notices.ps1 [-OutFile <path>]
param([string]$OutFile)
$ErrorActionPreference = 'Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
if (-not $OutFile) { $OutFile = Join-Path $root 'assets\THIRD_PARTY_NOTICES.txt' }

Push-Location $root
try {
    $metadata = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
}
finally { Pop-Location }

$nodes = @{}
foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }
$normal = @{}
$pending = New-Object System.Collections.Queue
$pending.Enqueue($metadata.resolve.root)
while ($pending.Count) {
    $id = $pending.Dequeue()
    if ($normal[$id]) { continue }
    $normal[$id] = $true
    foreach ($dependency in $nodes[$id].deps) {
        if ($dependency.dep_kinds | Where-Object { -not $_.kind }) { $pending.Enqueue($dependency.pkg) }
    }
}

# Many crates ship the same text, so each text is printed once, under every crate that uses it.
$texts = [ordered]@{}
$list = @()
$crates = $metadata.packages | Where-Object { $normal[$_.id] -and $_.id -ne $metadata.resolve.root } | Sort-Object name, version
foreach ($crate in $crates) {
    $name = "$($crate.name) $($crate.version)"
    $list += "$name`: $($crate.license)"
    $folder = Split-Path -Parent $crate.manifest_path
    $files = Get-ChildItem $folder -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)' } | Sort-Object Name
    # Where a crate offers MIT or Apache, MIT is the one taken, so only its text is needed.
    if ($crate.license -match '\bMIT\b' -and $crate.license -notmatch '\bAND\b' -and ($files | Where-Object { $_.Name -match 'MIT' })) {
        $files = $files | Where-Object { $_.Name -notmatch 'APACHE|ZLIB' }
    }
    foreach ($file in $files) {
        $text = ([IO.File]::ReadAllText($file.FullName) -replace "`r`n", "`n").Trim()
        if (-not $texts.Contains($text)) { $texts[$text] = New-Object System.Collections.Generic.List[string] }
        if (-not $texts[$text].Contains($name)) { $texts[$text].Add($name) }
    }
}

$out = New-Object System.Text.StringBuilder
[void]$out.Append("This app uses these open source crates, under these licences:`n`n")
[void]$out.Append(($list -join "`n") + "`n")
foreach ($text in $texts.Keys) {
    [void]$out.Append("`n------------------------------------------------------------------------`n")
    [void]$out.Append("Used by: " + ($texts[$text] -join ', ') + "`n`n")
    [void]$out.Append($text + "`n")
}

# The UI fonts are embedded in the exe, so their licences ship with it too.
foreach ($font in @(
    @{ Name = 'Figtree'; File = 'OFL-Figtree.txt' },
    @{ Name = 'Bricolage Grotesque'; File = 'OFL-BricolageGrotesque.txt' },
    @{ Name = 'Barlow Condensed'; File = 'OFL-BarlowCondensed.txt' }
)) {
    $path = Join-Path $root "assets\fonts\$($font.File)"
    $text = ([IO.File]::ReadAllText($path) -replace "`r`n", "`n").Trim()
    [void]$out.Append("`n------------------------------------------------------------------------`n")
    [void]$out.Append("Used by: DayShift Resolver (embedded font: $($font.Name))`n`n")
    [void]$out.Append($text + "`n")
}
New-Item -ItemType Directory -Force (Split-Path -Parent $OutFile) | Out-Null
[IO.File]::WriteAllText($OutFile, $out.ToString(), (New-Object Text.UTF8Encoding $false))
"{0}: {1} crates, {2:N0} KB" -f $OutFile, $list.Count, ((Get-Item $OutFile).Length / 1KB)
