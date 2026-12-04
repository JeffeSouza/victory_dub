# Victory Dub

Fork do [victory-amd](https://github.com/eikkapine/victory-amd) (que por sua vez é um fork do [VIctory](https://github.com/Marvisak/VIctory)), uma camada de compatibilidade que roda jogos de Xbox Series no PC com D3D12. O foco deste fork é **placas AMD de 8 GB (testado numa RX 6600)**: menos travadas, menos estouro de VRAM e um launcher próprio.

*A Xbox Series compatibility layer for PC, forked from victory-amd and tuned for 8 GB AMD Radeon cards. Docs below are in Brazilian Portuguese.*

> **Este repositório e as releases não contêm nenhum arquivo de jogo.** Você precisa da sua própria cópia, extraída do seu próprio console.

## Requisitos

| | Mínimo | Testado |
|---|---|---|
| Placa de vídeo | AMD RDNA2 (RX 6000) com mesh shaders, ReBAR (Smart Access Memory) ligado | RX 6600 8 GB |
| RAM | 16 GB, com arquivo de paginação num SSD | 32 GB DDR4 |
| CPU | 6 núcleos com AVX2 | i5-12600K |
| Sistema | Windows 10 64 bits (precisa da pasta `D3D12` da release) | Windows 11 |
| Driver | AMD Adrenalin atual | |

Placas NVIDIA e Intel não são o alvo deste fork.

## Como usar

1. Baixe o `.zip` da [última release](../../releases/latest) e extraia numa pasta num SSD.
2. Abra o `Victory-Dub-Launcher.exe`.
3. Se ele não achar o jogo sozinho, em **Ferramentas › Pastas e build** escolha a pasta da sua cópia (a que tem `your_executable.exe` e `MicrosoftGame.config`).
4. Clique em **Aquecer shaders** uma vez e espere terminar. Depois clique em **Jogar**.

O launcher tem quatro telas: **Jogar** (verificações, botão de jogar e a última sessão medida por faixa de draws), **Gráficos**, **Flags** e **Ferramentas** (cache de shaders, saves, HKIDs da AMD, sessões recentes). Fala português e inglês (seletor PT/EN na barra de título; o padrão segue o idioma do Windows).

O perfil recomendado (**Gráficos › Restaurar recomendado**, e o da primeira abertura) depende do PC: em placas de até 10 GB são os valores medidos na RX 6600; em placas maiores, qualidade e resolução ficam em Auto, com sombras mais nítidas, o que é uma estimativa, não uma medição. Em RDNA3 e RDNA4 o upscaler vira FSR 4.

**Atualizações:** ao abrir, o launcher consulta a última release deste repositório no GitHub. Se houver uma versão nova, aparece um aviso na tela **Jogar** com as novidades e o botão **Atualizar agora**: ele baixa o zip, confere o SHA-256, troca `victory.exe`, o launcher, `fidelityfx\`, `D3D12\`, `LICENSE` e `README.md` e reinicia. `victory.ini`, `data\` (saves), `cache\` e `logs\` não são tocados, e a versão anterior fica em `update\backup-v<versão>\`. A consulta automática pode ser desligada em **Ferramentas › Atualizações**.

As configurações ficam no `victory.ini`, ao lado do launcher. Os logs de cada sessão ficam em `logs\` (`run-*.log`, `frames-*.csv` e `settings-*.txt`): anexe os três ao relatar um problema.

## O que este fork mudou

Em relação ao victory-amd, organizado pelas "waves" de mudança (cada uma é um commit).

**Base do fork**
- Prompts de teclado e mouse no lugar dos botões do controle (`VICTORY_PROMPTS=keys`).
- Switches gráficos do motor (sombras, LOD de mundo, culling de objetos pequenos, LOD de veículos).
- Correções de shader e textura portadas do VIctory-NVIDIA (PR #72): `evalCentroid`, clamp de `MipLODBias`, cópias de alias, offsets Z de texturas 3D e cube arrays.
- Seções de memória de 256 MB (`VICTORY_SECTION_MB`), `VICTORY_BVH_SKIP`, `VICTORY_KEEP_RAM_GB` e prioridade do DirectStorage (`VICTORY_DSTORAGE_PRIORITY`).
- Tecla F4 para ressincronizar o modo veículo.

**Waves 1–6: desempenho em RDNA2 e barreiras**
- Wave 1: port do VIctory-AMD-4K (cache lock-free de views, cópias mais leves, readback de texturas assíncrono) e do VIctory-Near (culling por distância), áudio com MMCSS Pro Audio, watchdog desligado.
- Waves 2–3: barreiras D3D12 por recurso (`VICTORY_SCOPED_BARRIERS=1`, desligado por padrão desde a v1.0.1: fazia a névoa piscar em cores fortes olhando para o sol, sem ganho medido) com um parser das *enhanced barriers* do jogo, nitidez RCAS no FSR 3 (`VICTORY_FSR_SHARP`) e threads calibradas para P-cores.
- Waves 4–6: correção de texturas pretas em 8 GB (reuso de fatias livres do pool de VRAM), reserva de VRAM pelo DXGI, alocação de cópias sem trava, DSP de áudio com AVX2+FMA, filtro de sondas de iluminação com brilho neon.

**Waves 7–13: memória em placas de 8 GB**
- Wave 7: ports de PRs da comunidade (memória, cursor de texturas O(n), `warm --library`, correções de shader AMD) e correção de vazamento de VRAM no pool de texturas.
- Wave 8: `VICTORY_TITLE_AFFINITY=ignore` para CPUs híbridas e otimizações de shader para RDNA2.
- Waves 9–10: ports do Leila (texturas sem espaço ficam com cor neutra em vez de lixo), limite de crescimento de VRAM por pressão, reflexos da água em 512x256.
- Waves 11–12: limpeza de NaN/Inf na iluminação ambiente, limites de encaixe do pool de VRAM e menos trabalho de LOD/culling na cidade.
- Wave 13 (revertida): promoção de buffers para VRAM, que piorou em 8 GB.

**Waves 14–16: envio de comandos**
- Wave 14: `VICTORY_CARD_BATCH` do Foxhound (comparação de cópias em lote na placa).
- Wave 15: `VICTORY_SUBMIT_SPLIT` do Foxhound (thread de envio paralela).
- Waves 16 e 16b: limites de despejo e admissão de VRAM mais apertados para 8 GB, com os valores que ganharam nos testes já no launcher: `VICTORY_TEXTURE_ROOM_PERCENT=78`, `VICTORY_TEXTURE_KEEP_PERCENT=65`, `VICTORY_SEND_BAR=1`.

**Cópia do heap gráfico na VRAM (`VICTORY_HEAP_TWIN=1`)**
- Portado do [Darner](https://codeberg.org/TrustNo1-Coder/Darner) (GPL-3.0). O heap gráfico do jogo (185 MB) vira memória comum, monitorada pelo Windows, e ganha uma cópia na VRAM via ReBAR. Antes de cada envio só as páginas de 4 KiB que o CPU escreveu são copiadas, então a GPU para de ler esses buffers pela PCIe.
- Na RX 6600: cerca de 2–3 ms a menos de GPU por frame com a mesma quantidade de draws, uns 174 MB a mais de VRAM, sem erros de imagem nos testes.
- Desligado por padrão. Só vale para o build 1.0.2.1 do jogo; em outro build não muda nada. Precisa de ReBAR ligado.

**Estabilidade do envio de comandos**
- Port do PR #132 do [jaxe](https://github.com/eikkapine/jaxe): quando a fila de envio para esperando um frame que nunca é apresentado, depois de 2 s ela solta o comando mais antigo em vez de congelar até o jogo fechar (`VICTORY_STALL_FORCE_MS`, `0` desliga). Um travamento de mais de 5 s fica registrado no log.

**Descritores inteiros (`VICTORY_RECORD_PARTS`, ligado por padrão)**
- Portado do PR 504 do Foxhound, via PR 163 do [Darner](https://codeberg.org/TrustNo1-Coder/Darner) (GPL-3.0). A sincronização do heap de descritores trata cada registro escrito por inteiro; antes, um registro que cruzava o limite de uma página e tinha só a segunda página escrita não era copiado (textura faltando ou material errado).
- Na RX 6600, medido dentro da mesma sessão: mediana do frame 2–5 ms menor a partir de 7k draws e frames acima de 100 ms em 9k+ de 10,7 % para 6,6 %. `=0` desliga.

**Regiões grandes pela onda inteira (`VICTORY_WIDE_REGION`, ligado por padrão)**
- No tradutor de shaders: num compute shader, os desvios por lane que cercam regiões grandes (500 blocos ou mais) e quase todas escalares (80 % ou mais, `VICTORY_WIDE_REGION_SCALAR=<percent>`) são tomados pela onda inteira, como o console faz. Antes, o driver da AMD compilava essas regiões como divergentes.
- Dos 25.790 programas do jogo, muda só um: a ativação de raios das sondas de tela, o shader de compute mais pesado da cidade. No Radeon GPU Analyzer (gfx1032), o ISA caiu de 1,1 MB para 0,55 MB e o scratch de 5,5 para 3,5 KB por lane. Na RX 6600, na cidade pesada, o tempo dele na placa caiu de 4,56 para 2,08 ms por frame (mediana de duas sessões), sem falha visual.
- Sem o filtro de 80 % escalar, a mudança pegava 741 computes e nenhum ficava menor; por isso o filtro.
- `VICTORY_WIDE_REGION=0` no Extra desliga; `=<blocos>` muda o mínimo. A chave faz parte do cache de shaders: ligar, desligar ou mudar o valor exige rodar **Aquecer shaders** de novo. Não age em placas que rodam wave64 como duas ondas de 32.

**Fluidez do lado da CPU (ports de dezembro)**
- `VICTORY_TITLE_PRIORITY_MAX=0` (do [Darner](https://codeberg.org/TrustNo1-Coder/Darner)): as threads "highest" do jogo ficam em prioridade normal e param de tomar os núcleos da thread de envio. O áudio continua em prioridade máxima.
- `VICTORY_MAP_ONCE=1` (do Foxhound / VIctory-NVIDIA): os mapeamentos de páginas anotam o que mudou para a fila de texturas de uma vez, no fim da chamada, em vez de pegar a trava a cada trecho.
- `VICTORY_ROOT_WINDOW_SPAN=1` (do [Vilocity](https://codeberg.org/Voidopcode/Vilocity)): corrige a lataria dos carros batidos, que lia zeros quando os dados cruzavam o limite de 4 MiB da cópia.
- `VICTORY_GUARD_REST=500` e `VICTORY_PIPELINE_WAIT_MS=100` (valores do Vilocity): a pausa de um bloco recém-escrito cai de 3 para 0,5 ms e a espera por pipeline novo cai de 500 para 100 ms por frame.
- `VICTORY_TAKE_BLOCKS=1` (do [VIctory-Hydra](https://github.com/ToLIManl/VIctory-Hydra)): antes de mandar para a placa um trecho que o jogo escreveu, compara cada página de 4 KiB com a cópia do CPU e só envia as que mudaram. Na RX 6600, o tempo de GPU por frame caiu 4–7 ms em todas as faixas de draws (na cidade pesada, de 57 para 53 ms) e os frames acima de 100 ms caíram de 132 para 82.
- `VICTORY_TITLE_SUBMIT_MERGE=1` (do VIctory-Hydra / ReVIctory): muda o código do jogo só na memória, para a lista de limpeza de cache ir na mesma chamada das listas vizinhas (uma chamada em vez de três). Confere os bytes antes e não mexe em outro build do jogo.
- `VICTORY_STREAM_BOUND=1` (do Foxhound / VIctory-SandBar), junto com `VICTORY_WINDOW_TAILS=1`: os vertex streams dos meshes vão só até a próxima textura em uso, e não até o fim da janela de 4 MiB. Na RX 6600 (com `VICTORY_WINDOW_KB=512`): ~430 MB a menos de VRAM (mediana de 7.257 para 6.827 MB, agora dentro do orçamento) e ~1,1 GB a menos de memória compartilhada. O FPS não muda.
- `VICTORY_TEXTURE_TURN_MAX=64` e `VICTORY_TEXTURE_BLIND_ONCE=1` (do Vilocity): texturas que não mudam são conferidas com menos frequência (de 8 em 8 frames até 1 a cada 64), e no máximo uma vez por frame. Alivia a CPU; na RX 6600 o limite é a placa, então o FPS não muda.
- Na RX 6600, com os cinco ligados juntos: nas áreas médias o tempo de frame caiu 5–8 ms na mediana e 10–20 ms no p95 (o jogo fica mais liso). Na área pesada da cidade o FPS quase não muda, porque ali o limite é a GPU. Todos são desligados por padrão.

## Onde está o desempenho

Na RX 6600 com 32 GB de RAM, sem frame generation e sem baixar a qualidade:

- Áreas leves e médias: perto de 30 FPS.
- Área pesada da cidade (8 a 9 mil draws por frame): **cerca de 15 a 22 FPS**. A GPU passa uns 45 ms por frame trabalhando, espalhados por mais de mil shaders do próprio jogo. A parte da camada que dava para cortar (barreiras, leitura pela PCIe) já foi medida e reduzida. A checagem dos argumentos das chamadas indiretas (~3 ms) é obrigatória: sem ela a placa trava. O shader mais pesado (iluminação indireta) caiu de ~4,5 para ~2 ms com `VICTORY_WIDE_REGION` (acima). O resto é o trabalho do jogo nessa placa.
- Frame generation (FSR 3) dobra os quadros exibidos, mas não muda o tempo de cada quadro real.

## Switches úteis

A tela **Flags** do launcher lista as flags medidas, cada uma com o que faz, o que foi medido na RX 6600, o impacto (FPS, VRAM, estabilidade, risco visual) e um status: **Recomendada**, **Herdada** (padrão que veio de outros launchers, não medido aqui), **Experimental**, **Sem ganho aqui**, **Evitar** ou **Diagnóstico**. O catálogo fica em `launcher/catalog/switches.json`; no `victory.ini` as ligadas vão na linha `Switches=`. As recomendadas já vêm ligadas.

Qualquer outra switch vai na caixa **Extra** (em **Flags › Avançado**), separadas por `;` (exemplo: `VICTORY_TEXTURE_ROOM_PERCENT=72`). O Extra vale por cima de tudo. Uma flag do catálogo colada no Extra vira a chave correspondente na próxima abertura.

Para ligar se quiser:

| Switch | O que faz |
|---|---|
| `VICTORY_HEAP_TWIN=1` | Cópia do heap gráfico na VRAM (veja acima). Precisa de ReBAR |
| `VICTORY_TITLE_PRIORITY_MAX=0` | Threads "highest" do jogo em prioridade normal (veja acima) |
| `VICTORY_MAP_ONCE=1` | Mapeamentos de páginas com uma trava por chamada |
| `VICTORY_ROOT_WINDOW_SPAN=1` | Corrige a lataria de carros batidos |
| `VICTORY_GUARD_REST=500` | Pausa de 0,5 ms (em vez de 3) para blocos recém-escritos |
| `VICTORY_PIPELINE_WAIT_MS=100` | Espera de no máximo 100 ms por frame por pipelines novos (em vez de 500) |
| `VICTORY_TAKE_BLOCKS=1` | Só envia à placa as páginas de 4 KiB que mudaram (menos tempo de GPU) |
| `VICTORY_TITLE_SUBMIT_MERGE=1` | Junta a lista de limpeza de cache às chamadas de envio vizinhas |
| `VICTORY_STREAM_BOUND=1` | Menos VRAM para os vertex streams (use com `VICTORY_WINDOW_TAILS=1`) |
| `VICTORY_TEXTURE_TURN_MAX=64` | Texturas que não mudam são conferidas com menos frequência |
| `VICTORY_TEXTURE_BLIND_ONCE=1` | Cada textura é conferida no máximo uma vez por frame |
| `VICTORY_RAYMISS_SKIP=1` | Pula o passe de raios perdidos dos reflexos com RT desligado (mais rápido, mas deixa manchas escuras na água) |
| `VICTORY_SCOPED_BARRIERS=1` | Barreiras por recurso (a opção do launcher). Faz a névoa piscar olhando para o sol |
| `VICTORY_NARROW_BARRIER=1` | Cada barreira de grupo dos compute shaders leva só o fence de UAV de que precisa (do Vesper). Na RX 6600 não muda nada (o driver já faz isso); pode ajudar em outras placas |
| `VICTORY_RDNA_WAVE32=1` | Em placas AMD RDNA, roda em wave32 os compute shaders wave64 que não trocam dados entre as duas metades da wave (do Vesper). Na RX 6600 nenhum dos shaders pesados se encaixa; pode ajudar em outras placas |
| `VICTORY_FAST_PUBLISH=1` | Os blocos de memória do jogo já conferidos são marcados como limpos sem a trava dos guards (do Darner, PR #314). Na RX 6600 não muda o FPS nem a espera pela trava; pode ajudar em outras máquinas |
| `VICTORY_HYBRID_OFFLOAD=1` | Em CPUs Intel com P-cores e E-cores (pelo menos 4 E-cores), o trabalho de fundo (pipelines, DirectStorage, uploads antecipados, sweep e as compilações do driver D3D) roda nos E-cores. No i5-12600K com RX 6600 não muda o FPS |
| `VICTORY_FIND_INDEX=1` | Acha em qual buffer do título cai um endereço por um índice (do Darner) em vez de percorrer até 64 buffers; mesma resposta, menos passos. No i5-12600K com RX 6600 não muda o FPS |

O launcher já liga estes sozinho; só mexa para mudar o valor:

| Switch | O que faz |
|---|---|
| `VICTORY_TEXTURE_ROOM_PERCENT` | Até quanto do orçamento de VRAM o pool de texturas pode ocupar (78 em placas de 8 GB) |
| `VICTORY_TEXTURE_KEEP_PERCENT` | Quanto do pool fica quando a VRAM aperta (65 em placas de 8 GB) |
| `VICTORY_SEND_BAR=1` | As cópias enviadas à placa ficam na própria VRAM, escrita pelo CPU via ReBAR |
| `VICTORY_SUBMIT_SPLIT=1` | Thread de envio paralela |
| `VICTORY_TITLE_AFFINITY=ignore` | Deixa o Windows escalonar as threads do jogo em CPUs híbridas (P/E cores) |

## Problemas comuns

- **Tela preta ou crash ao abrir:** atualize o driver da AMD e instale o Visual C++ 2015-2022 x64. No Windows 10, confira se a pasta `D3D12` está ao lado do `victory.exe`.
- **Travadas em áreas novas:** clique em **Aquecer shaders** de novo. Se a imagem quebrar depois de atualizar o driver, use **Ferramentas › Apagar cache** e depois **Aquecer**.
- **Texturas demorando ou VRAM estourando:** feche outros programas que usam a GPU (navegador, Discord com aceleração de hardware) e baixe `VICTORY_TEXTURE_ROOM_PERCENT`.
- **O jogo fecha no meio:** deixe o arquivo de paginação gerenciado pelo sistema, num SSD.

## Relatando problemas

Abra uma [issue](../../issues) com o que aconteceu, onde no jogo, a sua placa de vídeo e os três arquivos da sessão (`run-*.log`, `frames-*.csv` e `settings-*.txt`, da pasta `logs\`). Pull requests são bem-vindos.

Nunca anexe nem peça arquivos do jogo (executáveis, shaders extraídos, texturas, capturas de conteúdo do jogo) e não pergunte onde conseguir o jogo: veja [docs/asset-policy.md](docs/asset-policy.md).

## Compilando

Precisa do [Rust](https://rustup.rs) (a versão fica fixada em `rust-toolchain.toml`) e do Visual Studio Build Tools com "Desenvolvimento para desktop com C++". Use sempre o toolchain MSVC.

```powershell
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release --locked -p victory
cd launcher
cargo build --release
```

Saem `target\release\victory.exe` e `launcher\target\release\victory-launcher.exe` (na release ele se chama `Victory-Dub-Launcher.exe`). Coloque os dois na mesma pasta, junto com `fidelityfx\` (DLLs do AMD FidelityFX SDK) e, no Windows 10, `D3D12\` (`cargo xtask agility`).

## Créditos

- [Marvisak/VIctory](https://github.com/Marvisak/VIctory), a camada original.
- [eikkapine/victory-amd](https://github.com/eikkapine/victory-amd), o fork AMD de onde este saiu.
- [jaxe](https://github.com/eikkapine/jaxe), de onde veio a correção do travamento do envio (PR #132).
- [RAZDA4A-XEN](https://github.com/crossducking/RAZDA4A-XEN), Foxhound, Leila, VIctory-AMD-4K, VIctory-Near e VIctory-NVIDIA, de onde vieram vários ports.
- [Darner](https://codeberg.org/hatch/Darner), de onde vieram o `VICTORY_HEAP_TWIN`, o `VICTORY_TITLE_PRIORITY_MAX` e o `VICTORY_FAST_PUBLISH`.
- [Vilocity](https://codeberg.org/Voidopcode/Vilocity), de onde vieram o `VICTORY_ROOT_WINDOW_SPAN` e o rodízio das texturas (`VICTORY_TEXTURE_TURN_MAX`).
- [VIctory-Hydra](https://github.com/ToLIManl/VIctory-Hydra) e ReVIctory, de onde vieram o `VICTORY_TAKE_BLOCKS` e o `VICTORY_TITLE_SUBMIT_MERGE`.
- [Vesper](https://github.com/monte-alt/vesper), de onde vieram o `VICTORY_NARROW_BARRIER` e o `VICTORY_RDNA_WAVE32`.

## Licença

GPL-3.0, veja [LICENSE](LICENSE). As DLLs de terceiros distribuídas nas releases (AMD FidelityFX, Microsoft D3D12 Agility SDK) mantêm as próprias licenças. Sem afiliação com a Microsoft, a AMD ou o estúdio de qualquer jogo.
