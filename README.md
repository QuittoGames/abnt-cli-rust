# ABNT Engine

CLI wrapper Rust + Quarto + LuaLaTeX para renderizar `.qmd` em PDFs no padrão
ABNT brasileiro (NBR 14724:2011), usando a classe LaTeX [`abntex2`](https://github.com/abntex/abntex2).

---

## Quick Start

```bat
abnt.bat document.qmd
```

Pré-requisitos: Rust (cargo), Quarto, TeX Live (ou MiKTeX) com LuaLaTeX.

---

## Features

- Registro híbrido de templates (builtins no repo + templates próprios do
  usuário) com índice JSON, busca full-text e troca via CLI/TUI.
- Resolução de template: `ABNT_TEMPLATE` > `--template` > YAML do `.qmd` >
  template ativo > base (`template.tex`).
- Detecção automática de `.bib` único no diretório do projeto (do `.qmd`; cross-platform, Rust nativo).
- Injeção de `--metadata bibliography=...` para o Quarto.
- Integração Windows via `abnt.bat` e Linux/macOS via `abnt.sh` (compilam o
  runner se necessário e repassam todos os argumentos).
- Runner Rust cross-platform com exit codes corretos (não-zero em falha).
- TUI interativa (`ratatui`/`crossterm`) com busca ao vivo, preview textual
  e renderização real do template em PDF.
- Testes unitários e de integração para registro, busca, YAML, traits,
  precedência e descoberta de arquivos.
- Política ABNT separada em `abnt-header.tex` (NBR 14724:2011).
- Macros para figuras, tabelas, equações, listagens.
- Listas pré-textuais (ilustrações, tabelas, quadros).
- 13 fixtures de validação cobrindo todos os elementos.

---

## Decisões Arquiteturais

| Decisão | Status | ADR |
|---|---|---|
| BibLaTeX + biblatex-abnt (mantido) vs CSL (removido) | Aceito | [001](docs/decisions/001-bibliografia-biblatex-vs-csl.md) |
| NBR 14724:2011 + legenda 12pt / fonte 10pt | Aceito | [002](docs/decisions/002-norma-e-fonte-legenda.md) |
| Separação motor (template.tex) vs política (abnt-header.tex) | Aceito | [003](docs/decisions/003-separacao-motor-politica.md) |
| Listas pré-textuais geradas automaticamente | Aceito | [004](docs/decisions/004-listas-pre-textuais-automaticas.md) |
| Resultado final dos 8 commits | Aceito | [005](docs/decisions/005-resultado-final.md) |
| Registro de templates (builtin + usuário) | Aceito | [006](docs/decisions/006-registro-de-templates.md) |

Para a arquitetura completa, ver [`docs/specs/abnt-engine-architecture.md`](docs/specs/abnt-engine-architecture.md).
Para o histórico detalhado, ver [`CHANGELOG.md`](CHANGELOG.md).

---

## Macros ABNT Disponíveis (abnt-header.tex)

### Fonte de ilustração/tabela (NBR 14724:2011 §5.8 + 14724:2024 §5.8)

```latex
${ \fonteElaborado }$                       -> "Fonte: Elaborado pelo próprio autor."
${ \fonteAdaptado{LAMPORT (1994, p. 50)} }$ -> "Fonte: Adaptado de LAMPORT (1994, p. 50)."
${ \fonteRetirado{XYZ (ano)} }$             -> "Fonte: Retirado de XYZ (ano)."
${ \fonteTraduzido{XYZ (ano)} }$            -> "Fonte: Traduzido de XYZ (ano)."
```

### Listas pré-textuais

```latex
::: {.raw-latex}
\listadeilustracoes    % NBR 14724 §4.2.1.9 — lista de figuras
\listadetabelas        % NBR 14724 §4.2.1.8 — lista de tabelas
\listadequadros        % NBR 14724 §4.2.1.10 — lista de quadros (reservado)
:::
```

**Nota:** A partir de Commit 7, `\listadeilustracoes` e `\listadetabelas` são
geradas automaticamente no template após o sumário. Não é necessário
chamá-las manualmente.

### Tabela ABNT (NBR 14724 §5.9)

Pandoc-Crossref gera automaticamente caption "Tabela N – Título" com
formato ABNT (caption 12pt, fonte 10pt).

### Equações (NBR 14724 §5.10)

```markdown
$$
E = mc^2
$$ {#eq-einstein}
```

Numeração automática: (1), (2), ...

### Listagens (código)

```python
#| label: lst-exemplo
#| caption: "Exemplo de código"
print("Hello")
```

Pandoc-Crossref gera ambiente `figure` com caption "Listagem N".

---

## Project Structure

```
ABNT/
├─ abnt.bat                       # Windows launcher (repassa todos os args)
├─ abnt.sh                        # Linux/macOS launcher
├─ CHANGELOG.md                   # Histórico de mudanças
├─ README.md                      # Este arquivo
├─ docs/
│  ├─ decisions/                  # 6 ADRs (registro de decisões)
│  ├─ research/                   # Research reports
│  └─ specs/                      # Estratégia de testes + arquitetura
├─ runner/                        # Rust binary
│  ├─ src/
│  │  ├─ main.rs                  # Entry: delega para service::cli
│  │  ├─ service/
│  │  │  ├─ cli.rs                # Parsing de topo + dispatch render/template
│  │  │  ├─ egine.rs              # Resolução de template + chamada Quarto
│  │  │  ├─ yaml.rs               # Extração/injeção de format.pdf.template
│  │  │  └─ preview.rs            # Prévia real em PDF (Quarto)
│  │  ├─ templates/
│  │  │  ├─ config.rs             # Contexto (repo/user dirs, env overrides)
│  │  │  ├─ model.rs              # TemplateEntry, IndexFile, ResolvedEntry
│  │  │  ├─ index.rs              # Load/save/reindex (sha256 + content)
│  │  │  ├─ registry.rs           # HashMap + aliases + índice invertido
│  │  │  ├─ search.rs             # Busca full-text + metadados com ranking
│  │  │  ├─ traits.rs             # Extração de traços do .tex
│  │  │  ├─ store.rs              # add / create / remove no store do usuário
│  │  │  ├─ text.rs               # fold de acentos, tokens, slug, id
│  │  │  └─ commands.rs           # Subcomandos `abnt template ...`
│  │  ├─ ui/
│  │  │  ├─ rich.rs               # Tabelas, cores ANSI, preview textual
│  │  │  └─ tui.rs                # TUI ratatui/crossterm
│  │  └─ utils/
│  │     └─ environment.rs        # Arg builder + .bib discovery
│  ├─ tests/
│  │  ├─ template_canello_marques.rs  # 3 testes de integração
│  │  ├─ t.qmd                    # Example .qmd
│  │  ├─ fixtures/                # 13 fixtures .qmd + script smoke-test
│  │  │  ├─ figures/              # Figuras, tabelas, equações, etc.
│  │  │  ├─ references/refs.bib   # Fixture BibLaTeX
│  │  │  └─ smoke-test.ps1        # Camada 2 (renderização)
│  │  └─ t.pdf                    # Last rendered PDF
│  ├─ Cargo.toml
│  └─ target/
├─ templetes/
│  ├─ index.json                  # Índice builtin (metadados + content + sha256)
│  ├─ template.tex                # LaTeX template (motor estrutural, id `abnt`)
│  ├─ template-canello-marques.tex# Variante escolar (id `canello-marques`)
│  └─ components/abnt-header.tex  # Política ABNT (NBR 14724:2011)
└─ Legacy/                        # Historical artifacts
   ├─ csl/                        # Moved here 2026-09-01 (orphan)
   ├─ abnt.bat
   ├─ inter.pdf
   └─ template.tex
```

---

## Requirements

### 1. Rust Toolchain
https://www.rust-lang.org/tools/install

### 2. Quarto
https://quarto.org/docs/get-started/

### 3. LaTeX Distribution (com LuaLaTeX)
- **TeX Live** (recomendado): https://www.tug.org/texlive/
- **MiKTeX**: https://miktex.org/download

---

## How it works

```
   .qmd ──┐
          │
   runner.exe ─→ carrega registro (templetes/index.json + índice do usuário)
          │        ├─ reindexa por sha256 (metadados + conteúdo + busca full-text)
          │        └─ HashMap por id/alias (O(1)) + índice invertido
          │
          ├─ resolve template (ABNT_TEMPLATE | --template | YAML | ativo | base)
          ├─ detecta .bib único no dir do projeto ────────┐
          │                                               │
          └─ constrói: quarto render <qmd>                │
                       --metadata bibliography=<file>     ├──→ Quarto → Pandoc → LuaLaTeX → PDF
                       --template <path> (se não veio do YAML) ┘
```

### Ordem de resolução do template

1. **Env var `ABNT_TEMPLATE`** (caminho de arquivo `.tex`; prioridade máxima).
2. **Flag `--template <id|caminho>`** (one-shot; id/alias do registro ou caminho direto).
3. **YAML do `.qmd`** (`format.pdf.template`, normalmente injetado por `abnt template inject`).
   Nesse caso o runner **não** passa `--template` ao Quarto (o YAML é o padrão do projeto).
4. **Template ativo** (`abnt template use <id>` → índice do usuário).
5. **Base** (`abnt` → `templetes/template.tex`).
6. **Erro claro** se nenhum caminho existir.

> Nota: `--template` explícito vence o YAML porque o YAML representa o padrão
> persistente do projeto; a flag serve como override de uma execução. Se você
> quiser outro template permanentemente no documento, use `template inject`.

### Resolução de bibliografia

- Procura por **exatamente um arquivo `.bib`** no diretório do projeto (onde está o `.qmd`).
- Se houver 0 ou >1 arquivos `.bib`, **não injeta** nada (decisão conservadora — evita ambiguidade silenciosa).
- O `.bib` detectado vira `--metadata bibliography=<filename>` para o Quarto.

---

## Usage

### Windows (recomendado)

```bat
abnt.bat document.qmd
```

O `.bat` automaticamente compila o runner se `target/release/runner.exe` não existir.

### Cross-platform (manual)

```bash
cd runner
cargo build --release
ABNT_TEMPLATE=/path/to/template.tex \
  ./target/release/runner "$PATH" document.qmd
```

### Templates (registro, troca e injeção)

```bat
abnt.bat document.qmd --template canello-marques   :: one-shot
abnt.bat template                                  :: TUI (ou lista em não-TTY)
abnt.bat template list
abnt.bat template search parskip
abnt.bat template info canello-marques
abnt.bat template use canello-marques              :: ativo persistente
abnt.bat template use canello-marques doc.qmd      :: injeta no YAML (format.pdf.template)
abnt.bat template inject canello-marques doc.qmd
abnt.bat template create minha-inst --institution "Minha Instituição" --tags escolar
abnt.bat template add C:\caminho\meu-template.tex --id meu --tags custom
abnt.bat template preview canello-marques --render :: gera PDF real de amostra
abnt.bat template remove minha-inst
abnt.bat template reindex
```

O registro é **híbrido**: templates embutidos em `templetes/index.json` (repo) e
templates do usuário em `%APPDATA%\abnt` (Windows) ou `~/.config/abnt` (Unix).
O índice JSON guarda metadados, aliases, `sha256` e o conteúdo do `.tex`; ao
carregar, o runner reindexa automaticamente quando o hash do arquivo muda.
`add` copia o `.tex` e a pasta `components/` irmã (se existir); `create` gera um
scaffold a partir do template base (`--from <id>` para derivar de outro).
Colisão de id é erro por padrão; `--force` sobrescreve/sombreia um builtin.

A TUI (`abnt template`) permite listar, buscar ao vivo, ler o preview textual
(metadados + traços extraídos do `.tex` + trecho), ativar com `u`, injetar em um
`.qmd` com `i`, renderizar a prévia real em PDF com `r` e abrir a ajuda com `?`.

### Variáveis de ambiente

| Variável | Descrição | Default |
|---|---|---|
| `ABNT_TEMPLATE` | Caminho completo para um `.tex` (prioridade máxima no render) | — |
| `ABNT_USER_DIR` | Diretório do índice/store do usuário | `%APPDATA%\abnt` / `~/.config/abnt` |
| `ABNT_REPO_DIR` | Raiz do repo para achar `templetes/` | ancestral do executável / CWD |

### Variáveis dinâmicas (template)

Definidas no YAML do `.qmd` e processadas pelo Pandoc no `template.tex`.

| Variável | Descrição | Default |
|---|---|---|
| `cidade` | Cidade exibida na capa e folha de rosto | "São Paulo" (fallback) |
| `date` | Data exibida na capa e folha de rosto | (Quarto default: `today`) |
| `author` | Autor(es) do documento | (Quarto default: nenhum) |
| `title` | Título do documento | (Quarto default: nome do arquivo) |

**Exemplo:**

```yaml
---
title: "Meu Trabalho de Conclusão"
author: "Fulano de Tal"
date: 2026-09-01
cidade: "Rio de Janeiro"
---
```

---

## Tests

```bash
cd runner
cargo test            # Linux/macOS
cargo +stable-x86_64-pc-windows-gnu test   # Windows sem link.exe do MSVC no PATH
```

**36 testes unitários + 3 de integração** cobrem:
- Descoberta de `.bib` e composição de args Quarto (`environment`).
- Registro de templates: índices JSON, reindexação por sha256, HashMap id/alias,
  busca full-text com dobra de acentos, traços extraídos do `.tex`.
- Resolução de template no render (`ABNT_TEMPLATE > --template > YAML > ativo > base`).
- Parser/injeção de YAML (`format.pdf.template`, preservando CRLF).
- Smoke test de renderização da TUI com `TestBackend`.
- Coerência da variante `canello-marques` (3 testes de integração).

Para validação visual (Camadas 2-6), ver [`docs/specs/testing-strategy.md`](docs/specs/testing-strategy.md).

---

## Notas de Migração (a partir de versões antigas)

- O caminho `D:\Research\ABNT\runner` hardcoded em `abnt.bat` foi corrigido para usar `%~dp0\runner` (portabilidade).
- O caminho `D:\Research\ABNT\templetes\template.tex` hardcoded em `main.rs` foi substituído por resolução via env var + fallback.
- `cmd /C dir | findstr ".bib"` foi substituído por `std::fs::read_dir` (cross-platform, sem command injection).
- O arquivo CSL órfão (`csl/associacao-brasileira-de-normas-tecnicas.csl`) foi movido para `Legacy/`.

---

## License

MIT
