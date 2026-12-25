# Rancor: https://github.com/VanitasCaesar1/rancor
#
#   irm https://vanitascaesar1.github.io/rancor/install.ps1 | iex
#
# Fetches the latest release from GitHub, compares it with the SHA-256 GitHub gives for it, and installs it for you only.
# No administrator, no account. Remove it under Settings > Apps > Installed apps.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # Windows PowerShell downloads many times faster without its own bar.
    $say = { param($t, $c = 'Gray') Write-Host "  $t" -ForegroundColor $c }

    Write-Host ''
    Write-Host '   / / /  ' -ForegroundColor DarkYellow -NoNewline
    Write-Host 'RANCOR' -ForegroundColor White
    Write-Host ''

    if ([Environment]::OSVersion.Version.Build -lt 22000) { & $say 'Rancor needs Windows 11.' Red; return }

    $dir = Join-Path ([IO.Path]::GetTempPath()) ('rancor-' + [Guid]::NewGuid().ToString('n'))
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $release = Invoke-RestMethod 'https://api.github.com/repos/VanitasCaesar1/rancor/releases/latest' -Headers @{ Accept = 'application/vnd.github+json' }
        $asset = $release.assets | Where-Object name -eq 'rancor-setup.exe' | Select-Object -First 1
        if (-not $asset -or $asset.digest -notmatch '^sha256:[0-9a-f]{64}$') { throw 'The latest release has no setup file with a checksum.' }

        & $say ('Getting {0}, {1:n1} MB' -f $release.tag_name, ($asset.size / 1MB))
        $null = New-Item -ItemType Directory $dir
        $file = Join-Path $dir 'rancor-setup.exe'
        Invoke-WebRequest $asset.browser_download_url -OutFile $file -UseBasicParsing

        $sum = 'sha256:' + (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($sum -ne $asset.digest) { throw 'The file is not the one that was released. Nothing was installed.' }
        & $say 'Checksum is right'

        $setup = Start-Process $file '--install' -PassThru
        $null = $setup.Handle   # Without this the exit code is lost.
        if (-not $setup.WaitForExit(60000)) { throw 'The setup did not finish.' }
        if ($setup.ExitCode) { throw "The setup ended with $($setup.ExitCode)." }
        & $say 'Done. Watch your taskbar.' DarkYellow
    } catch {
        & $say "That did not work: $($_.Exception.Message)" Red
        & $say 'You can get the setup file here instead: https://github.com/VanitasCaesar1/rancor/releases/latest'
    } finally {
        if (Test-Path $dir) { Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Write-Host ''
}
