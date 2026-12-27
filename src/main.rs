//! ps2-smb-opl — guided SMB setup for PlayStation 2 + Open PS2 Loader.
//!
//! No external crates: the binary stays small and auditable.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

pub const FOLDERS: [&str; 5] = ["DVD", "CD", "ART", "CFG", "VMC"];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub root: PathBuf,
    pub share: String,
    pub user: String,
    pub password: String,
    pub server_ip: Ipv4Addr,
    pub ps2_ip: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub lang_en: bool,
    /// Allow the PS2 to write (OPL game settings in CFG, VMC, ART).
    pub write: bool,
}

impl Config {
    pub fn defaults() -> Self {
        let server_ip = detect_local_ipv4().unwrap_or(Ipv4Addr::new(192, 168, 1, 10));
        Self::from_server_ip(server_ip)
    }
    pub fn from_server_ip(server_ip: Ipv4Addr) -> Self {
        let o = server_ip.octets();
        let gateway = Ipv4Addr::new(o[0], o[1], o[2], 1);
        let mut last = 200u8;
        if o[3] == last {
            last = 201;
        }
        Self {
            root: default_root(),
            share: "PS2SMB".into(),
            user: "PS2".into(),
            password: "ps2".into(),
            server_ip,
            ps2_ip: Ipv4Addr::new(o[0], o[1], o[2], last),
            gateway,
            lang_en: false,
            write: true, // wizard asks [S/n]; OPL needs write to save settings/VMC
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.share.is_empty()
            || self.share.chars().any(|c| "\\/:*?\"<>| ".contains(c))
            || self.share.len() > 32
        {
            return Err("share inválido / invalid share name".into());
        }
        if self.user.is_empty() || self.user.chars().any(|c| "\\/:*?\"<>|[];|=,+*?<>@ ".contains(c)) {
            return Err("usuário inválido / invalid user name".into());
        }
        if self.password.is_empty() || self.password.contains(['"', '\'', ';', '\n', '\r']) {
            return Err("senha inválida / invalid password".into());
        }
        if self.server_ip == self.ps2_ip {
            return Err("IP do PS2 igual ao do servidor / PS2 IP equals server IP".into());
        }
        Ok(())
    }
}

pub fn default_root() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\PS2SMB")
    } else if let Some(home) = env::var_os("HOME") {
        PathBuf::from(home).join("PS2SMB")
    } else {
        PathBuf::from("PS2SMB")
    }
}

pub fn detect_local_ipv4() -> Option<Ipv4Addr> {
    // UDP "connect" selects a route/interface without sending a packet.
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

pub fn suggest_ps2_ip(server: Ipv4Addr) -> Ipv4Addr {
    Config::from_server_ip(server).ps2_ip
}

pub fn create_folders(root: &Path) -> io::Result<Vec<PathBuf>> {
    fs::create_dir_all(root)?;
    let mut made = Vec::new();
    for f in FOLDERS {
        let p = root.join(f);
        fs::create_dir_all(&p)?;
        made.push(p);
    }
    Ok(made)
}

/// Extract a game code such as SLUS_213.76 from arbitrary text.
pub fn extract_game_code(text: &str) -> Option<String> {
    let up = text.to_ascii_uppercase().replace('-', "_");
    let b = up.as_bytes();
    // XXXX_NNN.NN  (4 letters, underscore, 3 digits, dot, 2 digits)
    if b.len() < 11 {
        return None;
    }
    for i in 0..=b.len() - 11 {
        let w = &b[i..i + 11];
        if w[0..4].iter().all(|c| c.is_ascii_uppercase())
            && w[4] == b'_'
            && w[5..8].iter().all(|c| c.is_ascii_digit())
            && w[8] == b'.'
            && w[9..11].iter().all(|c| c.is_ascii_digit())
        {
            return Some(String::from_utf8_lossy(w).into_owned());
        }
    }
    None
}

pub fn sanitize_title(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { ' ' } else { c })
        .collect();
    // Drop a leading code if present in the title part.
    if let Some(code) = extract_game_code(&s) {
        if let Some(pos) = s.to_ascii_uppercase().find(&code) {
            if pos <= 1 {
                s = s[pos + code.len()..].to_string();
            }
        }
    }
    let s = s.trim_matches(|c: char| c == '.' || c == '-' || c == '_' || c.is_whitespace());
    let mut out = String::new();
    let mut last_space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    let out = out.trim().to_string();
    // OPL displays titles up to 32 characters.
    out.chars().take(32).collect::<String>().trim().to_string()
}

