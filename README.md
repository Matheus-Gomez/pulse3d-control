# PULSE 3D CONTROL

App de bandeja para Windows que mostra **bateria, volume geral e volume do chat** de headsets Sony
PS Link (dongle `054C:0D5E`) **lendo direto do dongle**, sem software da Sony — e que também controla
headsets suportados pelo [HeadsetControl](https://github.com/sapd/HeadsetControl).

<p align="center">
  <img src="assets/logo.png" width="180" alt="PULSE 3D CONTROL" />
</p>

## O que ele faz

| Recurso | Dongle Sony `0D5E` | Headsets HeadsetControl |
|---|---|---|
| Bateria / carga | ✅ relatório `0xB0` | ✅ quando o modelo reporta |
| Volume geral | ✅ ao vivo | ➖ |
| Volume do chat | ✅ ao vivo | ✅ chatmix |
| Estado de conexão | ✅ | ✅ |
| Sidetone / EQ / LEDs | ❌ firmware recusa escrita | ✅ conforme capacidades |
| Ícone na bandeja | ✅ anel de bateria colorido | ✅ |
| Diagnóstico embutido | ✅ roda o `headsetcontrol` e mostra a saída | ✅ |

## Como funciona (o achado principal)

O dongle Sony **não responde a perguntas**: ele *empurra* um relatório HID de 8 bytes (ID `0xB0`) na
coleção vendor `0xFF01/0x0020` apenas quando algo muda (ligar/desligar, botão, carregador, degrau de
bateria ~1×/hora).

Por isso consultas pontuais falham: `headsetcontrol -b` com o timeout padrão de 5 s quase sempre
estoura. A receita certa é **manter o handle aberto** e ler com timeout longo, guardando o último
estado. É o que este app faz (`src/sony.rs`), e é o mesmo caminho do
[Battery Hub](https://github.com/battery-hub/battery-hub) e do HeadsetControl.

Layout do relatório, validado apertando botões no hardware:

```
b0 | vol_idx | chat 0-100 | bateria 0-100 (0x80 = carregando) | flags | flags2 | 0x11 | volume 0-100
```

Detalhes e evidências: [`docs/PROTOCOL.md`](docs/PROTOCOL.md).

### O que não é possível (e por quê)

Escrever no dongle é **impossível neste firmware**. Testamos os três canais candidatos e todos recusam:

| Canal | Leitura | Escrita |
|---|---|---|
| feature `0xA1` (`0xFF03`) | ✅ | ❌ STALL `0x1F` |
| feature `0xA0` (`0xFF03`) | devolve string descriptor | ❌ parâmetro inválido `0x57` |
| output `0xB1` (`0xFF01`) | — | ❌ STALL `0x1F` |

Dois projetos independentes (HeadsetControl e Battery Hub) chegaram à mesma conclusão por leitura de
código; aqui está **verificado no hardware**. Portanto volume/mute/sidetone/EQ não são controláveis
nesse dongle — os botões são aplicados dentro do próprio headset.

## Instalar / rodar

1. Baixe **`pulse3d-control.exe`** (arquivo único, o logo e o `headsetcontrol.exe` já vêm embutidos) ou o zip da página de releases.
2. Extraia em qualquer pasta.
3. Rode `pulse3d-control.exe`.

Requisitos: Windows 10/11 x64. O `headsetcontrol.exe` (GPL-3.0) vai junto na pasta para os
dispositivos suportados; sem ele, o app continua funcionando só com o dongle Sony.

> O ícone novo da bandeja cai no **overflow** (`^`) do Windows 11 por padrão. Arraste para a barra ou
> habilite em Configurações → Personalização → Barra de tarefas.

## Compilar

Sem Visual Studio, com toolchain GNU:

```powershell
rustup default stable-x86_64-pc-windows-gnu
# MinGW-w64 (WinLibs) no PATH
cargo build --release
```

## Estrutura

| Arquivo | Papel |
|---|---|
| `src/main.rs` | entrada, instância única, worker de polling, bandeja |
| `src/app.rs` | estado, layout, histórico, temas, diagnóstico |
| `src/ui.rs` | paleta, anéis, sliders, toggles, glifos |
| `src/sony.rs` | leitor do dongle Sony (hidapi) + cache de estado |
| `src/hc.rs` | integração com HeadsetControl (JSON + flags) |
| `src/system.rs` | efeitos DWM, ícone da bandeja, Bluetooth via PnP |
| `src/bin/rawprobe.rs` | ferramenta: imprime os relatórios crus |
| `src/bin/writeprobe.rs` | ferramenta: testa escrita nos canais (recusados) |

## Design

A interface segue o [`DESIGN.md` do PlayStation](https://getdesign.md/playstation/design-md) da
coleção [awesome-design-md](https://github.com/VoltAgent/awesome-design-md): canvas quase preto,
azul `#0070D1` como ação primária, cartões de 8 px, botões pill, sem gradientes nem sombras
pesadas — com ciano `#22D3EE` e roxo `#A855F7` do logo. Ver [`docs/DESIGN.md`](docs/DESIGN.md).

## Licença

MIT — ver [LICENSE](LICENSE). O `headsetcontrol.exe` é GPL-3.0, distribuído junto como programa
separado; se redistribuir, cumpra a GPL.
