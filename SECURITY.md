# Segurança / Security

SMB1 é antigo e inseguro fora da rede doméstica. Use esta ferramenta apenas com computador e PS2 no mesmo roteador, nunca exponha as portas 139/445 na internet e nunca faça redirecionamento delas no roteador.

SMB1 is old and unsafe outside the home network. Use this tool only with the computer and PS2 on the same router, never expose ports 139/445 to the internet, and never forward them on the router.

O usuário criado não é administrador. A escrita é opcional (assistente pergunta `[S/n]`, padrão sim, porque o OPL precisa gravar configurações em `CFG` e memory cards virtuais em `VMC`; `--read-only` mantém somente leitura). Com escrita, o usuário recebe `Change` no compartilhamento e `Modify` NTFS com herança apenas na pasta do PS2 — qualquer aparelho da rede local com usuário/senha pode alterar/apagar arquivos dessa pasta. Por isso: só rede local, nunca exponha nem redirecione 139/445 no roteador. A senha padrão sugerida é simples porque o OPL exige digitação no controle; troque-a no assistente se a rede local tiver outras pessoas.

The created user is not an administrator. Write access is optional (the wizard asks, default yes, because OPL must save settings to `CFG` and virtual memory cards to `VMC`; `--read-only` keeps it read-only). With write on, the user gets share `Change` plus inherited NTFS `Modify` on the PS2 folder only — any device on the local network with the user/password can change/delete files in that folder. Therefore: local network only, never expose or forward 139/445 on the router. The suggested default password is simple because OPL requires typing it with a controller; change it in the wizard if other people share the local network.