pub fn iso_file_name(code: &str, title: &str) -> String {
    let t = sanitize_title(title);
    if t.is_empty() {
        format!("{code}.Game.iso")
    } else {
        format!("{code}.{t}.iso")
    }
}

pub fn cover_file_name(code: &str) -> String {
    format!("{code}_COV.jpg")
}

/// Read SYSTEM.CNF from an ISO9660 image and return the boot code.
pub fn game_code_from_iso(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut sector = [0u8; 2048];
    // Primary Volume Descriptor is sector 16; root dir record at offset 156.
    f.seek(SeekFrom::Start(16 * 2048)).ok()?;
    f.read_exact(&mut sector).ok()?;
    if &sector[1..6] != b"CD001" {
        return None;
    }
    let root = &sector[156..156 + 34];
    let root_lba = u32::from_le_bytes(root[2..6].try_into().ok()?) as u64;
    let root_size = u32::from_le_bytes(root[10..14].try_into().ok()?) as usize;
    let mut dir = vec![0u8; root_size.min(2048 * 64)];
    f.seek(SeekFrom::Start(root_lba * 2048)).ok()?;
    f.read_exact(&mut dir).ok()?;
    let mut off = 0usize;
    while off < dir.len() {
        let len = dir[off] as usize;
        if len == 0 {
            // Pad to next sector.
            off = (off / 2048 + 1) * 2048;
            continue;
        }
        if off + len > dir.len() || len < 34 {
            break;
        }
        let rec = &dir[off..off + len];
        let name_len = rec[32] as usize;
        if 33 + name_len <= rec.len() {
            let name = String::from_utf8_lossy(&rec[33..33 + name_len]).to_ascii_uppercase();
            if name.starts_with("SYSTEM.CNF") {
                let lba = u32::from_le_bytes(rec[2..6].try_into().ok()?) as u64;
                let size = u32::from_le_bytes(rec[10..14].try_into().ok()?) as usize;
                let mut buf = vec![0u8; size.min(65536)];
                f.seek(SeekFrom::Start(lba * 2048)).ok()?;
                f.read_exact(&mut buf).ok()?;
                return extract_game_code(&String::from_utf8_lossy(&buf));
            }
        }
        off += len;
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organized {
    pub from: PathBuf,
    pub to: PathBuf,
    pub code: String,
}

pub fn organize_isos(root: &Path, copy: bool, dry_run: bool) -> io::Result<Vec<Organized>> {
    create_folders(root)?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    for dir in [root.to_path_buf(), root.join("DVD"), root.join("CD")] {
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file()
                    && p.extension()
                        .map(|x| x.eq_ignore_ascii_case("iso"))
                        .unwrap_or(false)
                {
                    candidates.push(p);
                }
            }
        }
    }
    candidates.sort();
    let mut done = Vec::new();
    let mut used: BTreeSet<PathBuf> = BTreeSet::new();
    for from in candidates {
        let stem = from
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let code = match extract_game_code(&stem).or_else(|| game_code_from_iso(&from)) {
            Some(c) => c,
            None => continue, // never guess a code
        };
        let title = sanitize_title(&stem);
        let size = fs::metadata(&from).map(|m| m.len()).unwrap_or(0);
        let folder = if size > 700 * 1024 * 1024 { "DVD" } else { "CD" };
        // A file already in DVD stays in DVD even if small (split/trimmed images).
        let folder = if from.parent() == Some(root.join("DVD").as_path()) {
            "DVD"
        } else {
            folder
        };
        let mut to = root.join(folder).join(iso_file_name(&code, &title));
        if to == from {
            continue;
        }
        let mut n = 2;
        while (to.exists() && to != from) || used.contains(&to) {
            to = root
                .join(folder)
                .join(format!("{code}.{} ({n}).iso", sanitize_title(&title)));
            n += 1;
        }
        used.insert(to.clone());
        if !dry_run {
            if copy {
                fs::copy(&from, &to)?;
            } else {
                match fs::rename(&from, &to) {
                    Ok(()) => {}
                    Err(_) => {
                        fs::copy(&from, &to)?;
                        fs::remove_file(&from)?;
                    }
                }
            }
        }
        done.push(Organized { from, to, code });
    }
    Ok(done)
}

