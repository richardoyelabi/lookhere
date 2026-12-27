# Lookhere

Lookhere records what is happening on your device, along with your voice, and turns it into a small bundle that any AI agent or person can read and act on. It is completely free, open source and local-first: nothing leaves your device unless you send it or connect your own Google Drive.

**Status: planning.** There is nothing to install yet.

- [Plan](docs/plan/plan.md): the first version and what comes later
- [Bundle format](docs/spec/bundle-v1.md), with an [example](docs/spec/examples/orders-walkthrough/index.md)
- [Token benchmark](benchmark/README.md): what the earlier prototype costs, measured
- [Decision records](docs/adr)

## Development

```bash
python3 -m venv .venv
.venv/bin/pip install -r requirements-dev.txt
.venv/bin/pytest
```

## License

MIT. See [LICENSE](LICENSE).
