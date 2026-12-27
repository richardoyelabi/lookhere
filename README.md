# Lookhere

Lookhere records what is happening on your device, along with your voice, and turns it into a small bundle that any AI agent or person can read and act on. It is completely free, open source and local-first: nothing leaves your device unless you send it.

**Status: planning.** There is nothing to install yet.

- [M0 plan](docs/plan/m0.md): what gets built first, token targets and open decisions
- [Bundle spec](docs/spec/bundle-v1.md): the format agents read, with an [example](docs/spec/examples/thread-q7m2x4kd/index.md)
- [Token benchmark](benchmark/README.md): what the earlier prototype costs, measured
- [Decision records](docs/adr), including [syncing through your own Google Drive](docs/adr/0004-sync-through-your-own-drive.md)

## Development

```bash
python3 -m venv .venv
.venv/bin/pip install -r requirements-dev.txt
.venv/bin/pytest
```

## License

MIT. See [LICENSE](LICENSE).