pub fn opl_config_text(c: &Config) -> String {
    if c.lang_en {
        format!(
            "OPL > Settings > Network Settings\n\
             PS2: IP {ps2}  Mask 255.255.255.0  Gateway {gw}  DNS {gw}  DHCP off (static)\n\
             SMB Server: Address Type IP  Address {srv}  Port 445  Share {share}  User {user}  Password {pw}\n\
             Save, set ETH device to Auto (or Manual), then start/refresh the ETH game list.\n\
             Games: DVD images in {dvd}, CD images in {cd}, covers in {art} as CODE_COV.jpg\n\
             Write access: {write_en} (needed for OPL to save game settings in CFG and virtual memory cards in VMC).\n\
             Security: SMB1 is old. Local network only; never expose or forward ports 139/445 on the router.\n",
            ps2 = c.ps2_ip,
            gw = c.gateway,
            srv = c.server_ip,
            share = c.share,
            user = c.user,
            pw = c.password,
            dvd = c.root.join("DVD").display(),
            cd = c.root.join("CD").display(),
            art = c.root.join("ART").display(),
            write_en = if c.write { "enabled" } else { "disabled (read-only)" },
        )
    } else {
        format!(
            "OPL > Settings > Network Settings\n\
             PS2: IP {ps2}  Máscara 255.255.255.0  Gateway {gw}  DNS {gw}  DHCP desligado (estático)\n\
             SMB Server: Address Type IP  Address {srv}  Port 445  Share {share}  User {user}  Password {pw}\n\
             Salve, deixe o dispositivo ETH em Auto (ou Manual) e inicie/atualize a lista ETH.\n\
             Jogos: imagens de DVD em {dvd}, de CD em {cd}, capas em {art} como CODIGO_COV.jpg\n\
             Escrita: {write_pt} (necessária para o OPL salvar configurações dos jogos em CFG e memory cards virtuais em VMC).\n\
             Segurança: SMB1 é antigo. Só rede local; nunca exponha nem redirecione as portas 139/445 no roteador.\n",
            ps2 = c.ps2_ip,
            gw = c.gateway,
            srv = c.server_ip,
            share = c.share,
            user = c.user,
            pw = c.password,
            dvd = c.root.join("DVD").display(),
            cd = c.root.join("CD").display(),
            art = c.root.join("ART").display(),
            write_pt = if c.write { "permitida" } else { "desativada (somente leitura)" }
        )
    }
}

