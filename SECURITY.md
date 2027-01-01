# Security policy

Please report security problems privately through
[a security advisory](https://github.com/FablePeak/orbitdesk/security/advisories/new),
not in a public issue. Include what you found, how to reproduce it, and which
version or commit you tested.

Fixes go to `main` and into the next release; only the latest release gets them.

The README's [Security](README.md#security) section describes how sessions,
passwords and the web console are protected.

## The Windows service

The service runs as SYSTEM, and it takes its settings, the permanent password
and who may connect among them, from the account that set it up. A program
running in that account can therefore gain the service's rights. Turn the
service on only where you trust what runs there. We plan to close this by
keeping the service's settings where only administrators can write.

A service set up with no person behind it, as when the `.msi` or the installer
is run by SYSTEM (a deployment tool), keeps its settings in SYSTEM's own
profile, which only SYSTEM and administrators can open.

### Computers set up by SYSTEM with the 0.1.x `.msi`

**Concerned:** computers where the `.msi` of 0.1.x was run by SYSTEM: Intune,
Configuration Manager (SCCM), group policy, a scheduled task, or another tool
that runs as a service. `setup.exe` is not affected.

There the service kept its settings in the Default profile
(`C:\Users\Default`), which every account can read and Windows copies into each
new account: the computer's private key, its secret at the server and the check
value of its permanent password. Upgrading moves them, so the computer keeps its
ID and password; `orbitdesk service status` says if they are still where others
can read them. Accounts made meanwhile keep their copy. The same ID does no
harm on that computer, but those accounts, and any other that looked, could read
the key.

If you don't trust every account there, upgrade and then give the computer a new
ID and key, in PowerShell run as administrator:

```powershell
Stop-Service Orbitdesk
$folder = "$env:SystemRoot\System32\config\systemprofile\AppData\Roaming\orbitdesk"
$env:ORBITDESK_CONFIG_DIR = $folder
$orbitdesk = "$env:ProgramFiles\Orbitdesk\orbitdesk.exe"
# Ends a login to an account, which the copies hold too.
& $orbitdesk logout | Out-Host
# Removes the copies: any account's settings that are this computer's.
$uuid = (Get-Content "$folder\config.json" -Raw | ConvertFrom-Json).uuid
Get-Item "$env:SystemDrive\Users\*\AppData\Roaming\orbitdesk\config.json" -Force -ErrorAction SilentlyContinue |
    Where-Object { (Get-Content $_.FullName -Raw | ConvertFrom-Json).uuid -eq $uuid } |
    Remove-Item
# Without this file the program makes a new key, secret and identity.
Remove-Item "$folder\config.json"
# With your own server:
& $orbitdesk --config "wss://remote.example.com" | Out-Host
& $orbitdesk set-password "a new long password" | Out-Host
& $orbitdesk --get-id | Out-Host
Remove-Item Env:ORBITDESK_CONFIG_DIR
Start-Service Orbitdesk
```

Then, in the server's web console, disable the old computer and leave it
disabled, so that a copy somebody took can't sign in as it. (Deleting it would
let such a copy register again, as a computer of its own.) Two-step codes and
trusted devices that were set up on the computer have to be set up again.

## Where a service runs from

The service is set up only from a folder that administrators alone can change,
such as Program Files. One that an earlier version set up from another folder
goes on as before, and Settings says to set it up again. Do that: until then,
the program the service runs is itself not protected.
