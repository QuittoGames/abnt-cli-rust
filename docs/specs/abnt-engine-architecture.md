# ABNT Engine — Arquitetura Consolidada

Documento final pós-Commit 8. Descreve a arquitetura completa do ABNT Engine.

## Overview

ABNT Engine é um wrapper CLI que automatiza a renderização de documentos
Markdown/Pandoc (`.qmd`) em PDFs no padrão ABNT brasileiro (NBR 14724:2011)
usando LuaLaTeX + abntex2 + biblatex-abnt. Inclui um registro híbrido de
templates (builtin no repo + usuário) com busca full-text, troca por CLI/TUI e
injeção do template no YAML do `.qmd`.

## Goals and Non-Goals

### Goals

- ✅ Renderizar `.qmd` em PDF ABNT-compliant via Quarto.
- ✅ Detectar automaticamente template LaTeX e bibliografia BibLaTeX.
- ✅ Registrar, buscar, ativar, injetar e visualizar templates (CLI rica + TUI).
- ✅ Suportar templates de outras instituições e templates próprios do usuário.
- ✅ Suportar Windows (via .bat) e Linux/macOS (via cargo direto).
- ✅ Documentação ABNT-compliant out-of-the-box (sem configuração).
- ✅ Testes unitários + smoke test prontos para CI/CD.

### Non-Goals

- ❌ Edição visual de template (WYSIWYG).
- ❌ Geração de documentos que NÃO sejam `.qmd` (`.tex`, `.docx`, etc.).
- ❌ Multi-norma (suporte apenas a NBR 14724:2011 — não 2024).
- ❌ Publicação em servidor (CLI local apenas).

## Architecture

```
┌──────────────────────────────────────────────────────────┐
│                     ABNT Engine                           │
├──────────────────────────────────────────────────────────┤
│                                                            │
│  [abnt.bat] ─→ compila runner se necessário ─→ [runner]   │
│       ↓                                                   │
│  ┌────────────────────────────────────────────────────┐   │
│  │ runner.exe (Rust)                                   │   │
│  │   ├─ main.rs    → CLI parser                       │   │
│  │   └─ utils/                                        │   │
│  │      └─ environment.rs → arg builder + .bib disco │   │
│  └────────────────────────────────────────────────────┘   │
│       ↓                                                   │
│  Quarto CLI (chamada externa)                              │
│       ↓                                                   │
│  Pandoc (processamento .qmd → .tex)                       │
│       ↓                                                   │
│  LuaLaTeX (compilação .tex → .pdf)                        │
│       ↓                                                   │
│  biblatex-abnt (bibliografia ABNT)                       │
│       ↓                                                   │
│  abntex2 (formatação ABNT)                                │
│       ↓                                                   │
│  biber (processamento .bib)                               │
│       ↓                                                   │
│  [PDF ABNT-compliant]                                     │
│                                                            │
└──────────────────────────────────────────────────────────┘
```

## Modules

### `runner/`

CLI binary em Rust. Carrega o registro de templates, resolve o template do
render, detecta `.bib`, constrói args para Quarto e oferece a CLI/TUI de
templates.

**`runner/src/main.rs`** — entry point; delega para `service::cli::run` com
`$PATH` + argumentos.

**`runner/src/service/`**
- `cli.rs` — parser dos argumentos top-level: render (`<doc.qmd> [--template <id|caminho>]`),
  `template <subcomando>`, `--help`, `--version`.
- `egine.rs` — resolução do template no render (`ABNT_TEMPLATE > --template >
  YAML > ativo > base`), montagem de `TEXINPUTS` (dir do template + `templetes/`)
  e execução do `quarto render`.
- `yaml.rs` — parser/injeção de `format.pdf.template` no front matter do `.qmd`
  (caminho absoluto com `/`, preserva CRLF, não depende de crate YAML).
- `preview.rs` — gera `.qmd` de amostra (ou copia `--sample`) em
  `%TEMP%/abnt_preview/<slug>/`, renderiza o PDF real com o template escolhido
  e abre o PDF (exceto `--no-open`).

**`runner/src/templates/`**
- `model.rs` — `TemplateEntry`, `IndexFile`, `Source`, `ResolvedEntry`.
- `config.rs` — descoberta do repo (`ABNT_REPO_DIR` / ancestrais do exe / CWD) e
  do dir do usuário (`ABNT_USER_DIR` / `%APPDATA%\abnt` / `~/.config/abnt`).