pub fn diagnose(code: &str, lang_en: bool) -> String {
    match (code.trim(), lang_en) {
        ("300", false) => "Erro 300: o OPL não alcançou o servidor. Confira cabo/roteador (mesma rede), IP do servidor, IP estático do PS2, máscara/gateway e se o computador está ligado sem suspender.".into(),
        ("300", true) => "Error 300: OPL could not reach the server. Check cable/router (same network), server IP, static PS2 IP, mask/gateway, and that the computer is awake.".into(),
        ("301", false) => "Erro 301: o servidor respondeu, mas o login/compartilhamento falhou. Confira Share, User e Password exatamente como gerados (GUEST sem senha costuma ser recusado pelo Windows), SMB1 ligado e permissão de leitura da pasta.".into(),
        ("301", true) => "Error 301: the server answered but share/login failed. Check Share, User and Password exactly as generated (passwordless GUEST is often refused by Windows), SMB1 enabled, and folder read permission.".into(),
        (_, false) => "Código não reconhecido. Erros comuns: 300 = servidor inalcançável; 301 = login/compartilhamento recusado. Rode: ps2-smb-opl test".into(),
        (_, true) => "Unknown code. Common errors: 300 = server unreachable; 301 = share/login refused. Run: ps2-smb-opl test".into(),
    }
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub fn windows_setup_script(c: &Config) -> String {
    // Write: share Change + NTFS Modify (inherited) so OPL can save CFG/VMC.
    // Read-only: share Read + NTFS Read. /grant:r replaces any previous grant,
    // so re-running with the other option really downgrades/upgrades access.
    let (share_right, share_param, ntfs) = if c.write {
        ("Change", "ChangeAccess", "M")
    } else {
        ("Read", "ReadAccess", "R")
    };
    format!(
        r#"$ErrorActionPreference='Stop'
$root={root}; $share={share}; $user={user}; $pw={pw}
New-Item -ItemType Directory -Force -Path $root | Out-Null
foreach($d in 'DVD','CD','ART','CFG','VMC'){{ New-Item -ItemType Directory -Force -Path (Join-Path $root $d) | Out-Null }}
try {{ Enable-WindowsOptionalFeature -Online -FeatureName SMB1Protocol -All -NoRestart | Out-Null }} catch {{ Write-Warning $_ }}
try {{ Set-SmbServerConfiguration -EnableSMB1Protocol $true -Force }} catch {{ Write-Warning $_ }}
$sec=ConvertTo-SecureString $pw -AsPlainText -Force
if(Get-LocalUser -Name $user -ErrorAction SilentlyContinue){{ Set-LocalUser -Name $user -Password $sec -PasswordNeverExpires $true; Enable-LocalUser -Name $user }}
else {{ New-LocalUser -Name $user -Password $sec -PasswordNeverExpires -AccountNeverExpires -Description 'PS2 OPL SMB (local network only)' | Out-Null }}
if(Get-SmbShare -Name $share -ErrorAction SilentlyContinue){{ Grant-SmbShareAccess -Name $share -AccountName $user -AccessRight {share_right} -Force | Out-Null }}
else {{ New-SmbShare -Name $share -Path $root -{share_param} $user -Description 'PS2 OPL games (local network only)' | Out-Null }}
& icacls $root /grant:r "$user`:(OI)(CI){ntfs}" /T /Q | Out-Null
foreach($r in @(
  @{{Name='PS2 SMB OPL TCP';Proto='TCP';Ports=@(139,445)}},
  @{{Name='PS2 SMB OPL UDP';Proto='UDP';Ports=@(137,138)}}
)) {{
  Get-NetFirewallRule -DisplayName $r.Name -ErrorAction SilentlyContinue | Remove-NetFirewallRule -ErrorAction SilentlyContinue
  New-NetFirewallRule -DisplayName $r.Name -Direction Inbound -Action Allow -Protocol $r.Proto -LocalPort $r.Ports -Profile Private -RemoteAddress LocalSubnet | Out-Null
}}
Write-Host 'OK'
"#,
        root = ps_quote(&c.root.to_string_lossy()),
        share = ps_quote(&c.share),
        user = ps_quote(&c.user),
        pw = ps_quote(&c.password),
        share_right = share_right,
        share_param = share_param,
        ntfs = ntfs,
    )
}

pub fn linux_setup_text(c: &Config) -> String {
    let read_only = if c.write { "no" } else { "yes" };
    format!(
        "# Samba (Linux) — adicione ao /etc/samba/smb.conf e reinicie o smbd:\n\
         # [global] deve permitir SMB1 apenas na rede local:  server min protocol = NT1\n\
         [{share}]\n   path = {root}\n   read only = {read_only}\n   guest ok = no\n   valid users = {user}\n   browseable = yes\n\
         # Usuário:  sudo useradd -M -s /usr/sbin/nologin {user} && sudo smbpasswd -a {user}\n\
         # Escrita (CFG/VMC): {write_note}\n\
         # Firewall (ufw):  sudo ufw allow from {net}/24 to any port 139,445 proto tcp\n\
         #                  sudo ufw allow from {net}/24 to any port 137,138 proto udp\n",
        share = c.share,
        root = c.root.display(),
        user = c.user,
        net = {
            let o = c.server_ip.octets();
            format!("{}.{}.{}", o[0], o[1], o[2])
        },
        read_only = read_only,
        write_note = if c.write {
            format!("permitida; garanta dono/gravação na pasta: sudo chown -R {} {}", c.user, c.root.display())
        } else {
            "desativada (somente leitura)".to_string()
        }
    )
}

fn run(cmd: &mut Command) -> io::Result<std::process::Output> {
    cmd.output()
}

#[cfg(windows)]
fn is_admin() -> bool {
    Command::new("net")
        .args(["session"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn setup(c: &Config, dry_run: bool) -> Result<(), String> {
    c.validate()?;
    create_folders(&c.root).map_err(|e| e.to_string())?;
    let readme = c.root.join("LEIA-ME-OPL.txt");
    let _ = fs::write(&readme, opl_config_text(c));
    if dry_run {
        println!("[dry-run] pastas em {}", c.root.display());
        if cfg!(windows) {
            println!("{}", windows_setup_script(c));
        } else {
            println!("{}", linux_setup_text(c));
        }
        println!("{}", opl_config_text(c));
        return Ok(());
    }
    if cfg!(windows) {
        #[cfg(windows)]
        {
            if !is_admin() {
                // Relaunch elevated with the same arguments.
                let exe = env::current_exe().map_err(|e| e.to_string())?;
                let args = format!(
                    "setup --yes --root \"{}\" --share {} --user {} --password {} --server-ip {} --ps2-ip {} --gateway {} {}",
                    c.root.display(), c.share, c.user, c.password, c.server_ip, c.ps2_ip, c.gateway,
                    if c.write { "--write" } else { "--read-only" }
                );
                let ps = format!(
                    "Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -Wait",
                    exe.display(),
                    args.replace('\'', "''")
                );
                let out = run(Command::new("powershell")
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]))
                .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err("elevação recusada ou falhou / elevation refused or failed".into());
                }
                println!("{}", opl_config_text(c));
                return Ok(());
            }
        }
        let script = c.root.join(".ps2-smb-opl-setup.ps1");
        fs::write(&script, windows_setup_script(c)).map_err(|e| e.to_string())?;
        let out = run(Command::new("powershell").args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script.to_string_lossy(),
        ]))
        .map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&script);
        print!("{}", String::from_utf8_lossy(&out.stdout));
        eprint!("{}", String::from_utf8_lossy(&out.stderr));
        if !out.status.success() {
            return Err("setup do Windows falhou / Windows setup failed".into());
        }
    } else {
        // Linux/macOS: folders are created; Samba/share steps are printed and
        // also saved, because they need root and distro-specific services.
        // macOS note: modern macOS may not serve SMB1, which OPL requires.
        let txt = linux_setup_text(c);
        let _ = fs::write(c.root.join("samba-ps2.conf.txt"), &txt);
        println!("{txt}");
        if cfg!(target_os = "macos") {
            println!("Nota: macOS moderno pode não servir SMB1, exigido pelo OPL. / Note: modern macOS may not serve SMB1, which OPL requires.");
        }
    }
    println!("{}", opl_config_text(c));
    Ok(())
}

