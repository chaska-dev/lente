<div align="center">

<img src="assets/lente.svg" width="88" alt="">

# Lente

Várias contas de qualquer site em uma só janela, cada uma com sua própria sessão.<br>Leve, feito em Rust, para Windows.

[English](README.md) · [Español](README.es.md) · **Português**

<a href="https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe"><img src="docs/pt/download.svg" alt="Baixar para Windows"></a>

Grátis e de código aberto · Windows 10 e 11 de 64 bits · [Todas as versões](https://github.com/chaska-dev/lente/releases/latest)

<img src="docs/pt/four-accounts.png" width="860" alt="Quatro contas ao mesmo tempo no Lente">

</div>

## O que faz

- **Sessões separadas.** Várias contas do mesmo site, sem sair de uma para entrar em outra. Você entra uma vez em cada uma.
- **Até quatro ao mesmo tempo.** Arraste uma conta sobre a página e as outras abrem espaço onde você a levar.
- **Formato PC ou celular** para cada conta, sem emulador.
- **Leve.** O app usa cerca de 13 MB de memória, mais o que cada página precisar. As contas que você não está vendo são suspensas após 5 minutos e mantêm a sessão; você escolhe o tempo. Só voltam a carregar quando você aperta Iniciar.
- **Os links vão para a conta certa.** Um link do X abre na sua conta do X. Se houver várias, um menu pergunta com qual; se não houver nenhuma, o seu navegador abre. Ctrl + clique usa sempre o navegador.
- **Mensagens no canto que você escolher.** Um aviso mostra quem escreveu, em qual conta e a mensagem. Clique para abrir a conversa. Se um site só toca um som ou conta as mensagens não lidas, o aviso diz apenas que há novidades. Para o WhatsApp mostrar a mensagem, ative as notificações nas configurações dele. Com **Avisos privados**, em Ajustes, só aparecem o nome e a foto que você deu à conta. As contas suspensas não avisam.
- **Bloqueio com PIN ou senha**, se você quiser. O Lente pede ao abrir, ao pressionar Ctrl + L ou depois de um tempo sem uso. Enquanto isso, nenhuma conta aparece.
- **Som de cada conta.** Silencie ou mude o volume, e veja quais estão tocando.
- **Lista do seu jeito.** Pastas coloridas, separadores, foto própria e o logo do site no canto que preferir.
- **Tema claro ou escuro**, ou o mesmo do Windows.
- **Em inglês, espanhol e português.** Usa o idioma do Windows, e você pode mudá-lo nos ajustes.
- **Atualiza sozinho** quando você pede: avisa no topo e são dois cliques.

<table>
<tr>
<td width="50%"><img src="docs/pt/drag.png" alt="Arraste uma conta e as outras abrem espaço"></td>
<td width="50%"><img src="docs/pt/add.png" alt="Adicione uma conta de qualquer site"></td>
</tr>
<tr>
<td align="center">Arraste uma conta e as outras abrem espaço</td>
<td align="center">Adicione uma conta de qualquer site</td>
</tr>
</table>

<div align="center"><img src="docs/pt/dark.png" width="720" alt="Tema escuro"><br>Tema escuro</div>

*As contas e páginas das capturas são inventadas.*

## Instalar

1. Baixe o [`Lente-Setup.exe`](https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe) e abra. Não pede permissões de administrador.
2. Escolha a pasta. O instalador verifica se falta o WebView2, o componente da Microsoft que mostra as páginas, e só nesse caso o instala.

Prefere não instalar? O [`lente.exe`](https://github.com/chaska-dev/lente/releases/latest/download/lente.exe) funciona sozinho, de qualquer pasta.

O Lente ainda não tem assinatura digital, então o Windows pode mostrar "O Windows protegeu o computador". Para continuar, escolha **Mais informações** e **Executar assim mesmo**. Cada versão publica o SHA-256 dos seus arquivos.

Ao atualizar, só o programa é trocado: suas contas e sessões ficam como estavam e nada que você já tenha é instalado de novo.

## Seus dados

Tudo fica no seu computador, em `%LOCALAPPDATA%\Lente`. O Lente não vê nem guarda suas senhas e não tem servidor. Para saber se há uma versão nova, consulta o GitHub ao abrir e uma vez por dia; isso pode ser desligado nos ajustes. Quem puder abrir seu usuário do Windows pode abrir suas sessões, como em um navegador. O bloqueio do Lente impede um curioso, mas não criptografa os dados: não detém quem copiar os arquivos. Os cookies são guardados cifrados com a proteção de dados do Windows, ligada ao seu usuário; isso não protege contra um vírus executado na sua própria sessão.

O SmartScreen, a proteção da Microsoft contra sites perigosos, está ativo e para isso pode consultar a Microsoft sobre os endereços que você visita.

Não automatiza nada: não é um bot nem oculta seu IP.

## Limites

- Só Windows.
- O formato celular mostra o site móvel, não o app.
- Ao voltar a uma conta suspensa a página recarrega: o texto não enviado se perde e, enquanto isso, ela não recebe avisos.
- Alguns sites, como o Google, podem recusar o login dentro de outro app.

## Compilar

Você precisa do [Rust](https://rustup.rs) 1.92 ou posterior e das Build Tools do Visual Studio com C++.

```powershell
cargo run --release
```

Quer ajudar? Leia o [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês).

## Licença

[MIT](LICENSE). A interface usa o [Slint](https://slint.dev) sob a licença Royalty-free 2.0, que pede que sua atribuição seja mostrada: está nos ajustes, não a remova. Os nomes e logos dos sites pertencem aos seus donos; o Lente não é associado a eles.