- `index.rs` — load/save JSON, `sha256`, reindexação por hash, seed dos builtins.
- `registry.rs` — merge builtin+usuário em `HashMap` por id normalizado + mapa
  de aliases + índice invertido; `active`, busca, `set_active`.
- `search.rs` — ranking e snippets (metadados + full-text, dobra de acentos).
- `text.rs` — fold de acentos, tokens, slug, validação de id.
- `traits.rs` — extração de traços do `.tex` (classe, opções, fonte, parskip,
  parindent, capa/folha/sumário, `\input`, biblatex/style, tamanho).
- `store.rs` — `add` (copia `.tex` + `components/`), `create` (scaffold),
  `remove`; colisão de id é erro salvo `--force`.
- `commands.rs` — subcomandos `abnt template ...`.

**`runner/src/ui/`**
- `rich.rs` — tabelas/cores ANSI, busca, info/preview textual e highlight de LaTeX.
- `tui.rs` — TUI `ratatui`/`crossterm`: lista + busca ao vivo, preview,
  ativar (`u`), injetar em `.qmd` (`i`), renderizar PDF (`r`), ajuda (`?`).

**`runner/src/utils/environment.rs`** — Lógica de detecção/args.
- `discover_bib_in(dir) -> Option<String>` — busca `.bib` único (case-insensitive).
- `get_template(path) -> Option<String>` — verifica se template existe.
- `get_bibliografy(dir) -> Option<String>` — wrapper sobre `discover_bib_in`.
- `build_opts(qmd, project_dir, template_path_opt) -> Vec<String>` — constrói args Quarto.
- `build(qmd, template_dir, template_path) -> Vec<String>` — wrapper de compatibilidade.

**`runner/tests/`** — 3 testes de integração (`template_canello_marques.rs`).

### `templetes/`

Templates LaTeX e índice builtin.

**`templetes/index.json`** — Índice JSON (schema_version 1) dos templates
builtin (`abnt`, `canello-marques`) com metadados, aliases, tags, `sha256` e
conteúdo indexado (atualizado automaticamente).

**`templetes/components/`** — Componentes compartilhados (`abnt-header.tex`,
`images.tex`), resolvidos via `TEXINPUTS`.

**`templetes/template-canello-marques.tex`** — Variante escolar (capa própria,
`parskip` 6pt).

**`templetes/template.tex`** — Motor estrutural (286 linhas).
- Carrega `abntex2` (classe ABNT).
- Carrega `biblatex` com `style=abnt`.
- Setup de idioma (babel + fontspec).
- Setup de geometria, paginação, parágrafos.
- VS Code dark theme para código (override Pandoc Highlighting).
- Helpers Pandoc (tightlist, LTcaptype, CSLReferences removidas em Commit 2).
- Carrega `\input{abnt-header}` (Commit 4).
- Estrutura pré-textual: capa, folha de rosto, sumário, listas pré-textuais, conteúdo, bibliografia.

**`templetes/abnt-header.tex`** — Política ABNT (140 linhas).
- Pacotes: `subcaption` para subfiguras.
- Macros de fonte: `\fonteElaborado`, `\fonteAdaptado`, `\fonteRetirado`, `\fonteTraduzido`.
- Listas pré-textuais: `\listadeilustracoes`, `\listadetabelas`, `\listadequadros`.
- Tabela ABNT: `\tabelaIBGE` + `\captionsetup[table]`.
- Equação: ambiente LaTeX nativo.
- Listagem: `\captionsetup[listing]`.

### `runner/tests/fixtures/`

13 fixtures `.qmd` + 4 imagens placeholder.

### `docs/`

- `docs/decisions/` — 6 ADRs.
- `docs/research/` — relatório de pesquisa original.
- `docs/specs/` — estratégia de testes + arquitetura.
- `docs/ai/` — workspace AI (não usado).

### Registro de Templates

```
Registro (runtime)
├── builtin: <repo>/templetes/index.json
│   ├── abnt (template.tex)          [default]
│   └── canello-marques (template-canello-marques.tex)
└── usuário: %APPDATA%\abnt (ou ~/.config/abnt)
    ├── index.json  (schema_version, active, templates[])
    └── templates/<id>/template.tex (+ components/)

TemplateEntry
├── id, name, institution, description
├── tags[], aliases[]
├── file (relativo ao index.json)
├── sha256, content (reindexação automática)
└── origem: builtin | user (user pode sombrear builtin com --force)
```