fn test_connection(c: &Config) -> bool {
    let mut ok = true;
    for port in [445u16, 139] {
        let addr = SocketAddr::from((c.server_ip, port));
        match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
            Ok(_) => println!("OK  {}:{} responde / reachable", c.server_ip, port),
            Err(e) => {
                ok = false;
                println!("FALHA {}:{} ({e})", c.server_ip, port);
            }
        }
    }
    for f in FOLDERS {
        let p = c.root.join(f);
        if p.is_dir() {
            println!("OK  pasta {}", p.display());
        } else {
            ok = false;
            println!("FALHA pasta ausente {}", p.display());
        }
    }
    if !ok {
        println!("{}", diagnose("300", c.lang_en));
        println!("{}", diagnose("301", c.lang_en));
    }
    ok
}

fn prompt(label: &str, default: &str) -> String {
    print!("{label} [{default}]: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_ok() {
        let v = line.trim();
        if !v.is_empty() {
            return v.to_string();
        }
    }
    default.to_string()
}

pub fn parse_yes_no(input: &str, default: bool) -> bool {
    match input.trim().to_ascii_lowercase().as_str() {
        "" => default,
        "s" | "sim" | "y" | "yes" => true,
        "n" | "nao" | "não" | "no" => false,
        _ => default,
    }
}

