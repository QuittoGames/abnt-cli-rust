# ADR 006 — Registro de Templates (Builtin + Usuário)

**Status:** Aceito
**Data:** 2026-12-22
**Contexto:** ABNT Engine — seleção, busca e injeção de templates pela CLI

## Context

O ABNT Engine tinha um único caminho de template: `ABNT_TEMPLATE` ou o
fallback fixo `templetes/template.tex`. Já existiam dois templates
(`template.tex` e `template-canello-marques.tex`), mas não havia forma
padrão de descobri-los, alternar entre eles, buscar por características
ou registrar templates próprios (de outras instituições) sem editar
código.

O DEV pediu um registro de templates com índice JSON, carregamento em
memória (`HashMap`), busca, troca e injeção via CLI, além de interface
interativa (TUI) com preview.

## Options

### Persistência do registro

- **A)** Só no repo (`templetes/index.json`).
- **B)** Só global do usuário (`%APPDATA%\abnt` / `~/.config/abnt`).
- **C)** Híbrido: builtins versionados no repo + templates do usuário
  em diretório gerenciado, mesclados em runtime.

### Semântica de "adicionar/criar próprio"

- **A)** Apenas registrar caminho existente.
- **B)** Copiar `.tex` para um store gerenciado.
- **C)** **B** + scaffold a partir do template base.

### Seleção no render

- **A)** Só flag por execução.
- **B)** Só template ativo persistente.
- **C)** Ambos: ativo persistente + flag one-shot + injeção no YAML do
  `.qmd`.

### Busca

- **A)** Só metadados do índice.
- **B)** Metadados + full-text no conteúdo `.tex`.

## Proposal

Registro híbrido com índice JSON (`templetes/index.json` para builtins e
`<user_dir>/index.json` para usuário), cada entrada contendo metadados,
aliases, tags, caminho relativo, `sha256` e conteúdo indexado. O índice é
reindexado automaticamente quando o hash do `.tex` diverge, e carregado em
`HashMap` por id normalizado + mapa de aliases (lookup O(1)) + índice
invertido para busca.

Subcomandos `abnt template`: `list`, `search`, `use`, `inject`, `add`,
`create`, `remove`, `info`, `preview`, `path`, `reindex` e `tui`. `add`
copia `.tex` + `components/`; `create` faz scaffold do template base (ou
`--from`). `use <id>` define o ativo; `use/inject <id> <doc.qmd>` grava
`format.pdf.template` absoluto no YAML do `.qmd`. Colisão de id é erro por
padrão; `--force` sobrescreve/sombreia builtin.

Precedência final no render: `ABNT_TEMPLATE` > `--template` > YAML do
`.qmd` > template ativo > base (`abnt`). Quando o YAML define template, o
runner não passa `--template` ao Quarto.

## Decision

Aceito pelo DEV em 2026-12-22 (grilling):

- **C** híbrido; builtins `abnt` (base/default) e `canello-marques`
  (selecionável, não default).
- **C** para criação/registro (`add` copia `.tex` + `components/`;
  `create` gera scaffold).
- **C** para seleção (ativo persistente + flag + injeção no `.qmd`).
- **B** para busca (metadados + full-text, case/acento-insensitive, com
  ranking e snippet).
- TUI em `ratatui`/`crossterm` com busca ao vivo, preview textual
  (metadados + traços extraídos do `.tex` + trecho com highlight) e
  renderização real em PDF (`r`), mais `template preview --render`.
- Índice JSON com `content` + `sha256` e reindexação automática.
- Colisão de id = erro; `--force` para sobrescrever/sombrear builtin.
- A flag explícita `--template` vence o YAML do `.qmd` (o YAML é o padrão
  persistente do projeto; `ABNT_TEMPLATE` continua tendo prioridade
  máxima).

## Consequences

**Positivas**

- Troca de template sem editar código; builtins versionados e templates
  próprios persistem por usuário.
- Busca rápida por metadados e conteúdo, com acento-insensibilidade.
- Preview real valida o template antes de usar no documento.
- Compatibilidade preservada: `ABNT_TEMPLATE` e o fallback base continuam
  funcionando.

**Negativas / Limitações**

- O runner deixou de ser 100% stateless: existem índices JSON (repo e
  usuário) e cópias de templates no store do usuário.
- O parser de YAML cobre `format.pdf.template` em bloco (e `format: pdf`
  escalar); YAMLs com estruturas mais exóticas (flow mapping aninhado)
  não são reescritos.
- O preview depende de Quarto + LaTeX no `PATH` (herdado do wrapper).
- A TUI exige terminal interativo; em CI/pipe cai para `list`.
- Seis dependências novas no runner: `serde`, `serde_json`, `regex`,
  `sha2`, `ratatui`, `crossterm`.

## References

1. Código: `runner/src/templates/`, `runner/src/ui/`,
   `runner/src/service/{cli,yaml,preview,egine}.rs`.
2. Índice builtin: `templetes/index.json`.
3. ADR 003 (separação motor/política), ADR 005 (resultado anterior).