## Domain Model

```
Documento ABNT
├── Metadata
│   ├── title (string)
│   ├── author (string)
│   ├── date (date)
│   ├── cidade (string, default "São Paulo")
│   └── bibliography (path, opcional)
├── Pré-textual
│   ├── Capa
│   ├── Folha de rosto
│   ├── Sumário
│   ├── Lista de ilustrações (sempre gerada)
│   └── Lista de tabelas (sempre gerada)
├── Conteúdo (textual)
│   ├── Capítulos
│   ├── Figuras (com fonte ABNT)
│   ├── Tabelas (com fonte ABNT)
│   ├── Equações (numeradas)
│   └── Listagens de código
└── Pós-textual
    └── Referências (BibLaTeX-abnt)
```

## Data Flow

```
1. Usuário executa: abnt.bat document.qmd [--template <id|caminho>]
2. abnt.bat compila runner se target/release/runner.exe não existe.
3. runner é invocado com $PATH (ambiente) + args.
4. runner carrega o registro:
   a. índice builtin do repo (reindexa por sha256; seed se ausente)
   b. índice do usuário (reindexa por sha256)
   c. merge em HashMap id/alias + índice invertido
5. runner resolve template:
   ABNT_TEMPLATE > --template > YAML (format.pdf.template) > ativo > base
   - se o YAML define template, --template NÃO é passado ao Quarto
6. runner descobre .bib único no dir do projeto (se houver).
7. runner constrói args:
   [render, document.qmd,
    --metadata bibliography=<bib>,   (se .bib detectado)
    --template <template_path>]      (se a fonte não for o YAML)
   com TEXINPUTS = dir(template) + <repo>/templetes.
8. runner executa `quarto render` com esses args.
9. Quarto → Pandoc → LuaLaTeX → PDF.
10. PDF gerado em <dirname(document.qmd)>/<basename(document.qmd)>.pdf.
```

Fluxo de troca/injeção:

```
abnt template use <id> <doc.qmd>  → edita YAML: format.pdf.template = "<abs>/..."
abnt template preview <id> --render → .qmd sintético → Quarto → PDF de amostra
abnt template (TUI)               → listar/buscar/preview/ativar/injetar/renderizar
```

## Application Flow (Renderização)

```
.qmd (input)
   ↓
Quarto CLI
   ↓
Pandoc (processa metadata + crossref)
   ↓
.tex (intermediário com template.tex)
   ↓
LuaLaTeX (compila .tex)
   ↓
PDF (output)
```

## APIs

### Rust (interno)

Não há API pública — apenas CLI.

### Pandoc Template (template.tex)

Variáveis reconhecidas:

| Variável | Tipo | Default |
|---|---|---|
| `$title$` | string | (Quarto default) |
| `$author$` | string | (Quarto default) |
| `$date$` | date | (Quarto default) |
| `$cidade$` | string | "São Paulo" |
| `$bibliography$` | path | (vazio, sem refs) |
| `$body$` | markdown | (Quarto default) |

### Pandoc Metadata (YAML do `.qmd`)

Mesmas variáveis acima + Quarto-specific:

| Variável | Efeito |
|---|---|
| `format: pdf: pdf-engine: lualatex` | Força LuaLaTeX |
| `format: pdf: keep-tex: true` | Mantém `.tex` intermediário |
| `format: pdf: toc: true` | Gera sumário |

## Persistence

- **Índice builtin:** `templetes/index.json` (versionado no repo; reindexado por
  sha256 — grava `sha256` + `content` quando o `.tex` muda).
- **Índice/store do usuário:** `%APPDATA%\abnt` (Windows) ou `~/.config/abnt`
  (Unix), com `index.json` e `templates/<id>/...`; sobrescrevível por `ABNT_USER_DIR`.
- O índice do usuário guarda `active` (template ativo) e as entradas criadas
  por `add`/`create`.
- O render em si continua sem estado próprio: lê os índices e gera o PDF.
- Preview real grava artefatos temporários em `%TEMP%/abnt_preview/<slug>/`.

## Error Handling