fn wizard(mut c: Config) -> Result<(), String> {
    println!("PS2 SMB OPL {VERSION}");
    println!("Enter mantém o valor sugerido. / Press Enter to keep the suggested value.\n");
    c.root = PathBuf::from(prompt("Pasta / Folder", &c.root.to_string_lossy()));
    c.share = prompt("Share", &c.share);
    c.user = prompt("User", &c.user);
    c.password = prompt("Password", &c.password);
    if let Ok(ip) = prompt("IP do servidor / Server IP", &c.server_ip.to_string()).parse() {
        c.server_ip = ip;
    }
    if let Ok(ip) = prompt("IP do PS2 / PS2 IP", &c.ps2_ip.to_string()).parse() {
        c.ps2_ip = ip;
    }
    if let Ok(ip) = prompt("Gateway", &c.gateway.to_string()).parse() {
        c.gateway = ip;
    }
    let write_default = if c.write { "S" } else { "n" };
    let answer = prompt(
        "Permitir que o PS2 salve configurações e VMC (escrita)? / Allow the PS2 to save settings and VMC (write)? (S/n)",
        write_default,
    );
    c.write = parse_yes_no(&answer, c.write);
    if c.write {
        println!("Escrita permitida só na rede local. SMB1 é antigo: nunca exponha/redirecione 139/445 no roteador. / Write allowed on the local network only. SMB1 is old: never expose/forward 139/445 on the router.");
    }
    println!("\n{}", opl_config_text(&c));
    let go = prompt("Aplicar agora? / Apply now? (s/n)", "s");
    if go.eq_ignore_ascii_case("s") || go.eq_ignore_ascii_case("y") {
        setup(&c, false)?;
        let _ = organize_isos(&c.root, false, false);
        test_connection(&c);
    }
    Ok(())
}

fn usage() {
    println!(
        "ps2-smb-opl {VERSION}\n\n\
         Uso / Usage:\n\
         \x20 ps2-smb-opl                 assistente guiado / guided wizard (um clique)\n\
         \x20 ps2-smb-opl setup [--yes]   cria pastas, share, usuário, SMB1 e firewall\n\
         \x20 ps2-smb-opl config          mostra a configuração exata do OPL\n\
         \x20 ps2-smb-opl organize [--copy] [--dry-run]  organiza ISOs por código em DVD/CD\n\
         \x20 ps2-smb-opl cover <CODIGO> <capa.jpg>     instala capa em ART como CODIGO_COV.jpg\n\
         \x20 ps2-smb-opl test            testa portas 445/139 e pastas\n\
         \x20 ps2-smb-opl diagnose <300|301>\n\n\
         Opções / Options: --root <pasta> --share <nome> --user <nome> --password <senha>\n\
         \x20 --server-ip <ip> --ps2-ip <ip> --gateway <ip> --en --dry-run\n\
         \x20 --write (padrão: OPL salva CFG/VMC) | --read-only (somente leitura)\n\n\
         Segurança: SMB1 é antigo. Use só na rede local; nunca exponha 139/445 na internet."
    );
}

