# parser-haste

High-performance Rust Dota 2 replay parser for OpenDota parse nodes, built on [`odota/haste`](https://github.com/odota/haste) (fork of [`blukai/haste`](https://github.com/blukai/haste)) with full `/blob` parity against [`odota/parser`](https://github.com/odota/parser) (Clarity).

## Quickstart

### Docker
```bash
docker build -t odota/parser-haste .
docker run -p 5600:5600 odota/parser-haste
```

### Local build
Requires Rust (edition 2024) and `protoc` (`protobuf-compiler`):
```bash
cargo build --release
./target/release/odota-parser-haste
```

### CLI mode
```bash
# Parse to CreateParsedDataBlob JSON
./target/release/odota-parser-haste -file replay.dem.bz2 -blob -out parsed.json

# Parse to line-delimited JSON events
./target/release/odota-parser-haste -file replay.dem.bz2 -out events.ndjson
```

## HTTP Endpoints

Listens dual-stack on `[::]:5600` (falling back to `0.0.0.0:5600` if IPv6 is disabled; override via `PORT` or `-port`, and `BIND_HOST` or `-bind`):

* `GET /blob?replay_url=<url>` — streams, decompresses (`.dem`, `.dem.bz2`, `.dem.zst`), and parses a replay into the `CreateParsedDataBlob` JSON format.
* `POST /blob` — parses a replay request body into the `CreateParsedDataBlob` JSON format.
* `POST /` — parses a replay request body into line-delimited JSON events (append `?blob` to return the blob JSON).
* `GET /healthz` — health check (`200 ok`).
* `GET /stats` — JSON runtime statistics (`engine`, `uptime_seconds`, `max_parses`, `active_parses`, `total_parses`).

## Service Registry Configuration

Matches [`odota/parser`](https://github.com/odota/parser): when `SERVICE_REGISTRY_HOST` is set, the parser registers itself every 5 seconds (`POST http://$SERVICE_REGISTRY_HOST/register/parser/<host:port>?size=<workers>&key=$RETRIEVER_SECRET`).

Advertised host precedence:
1. `EXTERNAL_HOSTNAME` — used verbatim (appending `:PORT` if no port is specified).
2. `EXTERNAL` — fetches external IP via `GET http://$SERVICE_REGISTRY_HOST/ip`.
3. Local host IP otherwise.

Worker concurrency defaults to `available_parallelism * 3` (minimum 2) and can be overridden with `MAX_THREADS` or `MAX_PARSES`. Excess parse requests fail fast with HTTP `503`, while `/healthz` and `/stats` are handled off the parse pool so they remain responsive under load.
