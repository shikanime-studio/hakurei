# Settings

Every variable and flag of the programs. Nothing has to be set to run the game on
your own computer.

## Server

| Variable or flag              | Default         | Effect                                        |
| ----------------------------- | --------------- | --------------------------------------------- |
| `--addr`                      | `0.0.0.0:50051` | Address to listen on. Any but your own computer needs SSO or `--allow-insecure` |
| `--tls-cert`, `--tls-key`     | unset           | Serve TLS; both are required together         |
| `--allow-insecure`            | off             | Let others reach a server without sign-in     |
| `DATABASE_URL`                | unset           | Postgres; unset means in memory. The server waits a minute for it, and then exits |
| `HAKUREI_DB_CONNECTIONS`      | `16`            | Most connections to Postgres, plus two        |
| `HAKUREI_NODE_URL`            | unset           | Where other servers reach this one            |
| `GAMESERVER_NODE_URL`         | unset           | The same, set by the operator; it wins        |
| `GAMESERVER_STATUS_ADDR`      | unset           | Tell the operator about this server there     |
| `HAKUREI_SCENARIO`            | unset           | A duel to practise anywhere, such as `skirmish` |
| `HAKUREI_AI_PACE_MS`          | `600`           | Pause before each turn of the computer        |
| `HAKUREI_PACKS`               | `content/packs` beside the program, then `packs` in the repository | Folder with [content packs](content-packs.md) |
| `HAKUREI_MAX_CONCURRENT`      | `1024`          | See [Encrypt connections](transport-tls.md)   |
| `HAKUREI_RATE_PER_SEC`        | `100000`        | Most requests per second, for the whole process |
| `SSO_ISSUER_URL`              | unset           | OIDC issuer                                   |
| `SSO_CLIENT_ID`               | unset           | Who tokens have to be for                     |
| `SSO_FAIL_CLOSED`             | unset           | `1` refuses to start if the keys of the issuer cannot be read |
| `FLAGD_OFFLINE_FLAG_SOURCE_PATH`, `FLAGD_RESOLVER` | unset | [Feature flags](feature-flags.md); unset means all on |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | unset           | Send traces, metrics and logs: [Observability](observability.md) |
| `RUST_LOG`                    | `hakurei_server=debug,hakurei_gameserver=debug,info` | What is logged |

> **Caution:** For any server that others can reach, set `SSO_ISSUER_URL`,
> `SSO_CLIENT_ID` and `SSO_FAIL_CLOSED=1` together.

### Sign-in

Players sign in with their Shikanime Studio account: the issuer is
`https://accounts.shikanime.studio/api/auth` and the client is `hakurei`. The server
accepts ID tokens signed with EdDSA (Ed25519), as those are, or with RS256. It takes
the algorithm from the key of the issuer, never from the token.

### More than one server

Give all of them the same `DATABASE_URL`, and each one its own `HAKUREI_NODE_URL`,
such as `http://10.0.0.7:50051`. A server with a database but without a node URL
believes that it is alone. The connections of all servers together must stay below
the limit of Postgres, which is 100 by default. On Kubernetes, the
[operator](../hakurei-gameserver-operator/README.md) sets this up.

## Game

| Variable            | Default                                      | Effect                       |
| ------------------- | -------------------------------------------- | ---------------------------- |
| `HAKUREI_SERVER`    | saved address, then `http://127.0.0.1:50051` | The server. `https://` uses TLS, with a certificate of a public authority |
| `HAKUREI_CONTENT`   | the folder `content` beside the game         | Pictures and fonts           |
| `HAKUREI_PACKS`     | as for the server                            | Folder with content packs    |
| `SSO_ISSUER_URL`, `SSO_CLIENT_ID` | unset                          | As for the server. Unset means no sign-in |
| `SSO_REDIRECT_PORT` | `48211`                                      | Where the browser comes back |
| `SSO_SCOPES`        | `openid profile email`                       | What sign-in asks for        |

The game remembers its server, the size of its text and the decks in
`<config dir>/hakurei/config.json`. The sign-in is in the keyring of the system.

## Launcher

| Variable       | Default                       | Effect                               |
| -------------- | ----------------------------- | ------------------------------------ |
| `HAKUREI_SITE` | the address it was built with | The download server                  |
| `HAKUREI_HOME` | the folder of the launcher    | Where it keeps the game              |

## Download server

| Variable or flag                       | Default                | Effect                     |
| -------------------------------------- | ---------------------- | -------------------------- |
| `--addr`                               | `127.0.0.1:8080`       | Address to listen on       |
| `--release`, `HAKUREI_RELEASE`         | required               | Folder of the release      |
| `--game-server`, `HAKUREI_SERVER`      | unset                  | What the launcher tells the game to use |
| `--issuer`, `SSO_ISSUER_URL`           | unset                  | As for the server          |
| `--client-id`, `SSO_CLIENT_ID`         | unset                  | As for the server          |
| `--scopes`, `SSO_SCOPES`               | `openid profile email` | What sign-in asks for      |
| `--allow-insecure`                     | off                    | Give the game to anybody who can reach it |

## Agent

| Variable                                        | Default        | Effect                        |
| ----------------------------------------------- | -------------- | ----------------------------- |
| `HAKUREI_AGENT_API_KEY`                         | unset          | Key of the language model; the policy `llm` needs it |
| `HAKUREI_AGENT_BASE_URL`, `HAKUREI_AGENT_MODEL` | see `hakurei-agent/src/brain.rs` | Which model, and where |

`cargo run -p hakurei-agent -- run --help` lists its flags.
