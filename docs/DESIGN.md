# Design — PULSE 3D CONTROL

Base: [`DESIGN.md` do PlayStation](https://getdesign.md/playstation/design-md), da coleção
[VoltAgent/awesome-design-md](https://github.com/VoltAgent/awesome-design-md), adaptado a um app de
bandeja com o logo fornecido.

## Princípios herdados do PlayStation

- **Sem decoração no chrome**: nenhum gradiente de fundo, nenhuma malha atmosférica, nenhuma sombra
  pesada. A hierarquia vem de superfícies e espaço em branco.
- **Uma cor de ação**: azul `#0070D1` é o único accent de interface.
- **Botões pill**: CTAs primários com raio total.
- **Cartões de 8 px**: sistema secundário de cartões com raio 8.
- **Tipografia calma**: títulos com peso leve, sem caixa alta gritada (exceto rótulos de seção).

## Tokens

| Token | Valor | Uso |
|---|---|---|
| `bg` | `#080A0F` | canvas |
| `panel` | `#0D1118` | barra superior, sidebar |
| `card` | `#141822` | cartões |
| `card_hover` | `#1A1F2C` | hover |
| `card_active` | `#0F2542` | item selecionado (azul) |
| `stroke` | `#242A38` | borda de 1 px |
| `text` | `#F4F6FA` | texto |
| `muted` | `#8A92A8` | texto secundário |
| `accent` | `#0070D1` | ação primária |
| `accent_soft` | `#0B2A4A` | fundo de ação |
| `cyan` | `#22D3EE` | do logo: dados ao vivo |
| `violet` | `#A855F7` | do logo: detalhes/estado |

## Regras

1. Raio: **8 px** em cartões, **pill** em botões, 20 px apenas no cartão do logo.
2. Borda: 1 px `stroke` em toda superfície elevada; nada de sombra.
3. Cor semântica de bateria: verde `#34D399`, âmbar `#FBBF24`, vermelho `#F87171`, azul `#38BDF8`
   quando carregando.
4. Logo: PNG com alfa, desenhado **sem fundo** — nunca atrás de um retângulo branco ou colorido.
5. Espaçamento base 10 px; margem de painel 14–22 px.
6. Movimento: 130 ms em toggles, nada além disso.