fn parse_args(args: &[String]) -> (String, Vec<String>, Config, bool, bool) {
    let mut c = Config::defaults();
    let mut cmd = String::new();
    let mut rest = Vec::new();
    let mut dry = false;
    let mut server_explicit = false;
    let mut ps2_explicit = false;
    let mut gateway_explicit = false;
    let mut copy = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let take = |i: &mut usize| -> Option<String> {
            *i += 1;
            args.get(*i).cloned()
        };
        match a.as_str() {
            "--root" => {
                if let Some(v) = take(&mut i) {
                    c.root = PathBuf::from(v);
                }
            }
            "--share" => {
                if let Some(v) = take(&mut i) {
                    c.share = v;
                }
            }
            "--user" => {
                if let Some(v) = take(&mut i) {
                    c.user = v;
                }
            }
            "--password" => {
                if let Some(v) = take(&mut i) {
                    c.password = v;
                }
            }
            "--server-ip" => {
                if let Some(v) = take(&mut i) {
                    if let Ok(ip) = v.parse() {
                        c.server_ip = ip;
                        server_explicit = true;
                    }
                }
            }
            "--ps2-ip" => {
                if let Some(v) = take(&mut i) {
                    if let Ok(ip) = v.parse() {
                        c.ps2_ip = ip;
                        ps2_explicit = true;
                    }
                }
            }
            "--gateway" => {
                if let Some(v) = take(&mut i) {
                    if let Ok(ip) = v.parse() {
                        c.gateway = ip;
                        gateway_explicit = true;
                    }
                }
            }
            "--en" => c.lang_en = true,
            "--write" => c.write = true,
            "--read-only" => c.write = false,
            "--dry-run" => dry = true,
            "--copy" => copy = true,
            "--yes" => {}
            _ if cmd.is_empty() && !a.starts_with('-') => cmd = a.clone(),
            _ => rest.push(a.clone()),
        }
        i += 1;
    }
    if server_explicit && (!ps2_explicit || !gateway_explicit) {
        let derived = Config::from_server_ip(c.server_ip);
        if !ps2_explicit { c.ps2_ip = derived.ps2_ip; }
        if !gateway_explicit { c.gateway = derived.gateway; }
    }
    (cmd, rest, c, dry, copy)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help" || a == "help") {
        usage();
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("ps2-smb-opl {VERSION}");
        return ExitCode::SUCCESS;
    }
    let (cmd, rest, c, dry, copy) = parse_args(&args);
    let result: Result<(), String> = match cmd.as_str() {
        "" => wizard(c),
        "setup" => setup(&c, dry),
        "config" => {
            println!("{}", opl_config_text(&c));
            Ok(())
        }
        "organize" => organize_isos(&c.root, copy, dry)
            .map(|items| {
                if items.is_empty() {
                    println!("Nenhum ISO para organizar / No ISO to organize.");
                }
                for it in items {
                    println!("{} -> {}", it.from.display(), it.to.display());
                }
            })
            .map_err(|e| e.to_string()),
        "cover" => (|| {
            if rest.len() < 2 {
                return Err("uso: cover <CODIGO> <capa.jpg>".into());
            }
            let code = extract_game_code(&rest[0]).ok_or("código inválido / invalid code")?;
            create_folders(&c.root).map_err(|e| e.to_string())?;
            let dest = c.root.join("ART").join(cover_file_name(&code));
            fs::copy(&rest[1], &dest).map_err(|e| e.to_string())?;
            println!("{}", dest.display());
            Ok(())
        })(),
        "test" => {
            if test_connection(&c) {
                Ok(())
            } else {
                Err("teste falhou / test failed".into())
            }
        }
        "diagnose" => {
            println!("{}", diagnose(rest.first().map(|s| s.as_str()).unwrap_or(""), c.lang_en));
            Ok(())
        }
        other => Err(format!("comando desconhecido / unknown command: {other}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erro: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = env::temp_dir().join(format!("ps2-smb-opl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn folders_created() {
        let root = tmp("folders");
        create_folders(&root).unwrap();
        for f in FOLDERS {
            assert!(root.join(f).is_dir(), "{f}");
        }
    }

    #[test]
    fn code_extraction_and_iso_name() {
        assert_eq!(extract_game_code("black slus_213.76.iso").unwrap(), "SLUS_213.76");
        assert_eq!(extract_game_code("BOOT2 = cdrom0:\\SLES_549.38;1").unwrap(), "SLES_549.38");
        assert_eq!(iso_file_name("SLUS_213.76", "Black"), "SLUS_213.76.Black.iso");
        assert_eq!(cover_file_name("SLUS_213.76"), "SLUS_213.76_COV.jpg");
        assert!(sanitize_title("a/b:c").chars().all(|c| !"\\/:*?\"<>|".contains(c)));
    }

    #[test]
    fn config_generated_exact() {
        let mut c = Config::from_server_ip(Ipv4Addr::new(192, 168, 18, 114));
        c.root = PathBuf::from(r"C:\PS2SMB");
        let t = opl_config_text(&c);
        assert!(t.contains("192.168.18.200"));
        assert!(t.contains("Address 192.168.18.114"));
        assert!(t.contains("Share PS2SMB"));
        assert!(t.contains("User PS2"));
        assert!(t.contains("Password ps2"));
        assert_eq!(suggest_ps2_ip(Ipv4Addr::new(192, 168, 18, 114)), Ipv4Addr::new(192, 168, 18, 200));
    }

    #[test]
    fn diagnose_300_301() {
        assert!(diagnose("300", false).contains("não alcançou"));
        assert!(diagnose("301", false).contains("GUEST"));
        assert!(diagnose("301", true).contains("share/login"));
    }

    #[test]
    fn organize_moves_and_never_guesses() {
        let root = tmp("organize");
        create_folders(&root).unwrap();
        fs::write(root.join("SLUS_213.76.Black.iso"), b"x").unwrap();
        fs::write(root.join("unknown.iso"), b"x").unwrap();
        let done = organize_isos(&root, false, false).unwrap();
        assert_eq!(done.len(), 1);
        // small image -> CD, unless already in DVD
        assert!(root.join("CD").join("SLUS_213.76.Black.iso").exists());
        assert!(root.join("unknown.iso").exists());
    }

    #[test]
    fn regression_write_grants_change_and_modify() {
        let mut c = Config::from_server_ip(Ipv4Addr::new(192, 168, 18, 114));
        c.write = true;
        let s = windows_setup_script(&c);
        assert!(s.contains("-AccessRight Change"), "{s}");
        assert!(s.contains("-ChangeAccess $user"), "{s}");
        assert!(s.contains("/grant:r \"$user`:(OI)(CI)M\""), "{s}");
        assert!(!s.contains("-AccessRight Read"));
        assert!(opl_config_text(&c).contains("Escrita: permitida"));
    }

    #[test]
    fn regression_read_only_keeps_read_only() {
        let mut c = Config::from_server_ip(Ipv4Addr::new(192, 168, 18, 114));
        c.write = false;
        let s = windows_setup_script(&c);
        assert!(s.contains("-AccessRight Read"), "{s}");
        assert!(s.contains("-ReadAccess $user"), "{s}");
        assert!(s.contains("/grant:r \"$user`:(OI)(CI)R\""), "{s}");
        assert!(!s.contains("Change"));
        assert!(!s.contains("(OI)(CI)M"));
        assert!(opl_config_text(&c).contains("somente leitura"));
    }

    #[test]
    fn regression_linux_read_only_follows_write_option() {
        let mut c = Config::from_server_ip(Ipv4Addr::new(192, 168, 18, 114));
        c.write = true;
        assert!(linux_setup_text(&c).contains("read only = no"));
        c.write = false;
        assert!(linux_setup_text(&c).contains("read only = yes"));
    }

    #[test]
    fn regression_write_flags_and_yes_no_prompt() {
        let args: Vec<String> = ["setup", "--read-only"].iter().map(|s| s.to_string()).collect();
        assert!(!parse_args(&args).2.write);
        let args: Vec<String> = ["setup", "--write"].iter().map(|s| s.to_string()).collect();
        assert!(parse_args(&args).2.write);
        assert!(parse_yes_no("", true));
        assert!(!parse_yes_no("n", true));
        assert!(parse_yes_no("sim", false));
    }

    #[test]
    fn windows_script_has_smb1_user_share_firewall_local_only() {
        let c = Config::from_server_ip(Ipv4Addr::new(192, 168, 18, 114));
        let s = windows_setup_script(&c);
        for needle in ["SMB1Protocol", "New-LocalUser", "New-SmbShare", "LocalSubnet", "Private", "139,445"] {
            assert!(s.contains(needle), "{needle}");
        }
    }
}
