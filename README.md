<p align="center">
  <img src="assets/banner.svg" width="100%" alt="orbatlas: measure a console's system API from its binaries, name the rest, and generate the headers.">
</p>

<p align="center">
  <a href="https://github.com/orbkit-dev/orbatlas/actions/workflows/test.yml"><img src="https://github.com/orbkit-dev/orbatlas/actions/workflows/test.yml/badge.svg?branch=main" alt="test"></a>
  <img src="https://img.shields.io/badge/consoles-PS4%20%7C%20PS5-3355dd" alt="PS4 and PS5">
  <img src="https://img.shields.io/badge/made%20with-Rust-3355dd" alt="Made with Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-BSD--2--Clause-3355dd" alt="Licence: BSD-2-Clause"></a>
  <a href="#proudly-vibecoded"><img src="https://img.shields.io/badge/proudly-vibecoded-7844ff" alt="Proudly vibecoded"></a>
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#using-it">Using it</a> ·
  <a href="#status">Status</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="#proudly-vibecoded">How it is made</a>
</p>

orbatlas measures the system API of the PlayStation 4 and 5 from its own binaries, lets you name what a measurement cannot tell, and
generates C headers with the evidence for every line.

![A function in orbatlas: its C and its assembly side by side, the manual page it will get, and the next question to settle](docs/guide/img/assembly-both.png)

*The screenshot shows a small synthetic library made for the tests, not a console's code.*

## Why

Homebrew for these consoles needs headers, and a header by itself does not say which parts of it are
known and which are guesses. orbatlas keeps the two apart:

- **What the binary shows is measured**: how many arguments a function takes, how wide they are,
  which offsets it reads and writes, what it returns, which values its callers pass.
- **What the binary cannot show is a choice**: a name, a type, a description. Each choice keeps its
  source, such as the instruction it was read from, and is refused if it contradicts a measurement.

The headers and manual pages contain only what one of the two supports.

## What it does

| Feature | What you get |
|---|---|
| 📏 **Measures** | a library's functions, by running and reading its code, on both platforms |
| 🔎 **Shows** | the C, the assembly, the callers, the globals and the structures, with the evidence beside each open question |
| 📖 **Generates** | C headers, manual pages and a website, from the measurements and the names |
| 🤖 **Works with a language model** | an MCP server to describe functions; what a model submits goes through the same checks as a person's work |
| ✅ **Reviews** | a pull request of the data: what changed, in the code itself, and whether every check passes |

## Quick start

You need macOS on ARM64 with the Xcode Command Line Tools, [rustup](https://rustup.rs), git, curl,
tar and make. There are no binary releases yet. The build downloads its pinned inputs, which take
about 8 GB on disk. For Linux and the details, see [Installing](docs/guide/installing.md).

```sh
git clone https://github.com/orbkit-dev/orbatlas
git clone https://github.com/orbkit-dev/orbdata
cd orbatlas
cargo xtask setup
cargo xtask bootstrap
cargo run --release -p orbatlas -- ../orbdata
```

This opens [orbdata](https://github.com/orbkit-dev/orbdata), the measurements and names collected so
far. You can browse it, edit names and generate the headers.

**Reading a console's code and measuring it need console binaries of your own.** orbatlas does not
contain any, does not download any, and never copies them into a repository. They stay in a directory
of yours, the *store*. [Getting started](docs/guide/getting-started.md) shows how to fill one.

## Using it

| To | See |
|---|---|
| work in the desktop application | [the user's guide](docs/guide/README.md), one panel at a time |
| run it from the command line | [the commands of `atlas-cli`](docs/cli.md) |
| connect Claude Code or another MCP client | [reading and describing with a model](docs/mcp.md) |
| describe a whole library with a hosted model | [describe](docs/describe.md) |
| review a pull request of the data | [reviewing](docs/guide/review.md) |

## The repositories

| Repository | Holds |
|---|---|
| 🧰 [orbsdk](https://github.com/orbkit-dev/orbsdk) | the SDK: write C and C++ for both consoles |
| 📖 [orbabi](https://github.com/orbkit-dev/orbabi) | the generated headers and manual pages |
| 📏 [orbdata](https://github.com/orbkit-dev/orbdata) | the measurements, and the names chosen for what they cannot show |
| 🔬 **orbatlas** | the tool that measures, names and generates |

If you only want the headers, take them from orbabi. You do not need this tool.

## Status

orbatlas is in active development. Commands and file formats still change, and most of the API is
not described yet. It is developed and tested on macOS ARM64. CI builds it on x64 Linux and runs the
tests there that need neither a display nor the decompiler; the desktop application is not tested on
Linux.

## Contributing

- [Development](docs/development.md): the tests, their inputs and the rules of a commit.
- [Architecture](docs/architecture.md): the crates and what may depend on what.
- [Decisions](docs/decisions/): why things are the way they are.

Bug reports and questions for all of OrbKit go to the repository [community](https://github.com/orbkit-dev/community).
Corrections to names and descriptions belong in [orbdata](https://github.com/orbkit-dev/orbdata).
Never put a console's binaries, or logs with its identifiers, in an issue or a pull request.

## Proudly vibecoded

OrbKit is made by one person and a lot of Claude. The maintainer decides what gets built; AI agents write most of the code, the tests and the
documents, and the commits name Claude as co-author. We say so because you should know. What you can check it with is public too: the
[tests](docs/development.md), which pair a check with a control that shows it failing, and the [decisions](docs/decisions/) with their
reasons.

## Licence

orbatlas is released under [BSD-2-Clause](LICENSE). The JetBrains Mono fonts in
`crates/atlas-ui/assets/fonts/` keep their [OFL-1.1 terms](crates/atlas-ui/assets/fonts/OFL.txt).
Generated output is released under the Unlicense, except third-party material in it, such as text
from FreeBSD's manual, which keeps its own terms.

orbatlas is not affiliated with or endorsed by Sony. "PlayStation" is a trademark of Sony Interactive
Entertainment Inc.
