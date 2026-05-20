# REST Client for Zed

MVP de uma extensão para usar arquivos `.http` e `.rest` no Zed, inspirado na extensão REST Client do VS Code.

## O que já tem

- Linguagem `HTTP` para arquivos `.http` e `.rest`.
- Highlight básico para requests.
- Snippets para `GET` e `POST` JSON.
- CLI `zed-http-client` para executar a request onde o cursor está.

## Instalar como extensão dev

No Zed:

1. Abra a command palette.
2. Rode `zed: install dev extension`.
3. Selecione esta pasta: `/home/matheus/www/zed-rest-client`.

## Build da CLI

```sh
cargo build -p zed-http-client
```

O binário fica em:

```txt
/home/matheus/www/zed-rest-client/target/debug/zed-http-client
```

## Configurar o Send Request

O jeito mais simples e rodar o instalador da task:

```sh
/home/matheus/www/zed-rest-client/target/debug/zed-http-client --install-zed-task
```

Isso cria ou atualiza `~/.config/zed/tasks.json` com a task `Send HTTP Request`.

Depois rode `zed: reload window` no Zed.

Configuracao manual equivalente:

Crie ou edite `.zed/tasks.json` no projeto onde você usa arquivos `.http`:

```json
[
  {
    "label": "Send HTTP Request",
    "command": "/home/matheus/www/zed-rest-client/target/debug/zed-http-client",
    "args": ["--file", "$ZED_FILE", "--line", "$ZED_ROW"],
    "tags": ["http-request"],
    "reveal": "no_focus",
    "save": "current"
  }
]
```

Opcionalmente, adicione um atalho no `keymap.json` do Zed:

```json
{
  "context": "Editor && extension == http",
  "bindings": {
    "ctrl-alt-r": ["task::Spawn", { "task_name": "Send HTTP Request" }]
  }
}
```

## Exemplo

```http
@BASE_URL = https://jsonplaceholder.typicode.com
@TOKEN = example-token

### List users
GET {{BASE_URL}}/users
Authorization: Bearer {{TOKEN}}

### Create user
POST {{BASE_URL}}/users
Content-Type: application/json
Authorization: Bearer {{TOKEN}}

{
  "name": "Matheus",
  "token": "{{TOKEN}}"
}
```

Coloque o cursor dentro da request e rode a task `Send HTTP Request`.

Com a extensão instalada e a task usando o tag `http-request`, o Zed também pode mostrar o ícone inline de runnable na linha do método HTTP.

## Variaveis

Variaveis inline usam o formato `@NOME = valor` e podem ser referenciadas com `{{NOME}}` em URL, headers e body:

```http
@BASE_URL = http://localhost:3333
@TOKEN = abc123

### Calendars
GET {{BASE_URL}}/calendars
Authorization: Bearer {{TOKEN}}
```

Se uma variavel nao existir no arquivo, a CLI tenta ler uma variavel de ambiente com o mesmo nome. Se nao encontrar, a request falha com `missing variable`.

## Limitações atuais

- Sem environments ainda.
- A resposta aparece no terminal integrado do Zed.
- O indicador inline via `runnables.scm` pode precisar de ajuste conforme os nomes reais dos nós da grammar Tree-sitter.
