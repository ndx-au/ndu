# ndu

NDX Dev Utilities — coordinating surface for NDX ops/dev utilities, including **resource-cop**, **sleepi**, **ops-man**, and **ops-mon**.

This repository follows the NDX delivery workflow: phased roadmap, issue-backed workslices, independent phase-exit verification, and append-only session history ([`dotProgress`](.progress/README.md)).

## Development

Use the installer source from GitHub. While NDU is private, GitHub CLI supplies authentication. Run as a normal user with Python 3.11+ and venv/pip or uv.

```sh
gh api --hostname github.com -H 'Accept: application/vnd.github.raw+json' 'repos/ndx-au/ndu/contents/scripts/ndx-dev-utils?ref=main' | python3 -I -
```

This runs development installer logic against published component releases. It checks active ndx-au membership. It may enable observation and configured Sleepi services. Append `--no-services` to the Python command for binaries only. The installed updater follows the release channel. Never put access tokens in raw URLs.

## Distribution

[Released installer](docs/ndx-dev-utils.md) · [Suite manuals](docs/operator-manuals.md) · [Product requirements](PRD.md) · [Suite contract](protocol/README.md) · [Neon wiki assignment](docs/neon.md) · [Agent handoff](docs/full-auto.md)
[Remote Rust builds in NDU candidates](docs/build-client.md)

The website publishes a reviewed copy of `install.sh` at release time. Alpha.3 remains available from the original publishers. NDU now owns future installer work. The mesh daemon and native Rust installer are planned. Applications keep working independently.

## Contributor entry points

| Doc | Role |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Authoritative agent delivery workflow and project technical notes |
| [ROADMAP.md](ROADMAP.md) | Milestone → Phase (`P00`+) → Workslice (`Pnn-Snn`) plan |
| [.progress/README.md](.progress/README.md) | Append-only progress log specification |
| [.github/ISSUE_TEMPLATE/workslice.md](.github/ISSUE_TEMPLATE/workslice.md) | Workslice issue template |


## Attribution

The bundled dotProgress specification and optional agent integration come from upstream revision `64c6d08`. Its MIT notice covers those materials. [Progress specification](.progress/README.md) · [Upstream](https://github.com/ndx-au/dotProgress) · [License](.progress/LICENSE)
