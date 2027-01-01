# openlogic-core

Núcleo do OpenLogic Studio: modelo de programas, compilação para IR, interpretador de
scan cíclico, geração de código e comunicação com o ESP32 via postcard + COBS.

## Estrutura

```
crates/
├── protocol/   no_std — tipos de fio, mensagens, framing COBS, target setup, versão
├── core/       no_std + alloc — model/, ir/, compile/, runtime/, codegen/, service.rs
└── transport/  trait Transport + serialport + runner do esp-generate (feature "desktop") + mock

tests/          testes de integração (protocolo, scan cycle, GPIO, seqlock, target)
examples/       programas de exemplo
firmware/       binário esp-hal para esp32c3 (USB Serial/JTAG + ScanCycle + GPIO)
```

A IDE (egui/eframe) fica em `openlogic-studio` e fala com este core apenas por
`protocol::Envelope` serializado em postcard (`PROTOCOL_VERSION = 4`).

## Setup do alvo (`esp-generate`)

`Program.target: TargetSetup` (também presente no `IrProgram`) guarda:

- `chip`: `EspChip` (esp32, c2, c3, c5, c6, c61, h2, s2, s3, s31, p4);
- `module`: módulo/placa opcional, validado contra a tabela `MODULES` e o chip;
- `options`: periféricos/configurações fora do default (`Wifi`, `BleTrouble`, `Embassy`,
  `Defmt`, `Log`, `ProbeRs`, `Wokwi`, ...).

`TargetSetup::normalized()` valida incompatibilidades e completa dependências
implícitas (ex.: `wifi` → `unstable-hal`, `embassy`, `alloc`). A partir disso:

- `openlogic_core::codegen::esp_generate::args()` / `command_string()` montam o comando;
- `openlogic_transport::esp_generate::run()` executa `esp-generate` passando argv direto
  ao processo (sem shell), criando `<output_dir>/<project_name>`.

Exemplo gerado:

```
esp-generate --headless --skip-update-check \
  -o esp32c3 -o esp32c3-mini-1 \
  -o unstable-hal -o alloc -o embassy -o wifi \
  -O <dir_existente> openlogic_fw
```

## Modelo de concorrência (scan cíclico)

- `TagMeta`: nome, tipo, valor inicial e `Option<Binding>` (ex.: `GpioConfig` com
  pin/direção/pull), imutáveis depois do `LoadIr` — zero lock.
- `SharedTags<N>`: um `AtomicU32` por valor (`Bool`/`Int`/`Real`/`Time` cabem em 32 bits)
  + `scan_seq` (seqlock). Sem `Mutex`, sem cópia da tabela no scan.
- `Mailbox<N>`: fila SPSC lock-free (`heapless::spsc`) para `SetTag` vindos da IDE.
- `ScanCycle<N>`: um ciclo = drenar mailbox → *input image* (GPIO) → avaliar rungs
  (`Vm`) → *output image* (GPIO) → publicar (`begin_scan`/`end_scan`).
- `GpioIo`: os pinos do `esp-hal` são possuídos pelo setup/scan (ownership única).


## Ramos paralelos no Ladder

A rung pode usar a grade `(col, row)` para montar lógica série-paralela:

- `row = 0` é a pista principal; `row > 0` são ramos paralelos abaixo dela.
- O **split** é implícito: quando um ramo tem seu primeiro elemento na coluna
  `c`, ele recebe o power flow da pista pai no início dessa coluna.
- O **merge** é explícito: um `LadderElementKind::Or` **sem operandos**
  (`args`, `operand` e `rhs` vazios) na pista pai combina o power flow da pista
  pai com o da pista `row + 1`. Um OR com argumentos continua sendo a porta
  lógica OR booleana.
- Condições em série viram `AND`; ramos fechados pelo OR estrutural viram
  `OR` no IR (`Instr::Or`). Ações podem ficar em qualquer pista e usam o power
  flow da sua pista na coluna em que aparecem.
- Rungs sem `row > 0` e sem OR estrutural continuam no caminho linear legado.

Exemplo de `(A OR B) AND C -> M`:

```text
row 0: ──[A]──┐
              ├──[OR]──[C]──(M)
row 1: ──[B]──┘
```

Erros de compilação específicos: `DuplicateCell`, `SkippedLane`,
`UnclosedBranch`, `MergeWithoutBranch`, `BranchElementAfterMerge` e
`ExpressionTooDeep`.

## Validação

```bash
cargo test --offline
```