| Erro | Causa | Tratamento |
|---|---|---|
| Quarto não instalado | Exit 127 | Mensagem clara + exit 1 |
| Template não encontrado | Fonte inexistente/arquivo ausente | Mensagem clara + exit 1 |
| `ABNT_TEMPLATE` inválido | Arquivo inexistente | Erro explícito + exit 1 |
| Template do YAML ausente | Caminho relativo/absoluto não existe | Erro explícito + exit 1 |
| Múltiplos `.bib` | Ambiguidade | Não injeta bibliography + warning |
| Índice JSON inválido | JSON corrompido | Erro ao carregar registro; render cai em fallback com warning |
| `.tex` ausente no índice | Arquivo removido/movido | Warning de reindexação; template marcado `MISSING` na UI |
| Colisão de id em `add`/`create` | Id já existe (builtin/usuário/alias) | Erro + exit 1; `--force` sobrescreve/sombreia |
| LaTeX erro de compilação | Erro sintático .tex | Exit code do LuaLaTeX propagado |
| PDF não gerado | Erro fatal LuaLaTeX / Quarto | Exit code propagado + tail do stderr |

## Security

- **Command injection:** `Command::new("quarto")` em Rust (não shell).
- **Path traversal:** `Path::join` seguro (Rust stdlib).
- **Arbitrary code execution:** Pandoc-Crossref tem `--filter` flag — não usamos.
- **Supply chain:** Pinning de versões (Rust + Quarto + LuaLaTeX).

## Concurrency

- Single-threaded — cada `abnt.bat document.qmd` é uma execução isolada.
- Não há fila ou pool.

## External Integrations

- **Quarto** — CLI externa (chamada via `Command::new`).
- **Pandoc** — chamado por Quarto internamente.
- **LuaLaTeX** — chamado por Pandoc.
- **biblatex-abnt** — pacote LaTeX (CTAN).
- **abntex2 v1.9.7** — classe LaTeX (GitHub).

## Testing Strategy

Ver `docs/specs/testing-strategy.md`. Resumo:

- Camada 1 (cargo build/test) — ✅ automatizada, 36 unitários + 3 integração.
- Camada 2 (smoke-test) — ⏳ script pronto; render real já verificado
  manualmente com MiKTeX/LuaLaTeX (template base, variante e preview da TUI).
- Camada 3-6 — ⏳ manual, requer lualatex + inspeção visual.

## Deployment

N/A — ABNT Engine é CLI local, não há deployment.

## Operational Considerations

- **Quarto version:** recomendado Quarto >= 1.4 (Pandoc 3.x).
- **LuaLaTeX version:** TeX Live 2023+ ou MiKTeX 23+.
- **abntex2:** versão v1.9.7 (oficial, GitHub).
- **biblatex-abnt:** versão compatível com biblatex 3.19+.

## Known Limitations

1. Sem suporte a NBR 14724:2024 (regras mudaram; abntex2 não atualizado).
2. Sem suporte a Quadros via Pandoc-Crossref built-in.
3. Lista de ilustrações/tabelas sempre gerada (mesmo se vazia).
4. Compilação é lenta (~30s por documento típico) devido a biblatex + biber.
5. Windows-only para `abnt.bat`; cross-platform via `cargo run`.
6. Injeção de YAML cobre `format.pdf.template` em bloco (não reescreve YAML
   avançado/aninhado arbitrário); caminho injetado é absoluto da máquina.
7. Templates próprios precisam levar sua pasta `components/` (o `add`/`create`
   copia a pasta irmã/do base; `TEXINPUTS` também inclui `<repo>/templetes`).
8. TUI exige terminal interativo; em não-TTY `abnt template` cai para `list`.
9. `template preview --render` depende de Quarto + LuaLaTeX no `PATH`.

## Future Evolution

| Evolução | Esforço | Benefício |
|---|---|---|
| Migração NBR 14724:2024 | Alto | Compliance atualizado |
| Suporte a Quadros | Médio | Tipos adicionais de float |
| CI/CD pipeline | Médio | Validação automática |
| VS Code tasks | Baixo | UX melhor |
| Documentação online | Médio | Discoverability |

## References

1. ADRs: `docs/decisions/00{1..6}-*.md`.
2. Estratégia de testes: `docs/specs/testing-strategy.md`.
3. Relatório de pesquisa: `docs/research/abnt-image-injection-research.md`.
4. Histórico: `CHANGELOG.md`.
