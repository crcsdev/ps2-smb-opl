# PS2 SMB OPL

Ferramenta da **CRCS Std.** (CRCS Studio).

[English](README.en.md) · [Documentação](https://crcs.pro/docs/ps2-smb-opl.html) · [Download](https://github.com/crcsdev/ps2-smb-opl/releases)

Ferramenta open source em Rust que prepara um servidor SMB para PlayStation 2 com Open PS2 Loader (OPL), sem baixar jogos e sem alterar o console.

## O que faz

- Assistente guiado: valores automáticos, editáveis antes de aplicar.
- Cria as pastas `DVD`, `CD`, `ART`, `CFG` e `VMC`.
- No Windows: habilita SMB1, cria usuário local não-admin, compartilhamento e regras de firewall apenas na rede privada/local.
- Escrita opcional (pergunta `[S/n]` no assistente, padrão sim): permite ao OPL salvar configurações dos jogos (`CFG`), memory cards virtuais (`VMC`) e capas (`ART`). Com escrita, o usuário recebe `Change` no share e `Modify` NTFS com herança na pasta; respondendo não (ou `--read-only`), fica somente leitura como antes.
- Detecta o IP do computador, sugere IP estático livre para o PS2 e mostra a configuração exata do OPL.
- Organiza imagens ISO pelo código do jogo (`SLUS_213.76.Black.iso`), lendo o código do nome ou do `SYSTEM.CNF` dentro do ISO. Sem código, não adivinha.
- Instala capa em `ART` como `CODIGO_COV.jpg`.
- Testa portas 445/139 e diagnostica os erros 300 e 301 do OPL.

## Download e uso (Windows)

1. Baixe `ps2-smb-opl-windows-x86_64.exe` em [Releases](https://github.com/crcsdev/ps2-smb-opl/releases).
2. Execute o arquivo. Enter mantém cada valor sugerido; digite outro valor para editar pasta, share, usuário, senha e IPs.
3. Confirme para aplicar. O Windows pede permissão de administrador uma vez.
4. Copie os jogos para `C:\PS2SMB\DVD` (ou `CD`) e rode `ps2-smb-opl organize` se quiser renomear pelo código.
5. No PS2, abra OPL → Settings → Network Settings e copie os valores mostrados pela ferramenta. Salve, deixe o dispositivo ETH em Auto e atualize a lista ETH.

Padrões sugeridos: pasta `C:\PS2SMB`, share `PS2SMB`, usuário `PS2`, senha `ps2`. Todos editáveis.

## Linha de comando

```text
ps2-smb-opl                 assistente guiado
ps2-smb-opl setup --yes     aplica com os padrões (ou opções abaixo)
ps2-smb-opl config          configuração exata do OPL
ps2-smb-opl organize        organiza ISOs em DVD/CD pelo código
ps2-smb-opl cover SLUS_213.76 capa.jpg
ps2-smb-opl test            testa portas e pastas
ps2-smb-opl diagnose 301    explica o erro 300/301
```

Opções: `--root`, `--share`, `--user`, `--password`, `--server-ip`, `--ps2-ip`, `--gateway`, `--en`, `--dry-run`, `--write` (padrão), `--read-only`.

## Linux e macOS

O mesmo código compila para Linux e macOS. No Linux, a ferramenta cria as pastas e gera `samba-ps2.conf.txt` com o bloco Samba, usuário e firewall para aplicar com `sudo`. No macOS, cria as pastas e mostra a configuração; versões modernas do macOS podem não servir SMB1, protocolo exigido pelo OPL, limitação do sistema operacional.

Compilar do código-fonte:

```bash
cargo build --release
cargo test
```

## Segurança

SMB1 é um protocolo antigo e inseguro fora de casa. Use apenas na rede local, com o computador e o PS2 no mesmo roteador. Nunca exponha as portas 139/445 na internet nem faça redirecionamento delas no roteador. O usuário criado não é administrador. A escrita (padrão, editável no assistente ou com `--read-only`) vale só para a pasta do PS2 e só na rede local: qualquer aparelho da rede que saiba usuário/senha pode alterar/apagar arquivos dessa pasta, então nunca exponha as portas no roteador e troque a senha padrão se a rede tiver outras pessoas. Jogos e capas são responsabilidade de quem usa; a ferramenta não baixa nenhum dos dois.

## Erros comuns

- **300** — servidor inalcançável: cabo/roteador, IPs, computador suspenso.
- **301** — login/compartilhamento recusado: share, usuário ou senha diferentes; `GUEST` sem senha costuma ser recusado pelo Windows; SMB1 desligado.

## Licença

MIT. Veja [LICENSE](LICENSE).
