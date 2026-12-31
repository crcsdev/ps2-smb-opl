# PS2 SMB OPL

A **CRCS Std.** (CRCS Studio) tool.

[Português](README.md) · [Documentation](https://crcsdev.github.io/ps2-smb-opl/en.html) · [Download](https://github.com/crcsdev/ps2-smb-opl/releases)

Open-source Rust tool that prepares an SMB server for PlayStation 2 with Open PS2 Loader (OPL). It downloads no games and does not modify the console.

## What it does

- Guided wizard: automatic values, editable before applying.
- Creates `DVD`, `CD`, `ART`, `CFG`, and `VMC` folders.
- On Windows: enables SMB1, creates a non-admin local user and share, and adds firewall rules for the private/local network only.
- Optional write access (wizard asks `[S/n]`, default yes): lets OPL save game settings (`CFG`), virtual memory cards (`VMC`), and covers (`ART`). With write on, the user gets share `Change` plus inherited NTFS `Modify` on the folder; answering no (or `--read-only`) keeps it read-only as before.
- Detects the computer IP, suggests a free static IP for the PS2, and prints the exact OPL settings.
- Organizes ISO images by game code (`SLUS_213.76.Black.iso`), reading the code from the file name or from `SYSTEM.CNF` inside the ISO. It never guesses a code.
- Installs cover art into `ART` as `CODE_COV.jpg`.
- Tests ports 445/139 and diagnoses OPL errors 300 and 301.

## Download and use (Windows)

1. Download `ps2-smb-opl-windows-x86_64.exe` from [Releases](https://github.com/crcsdev/ps2-smb-opl/releases).
2. Run it. Enter keeps each suggested value; type a different value to edit folder, share, user, password, and IPs.
3. Confirm to apply. Windows asks for administrator permission once.
4. Copy games to `C:\PS2SMB\DVD` (or `CD`) and run `ps2-smb-opl organize` to rename by code.
5. On the PS2, open OPL → Settings → Network Settings and copy the values printed by the tool. Save, set the ETH device to Auto, and refresh the ETH list.

Suggested defaults: folder `C:\PS2SMB`, share `PS2SMB`, user `PS2`, password `ps2`. All editable.

## Command line

```text
ps2-smb-opl                 guided wizard
ps2-smb-opl setup --yes     apply with defaults (or options below)
ps2-smb-opl config          exact OPL settings
ps2-smb-opl organize        organize ISOs into DVD/CD by code
ps2-smb-opl cover SLUS_213.76 cover.jpg
ps2-smb-opl test            test ports and folders
ps2-smb-opl diagnose 301    explain error 300/301
```

Options: `--root`, `--share`, `--user`, `--password`, `--server-ip`, `--ps2-ip`, `--gateway`, `--en`, `--dry-run`, `--write` (default), `--read-only`.

## Linux and macOS

The same code builds for Linux and macOS. On Linux it creates the folders and generates `samba-ps2.conf.txt` with the Samba block, user, and firewall steps to apply with `sudo`. On macOS it creates the folders and prints the settings; modern macOS may not serve SMB1, which OPL requires — an operating-system limitation.

Build from source:

```bash
cargo build --release
cargo test
```

## Security

SMB1 is an old protocol and unsafe outside the home. Use it only on the local network, with the computer and PS2 on the same router. Never expose ports 139/445 to the internet or forward them on the router. The created user is not an administrator. Write access (default, editable in the wizard or with `--read-only`) applies only to the PS2 folder and only on the local network: any device on the network that knows the user/password can change/delete files in that folder, so never expose the ports on the router and change the default password if other people share the network. Games and cover art are the user's responsibility; the tool downloads neither.

## Common errors

- **300** — server unreachable: cable/router, IPs, sleeping computer.
- **301** — share/login refused: mismatched share, user, or password; passwordless `GUEST` is often refused by Windows; SMB1 disabled.

## License

MIT. See [LICENSE](LICENSE).
