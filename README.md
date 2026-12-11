# PULSE 3D CONTROL

App de bandeja para Windows que mostra **bateria, volume geral e volume do chat** de headsets Sony
no dongle PS Link `054C:0D5E` — lendo direto do relatório HID do dongle, sem software da Sony.

**100% Rust.** Sem dependência externa: o logo é embutido com `include_bytes!`, as fontes vêm do
próprio Windows e o app fala HID através do crate `hidapi`. O executável é um arquivo único de
**2,96 MB** (5,37 MB antes do UPX).

<p align="center">
  <img src="assets/logo.png" width="180" alt="PULSE 3D CONTROL" />
</p>

## O que ele faz

| Recurso | Estado |
|---|---|
| Bateria / carregando | ✅ relatório `0xB0` |
| Volume geral (ao vivo) | ✅ |
| Volume do chat (ao vivo) | ✅ |
| Estado de conexão | ✅ |
| Volume do headset espelhado no Windows | ✅ |
| Ícone na bandeja (cor da bateria) | ✅ |
| PT-BR / EN-US / ES | ✅ |
| Iniciar com o Windows | ✅ |
| Diagnóstico nativo (HID + estado) | ✅ |
| Escrever sidetone/EQ/volume no dongle | ❌ firmware recusa — ver `docs/PROTOCOL.md` |

## O achado principal

O dongle **não responde a perguntas**: ele *empurra* um relatório HID de 8 bytes (ID `0xB0`) na
coleção vendor `0xFF01/0x0020` apenas quando algo muda (ligar/desligar, botão, carregador, degrau de
bateria ~1×/hora). Consulta pontual com timeout curto quase sempre estoura — a receita é manter o
handle aberto e ler com timeout longo, guardando o último estado (`src/sony.rs`).

Layout validado apertando botões no hardware:

```
b0 | vol_idx | chat 0-100 | bateria 0-100 (0x80 = carregando) | flags | flags2 | 0x11 | volume 0-100
```

## Instalar

Baixe `pulse3d-control.exe` na página de releases e execute. Não precisa de instalador, pasta de
assets nem software da Sony.

> O ícone novo da bandeja cai no **overflow** (`^`) do Windows 11. Arraste para a barra ou habilite em
> Configurações → Personalização → Barra de tarefas.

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
| `src/main.rs` | entrada, instância única, worker, bandeja |
| `src/app.rs` | estado, layout, histórico, temas, diagnóstico |
| `src/ui.rs` | paleta, anéis, sliders, relevo, glifos |
| `src/sony.rs` | leitor do dongle Sony (hidapi) + cache |
| `src/i18n.rs` | PT-BR, EN-US, ES |
| `src/config.rs` | `%APPDATA%\Pulse3DControl\config.ini` + autostart |
| `src/system.rs` | efeitos DWM, ícone, Bluetooth via PnP, volume do Windows |
| `src/bin/rawprobe.rs` | ferramenta: imprime os relatórios crus |
| `src/bin/writeprobe.rs` | ferramenta: testa escrita nos canais (recusados) |

## Design

Interface em painel inspirada no [`DESIGN.md` do PlayStation](https://getdesign.md/playstation/design-md)
(da coleção [awesome-design-md](https://github.com/VoltAgent/awesome-design-md)) com acabamento
macOS: azul `#0070D1`, ciano `#22D3EE` e roxo `#A855F7`, cartões com relevo de 3 px, sombra interna
e semáforo nas formas do controle (triângulo verde, quadrado rosa, X azul). Ver `docs/DESIGN.md`.

## Licença

MIT — ver [LICENSE](LICENSE).

---

# PULSE 3D CONTROL (English)

Windows tray app that shows **battery, main volume and chat volume** for Sony PS Link headsets on
dongle `054C:0D5E` — read straight from the dongle's HID report, with no Sony software.

**100% Rust.** No external dependency: the logo is embedded with `include_bytes!`, fonts come from
Windows itself, and the app talks HID through the `hidapi` crate. The executable is a single
**2.96 MB** file (5.37 MB before UPX).

## What it does

| Feature | State |
|---|---|
| Battery / charging | ✅ `0xB0` report |
| Main volume (live) | ✅ |
| Chat volume (live) | ✅ |
| Connection state | ✅ |
| Headset volume mirrored to Windows | ✅ |
| Tray icon (battery colour) | ✅ |
| PT-BR / EN-US / ES | ✅ |
| Start with Windows | ✅ |
| Native diagnostics (HID + state) | ✅ |
| Writing sidetone/EQ/volume to the dongle | ❌ firmware refuses — see `docs/PROTOCOL.md` |

## The main finding

The dongle **does not answer queries**: it *pushes* an 8-byte HID report (ID `0xB0`) on the vendor
collection `0xFF01/0x0020` only when something changes (power on/off, a button, the charger, a
battery step about once an hour). A one-shot query with a short timeout almost always times out —
the recipe is to keep the handle open and read with a long timeout, remembering the last state
(`src/sony.rs`).

Layout validated by pressing buttons on the hardware:

```
b0 | vol_idx | chat 0-100 | battery 0-100 (0x80 = charging) | flags | flags2 | 0x11 | volume 0-100
```

## Install

Download `pulse3d-control.exe` from the releases page and run it. No installer, no assets folder,
no Sony software.

> A new tray icon lands in the Windows 11 **overflow** (`^`). Drag it onto the taskbar or enable it
> in Settings → Personalisation → Taskbar.

## Build

No Visual Studio, using the GNU toolchain:

```powershell
rustup default stable-x86_64-pc-windows-gnu
# MinGW-w64 (WinLibs) on PATH
cargo build --release
```

## Structure

| File | Role |
|---|---|
| `src/main.rs` | entry point, single instance, worker, tray |
| `src/app.rs` | state, layout, history, themes, diagnostics |
| `src/ui.rs` | palette, rings, sliders, bevel, glyphs |
| `src/sony.rs` | Sony dongle reader (hidapi) + cache |
| `src/i18n.rs` | PT-BR, EN-US, ES |
| `src/config.rs` | `%APPDATA%\Pulse3DControl\config.ini` + autostart |
| `src/system.rs` | DWM effects, icon, Bluetooth via PnP, Windows volume |
| `src/bin/rawprobe.rs` | tool: prints raw reports |
| `src/bin/writeprobe.rs` | tool: tests writes on the channels (refused) |

## Design

Panel UI inspired by the [PlayStation `DESIGN.md`](https://getdesign.md/playstation/design-md)
(from the [awesome-design-md](https://github.com/VoltAgent/awesome-design-md) collection) with a
macOS finish: blue `#0070D1`, cyan `#22D3EE` and violet `#A855F7`, cards with a 3 px bevel, inner
shadow, and window controls in the controller shapes (green triangle, pink square, blue X). See
`docs/DESIGN.md`.

## License

MIT — see [LICENSE](LICENSE).
