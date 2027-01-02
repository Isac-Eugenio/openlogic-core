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
`protocol::Envelope` serializado em postcard (`PROTOCOL_VERSION = 13`).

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
- `SharedTags<N>`: um `AtomicU64` por valor (todos os escalares, inclusive `Double`/`Decimal`/`LInt`,
  cabem em 64 bits) + `scan_seq` (seqlock). Sem `Mutex`, sem cópia da tabela no scan.
- `Mailbox<N>`: fila SPSC lock-free (`heapless::spsc`) para `SetTag` vindos da IDE.
- `ScanCycle<N>`: um ciclo = drenar mailbox → *input image* (GPIO) → avaliar rungs
  (`Vm`) → *output image* (GPIO) → publicar (`begin_scan`/`end_scan`).
- `GpioIo`: os pinos do `esp-hal` são possuídos pelo setup/scan (ownership única).


## Tipos do CLP

O catálogo escalar fica em `openlogic_protocol::wire::DataType` (re-exportado por
`openlogic_core::model`) e os descritores compostos em
`openlogic_core::model::types::PlcType`.

| Tipo | Bits | Bytes | Categoria | Observação |
| --- | ---: | ---: | --- | --- |
| `BOOL` | 1 | 1 | Bool | booleano |
| `BYTE` | 8 | 1 | BitString | 0..255 |
| `WORD` | 16 | 2 | BitString | 0..65535 |
| `DWORD` | 32 | 4 | BitString | 0..2^32-1 |
| `LWORD` | 64 | 8 | BitString | 0..2^64-1 |
| `SINT` | 8 | 1 | SignedInteger | -128..127 |
| `INT` | 16 | 2 | SignedInteger | -32768..32767 |
| `DINT` | 32 | 4 | SignedInteger | 32 bits com sinal |
| `LINT` / `BIGINT` | 64 | 8 | SignedInteger | alias `BIGINT`/`INT64` |
| `USINT` | 8 | 1 | UnsignedInteger | alias `UINT8` |
| `UINT` | 16 | 2 | UnsignedInteger | alias `UINT16` |
| `UDINT` | 32 | 4 | UnsignedInteger | alias `UINT32` |
| `ULINT` | 64 | 8 | UnsignedInteger | alias `UINT64` |
| `REAL` | 32 | 4 | Float | IEEE 754 `f32` |
| `DOUBLE` / `LREAL` | 64 | 8 | Float | IEEE 754 `f64`; alias `LREAL`/`FLOAT64` |
| `DECIMAL` | 64 | 8 | Decimal | inteiro escalado por `DECIMAL_SCALE = 10_000` (4 casas) |
| `TIME` | 32 | 4 | Time | duração em ms |
| `DATETIME` | 64 | 8 | DateTime | data/hora UTC em ms desde 1970-01-01 (`i64`); aliases `DT`, `TIMESTAMP` |

Cada `DataType` expõe `info()` (`name`, `aliases`, `bits`, `bytes`, `signed`,
`category`) e helpers como `bits()`, `byte_size()`, `is_ordered()`,
`is_integer()`, `integer_range()`, `default_value()` e `from_name()`
(`"BIGINT"`, `"LReal"`, `"INT32"`, etc.).

### Estruturas compostas (`PlcType`)

- `Scalar(DataType)`;
- `Array { element, length }` — `ARRAY[0..length-1] OF T` (bits empacotados);
- `Struct { name, fields }` — UDT/STRUCT com até 64 campos;
- `Enum { name, base, variants }` — base inteira/bit string, até 64 variantes;
- `Text { max_len }` — `STRING[max_len]` com terminador.

Limites e validações: profundidade máxima 8, 4096 bytes por tipo, arrays não
vazios, campos/variantes únicos, variantes dentro do intervalo da base.
`Value` representa todos os escalares e `SharedTags` armazena até 64 bits por
tag com `AtomicU64`.

### Ações analógicas no Ladder

Novos blocos de ação (executam somente quando o rung está energizado):

- `MOV` (`Move`) — copia `args[0]` para o destino;
- `ADD`, `SUB`, `MUL`, `DIV`, `MOD` — operações binárias com dois operandos.

O destino é `element.operand` (precisa ser variável/tag local/global) e as
entradas ficam em `element.args`. Os operandos precisam ter o mesmo tipo do
destino; `Bool` e `Time` não participam de aritmética (apenas `MOV`). Inteiros e
bit strings usam aritmética com wrap no tamanho do tipo; `Real`/`Double` usam
IEEE 754; `Decimal` opera no inteiro escalado por `DECIMAL_SCALE`; divisão/resto
por zero retorna `VmError::DivideByZero`. No IR, a ação vira
`Instr::Math { op, args, dest }` com `MathOp`.

