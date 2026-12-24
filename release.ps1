# Publish the version in Cargo.toml, for everybody who has Aqualite:  pwsh release.ps1 "What changed"
param([Parameter(Mandatory)][string]$Notes, [switch]$DryRun)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location $PSScriptRoot
$repo = 'Dolev24/aqualite'
$url = "https://github.com/$repo.git"
. .\release.local.ps1 # not in git. Sets $pem, the file with the signing key: without it no copy of Aqualite accepts an update

$version = (Select-String Cargo.toml -Pattern '^version = "(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
if (!$DryRun) {
    if (git status --porcelain) { throw 'Commit or put away the changes first.' }
    if ((git branch --show-current) -ne 'main') { throw 'Publish from main.' }
    $last = gh release view --repo $repo --json tagName --jq .tagName
    if ([version]$version -le [version]$last.TrimStart('v')) { throw "$last is out already. Raise the version in Cargo.toml." }
    # GitHub gets one commit for each version, with the files as they are here
    git fetch -q $url main
    $public = git rev-parse FETCH_HEAD
    if ((git log --format=%T) -notcontains (git rev-parse "$public^{tree}")) { throw 'GitHub has changes that are not in this main. Bring them in first.' }
}

cargo test --locked --target-dir target
cargo build --release --locked --target-dir target
$out = 'target\publish'
New-Item -ItemType Directory -Force $out | Out-Null
$exe = "$out\Aqualite.exe"
Copy-Item target\release\aqualite.exe $exe
Copy-Item third-party.txt $out
Set-Content "$out\version.txt" $version

# what `signed` in src\update.rs checks: the version and the program behind each other
$key = [Security.Cryptography.ECDsa]::Create()
$key.ImportFromPem((Get-Content $pem -Raw))
$data = [Text.Encoding]::ASCII.GetBytes($version) + [IO.File]::ReadAllBytes((Resolve-Path $exe))
[IO.File]::WriteAllBytes("$PWD\$out\Aqualite.sig", $key.SignData([byte[]]$data, 'SHA256'))
if ($DryRun) { "Ready in $out, nothing published."; return }

$commit = git commit-tree 'HEAD^{tree}' -p $public -m "Aqualite $version" -m $Notes
git push -q $url "${commit}:refs/heads/main"
# a draft until every file is there, so nobody gets half a release
gh release create "v$version" $exe "$out\Aqualite.sig" "$out\version.txt" "$out\third-party.txt" --repo $repo --target $commit --title "Aqualite $version" --notes $Notes
"Aqualite $version is out. Every open copy gets it within an hour and starts it the next time it is opened."
