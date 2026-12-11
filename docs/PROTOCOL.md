# Protocolo do dongle Sony `054C:0D5E`

Tudo aqui foi **medido no hardware**, não copiado. Onde a conclusão veio de código de terceiros, está citado.

## Topologia USB

```
bcdUSB 0x0110 · bcdDevice 0x0100 · iProduct "Wireless Headset"
Interface 0   Audio Control (UAC 1.0)
Interface 1   Audio Streaming — EP 0x81 iso IN, 144 B
Interface 2   Audio Streaming — EP 0x02 iso OUT, 144/288 B
Interface 3   HID            — EP 0x83 interrupt IN, 32 B
```

### Coleções HID (MI_03)

| Coleção | Usage | Relatórios |
|---|---|---|
| COL01 | `0x000C/0x0001` consumer | input 5 B |
| COL02 | `0xFF00/0x0001` vendor | input 64 B (`0xE2`), feature 64 B (`0xFF`) |
| COL03 | `0xFF03/0x0020` vendor | feature 35 B (`0xA0`, `0xA1`) |
| COL04 | `0xFF01/0x0020` vendor | input 8 B (`0xB0`), output 2 B (`0xB1`) |

## Relatório de status `0xB0` (COL04)

O dongle **empurra** 8 bytes quando algo muda. Não há como pedir o estado atual:
`GET_REPORT(input, 0xB0)` é respondido com STALL (`erro 31`) — o relatório existe, mas só trafega pelo
pipe de interrupção.

| byte | campo | observação |
|---|---|---|
| 0 | `0xB0` | report ID |
| 1 | índice de volume | 0–5, acompanha o volume |
| 2 | **volume do chat** | 0–100, passo 10 |
| 3 | **bateria** | 0–100; `0x80` = carregando |
| 4 | flags | contador rotativo; **não** é bit de estado estável |
| 5 | flags2 | varia junto com o 4 |
| 6 | `0x11` | constante |
| 7 | **volume geral** | 0–100, passo 10 |

Exemplo capturado ao apertar volume:

```
b0 04 28 50 e9 59 11 50   bateria 80% · vol 80 · chat 40
b0 03 28 50 ed 59 11 46   bateria 80% · vol 70 · chat 40   (volume −)
b0 04 32 50 ed 13 11 50   bateria 80% · vol 80 · chat 50   (chat +)
```

### Por que `headsetcontrol -b` dá timeout

O timeout padrão (5 s) é curto demais: em repouso o dongle não fala. Com `--timeout 100000` e o
device ocioso, o HeadsetControl oficial respondeu `BATTERY_AVAILABLE 80%` — desde que nenhum outro
processo esteja abrindo o device e drenando a fila.

## Escrita: não existe

| Canal | Teste | Resultado |
|---|---|---|
| `SET_REPORT(feature, 0xA1)` 23 B e 35 B | escrita idêntica ao lido | STALL `0x1F` |
| `SET_REPORT(feature, 0xA0)` 35 B | idem | `ERROR_INVALID_PARAMETER` `0x57` |
| `WRITE(output 0xB1)` 2 B | `[b1,00]`, `[b1,01]`, `[b1,00,00]` | STALL `0x1F` |

`GET_REPORT(feature, 0xA0)` devolve um **string descriptor** USB (`1c 03 "Hid Interface"`), não um
relatório de configuração — ou seja, `0xA0` é passthrough de string, não canal de ajustes.

Conclusão: **esse firmware é somente leitura**. Os botões de volume/mute/chat são aplicados dentro do
headset, e o dongle apenas informa o PC do que aconteceu.

## Ferramentas de reprodução

```bash
cargo run --bin rawprobe     # imprime cada relatório 0xB0 que chega
cargo run --bin writeprobe   # repete o teste de escrita (esperado: recusado)
```