### Contadores IEC 61131-3 (`CTU`, `CTD`, `CTUD`)

Blocos de ação com estado persistente entre scans e detecção de borda de subida.
Os pinos ficam em `Element.args` na ordem da declaração IEC (índices em
`model::counters`); saídas precisam ser variáveis:

- **CTU** (`args = [CU, R, PV, Q, CV]`):
  - `CV` incrementa em borda de subida de `CU` (satura no máximo do tipo de `CV`);
  - `R` zera `CV` (prioridade sobre `CU`);
  - `Q := CV >= PV`.
- **CTD** (`args = [CD, LD, PV, Q, CV]`):
  - `LD` carrega `CV := PV` (prioridade sobre `CD`);
  - `CV` decrementa em borda de subida de `CD` (satura no mínimo do tipo);
  - `Q := CV <= 0`.
- **CTUD** (`args = [CU, CD, R, LD, PV, QU, QD, CV]`):
  - `R` zera (`CV := 0`) com prioridade sobre `LD`;
  - `LD` carrega `CV := PV`;
  - bordas de `CU` incrementam e de `CD` decrementam (bordas simultâneas se cancelam);
  - `QU := CV >= PV` e `QD := CV <= 0`.

`PV`/`CV` aceitam qualquer tipo inteiro/bit string (`Byte`, `Word`, `SInt`, `Int`,
`DInt`, `LInt`, `USInt`, `UInt`, `UDInt`, `ULInt`) desde que do mesmo tipo; `CU`,
`CD`, `R`, `LD`, `Q`, `QU`, `QD` são `Bool`. O estado é separado do código:
cada `Instr::Counter` usa um índice local `state`, e o `Vm` mantém instâncias de
estado persistentes por ponto de chamada (`InstanceState`). Duas chamadas de uma
mesma função em pontos diferentes têm contadores/instâncias independentes, e
chamadas aninhadas criam sub-instâncias por instância pai. No IR a ação vira
`Instr::Counter`.

### Temporizadores IEC 61131-3 (`TON`, `TOF`, `TP`)

Blocos de ação com estado persistente e tempo controlado por `dt_ms`, o intervalo
desde o scan anterior. Os pinos ficam em `Element.args`:
`[IN, PT, Q, ET]` (índices em `model::timers`); `Q` e `ET` precisam ser variáveis
(`Bool` e `Time`), `PT` é `Time` (variável ou literal `Value::Time(ms)`).

- **TON** — atraso na energização:
  - com `IN = true`, conta `ET` até `PT` (satura em `PT`);
  - `Q = true` quando `ET >= PT`; com `IN = false`, `ET = 0` e `Q = false`.
  - A borda de subida inicia `ET = 0`; o `dt_ms` da chamada de início não é somado.
- **TOF** — atraso na desenergização:
  - `IN = true` mantém `Q = true` e `ET = 0`;
  - na queda de `IN`, inicia atraso: `Q` permanece `true` e `ET` conta até `PT`;
  - ao atingir `PT`, `Q = false` e `ET = PT`.
- **TP** — pulso:
  - borda de subida de `IN` (com pulso inativo) inicia pulso com `Q = true` e `ET = 0`;
  - `Q` permanece `true` por `PT` mesmo se `IN` cair; nova borda durante o pulso é ignorada;
  - ao atingir `PT`, `Q = false` e `ET = PT`; novo pulso exige nova borda após `IN` cair.

Os temporizadores rodam apenas quando o rung está energizado. O IR usa
`Instr::Timer { kind, state, input, pt, q, et }` com `TimerKind::{Ton, Tof, Tp}`.
O avanço de tempo é passado explicitamente por `Vm::eval_rungs_with_dt`,
`Vm::scan_cycle_with_dt` ou `ScanCycle::run_once_with_dt` (os métodos sem `dt`
usam `dt = 0`).

### Instâncias de estado (timers/contadores)

O código compilado (`FunctionCode`) não carrega mais o estado em si. O `Vm`
mantém uma árvore de `InstanceState` (raiz = main; cada `Instr::Call` tem um
`instance_slot` local que aponta para uma instância filha persistente). Assim:

- `TON_1` e `TON_2` em pontos de chamada diferentes têm `ET`, `Q` e memória de
  borda próprios;
- duas chamadas da mesma função FC a partir de degraus diferentes não
  compartilham temporizador/contador;
- funções aninhadas herdam a instância do chamador (sub-instância por chamada);
- um mesmo ponto de chamada mantém seu estado entre scans, como um FB;
- `state` em `Instr::Timer`/`Instr::Counter` é um índice local da instância.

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
