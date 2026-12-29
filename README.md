# wowlua-ls

[![GitHub Releases](https://img.shields.io/github/v/release/potat0nerd/wowlua-ls?label=GitHub%20Releases)](https://github.com/potat0nerd/wowlua-ls/releases)
[![Fork of TradeSkillMaster/wowlua-ls](https://img.shields.io/badge/fork%20of-TradeSkillMaster%2Fwowlua--ls-blue)](https://github.com/TradeSkillMaster/wowlua-ls)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-green)](LICENSE.md)

A language server for World of Warcraft addon development. Built specifically for WoW Lua, not a general-purpose Lua LS with WoW bolted on.

This repository is a fork of [TradeSkillMaster/wowlua-ls](https://github.com/TradeSkillMaster/wowlua-ls) that stays up to date with upstream releases while adding PTR flavor support, 30+ extra diagnostics, built-in formatting, color swatches, postfix snippets, broader LuaLS annotation support, and expanded API/library stubs.

## What this fork adds

On top of upstream `TradeSkillMaster/wowlua-ls`:

- **PTR flavor (`ptr`)**: opt-in fifth flavor (`"flavors": ["retail", "ptr"]`) covering retail's Public Test Realm / next patch, flagging APIs added or removed in the upcoming patch. See [Flavor Filtering](docs/guide/flavor-filtering.md#public-test-realm).
- **110+ diagnostics** (30+ beyond upstream):
  - Opt-in strict checks for dynamic/untyped values: `secret-any`, `index-any`, `call-any`, `unchecked-index`, `non-boolean-condition`, `unnecessary-assert`.
  - Bug-finding and LuaLS-style checks: `invalid-format`, `invalid-pattern`, `expanded-argument`, `method-without-self`, `overwritten-global`, `loop-variable-assignment`, `modified-in-loop`, `infinite-loop`, `infinite-recursion`, `duplicate-condition`, `identical-branches`, `constant-comparison`, `falsy-ternary`, `self-assignment`, `nil-in-list`, `invalid-sort-comparator`, `discarded-pcall`, `unknown-event`, `unknown-script`, `map-as-list`, `ambiguity-1`, `cast-type-mismatch`, `access-package`, `newline-call`.
  - Syntax errors matched against the WoW client's actual Lua 5.1 `loadstring`.
- **Built-in Lua formatter**: Format Document, Format Selection, and format-on-save (`format.enable`, on by default). Adjusts indentation and spacing within lines without breaking or joining lines or disturbing aligned columns, and leaves files with syntax errors untouched.
- **Inline color swatches & picker**: previews and edits WoW `|cAARRGGBB` color escapes and hex color strings in `.lua` and `.toc` files.
- **Postfix & keyword snippets**: type `@` after an expression (`frames@ipairs`, `Load()@pcall`, `count@++`) or use keyword snippets (`for`, `if`, `function`, …).
- **Expanded LuaLS compatibility & inlay hints**: `@operator`, `@package`, `@public`, `@vararg`, `@class Name : number` opaque aliases, trailing reasons on `---@diagnostic`, expanded LuaLS comment aliases (`cast-local-type`, `lowercase-global`, `missing-global-doc`, `no-unknown`, `invisible`), and 8 inlay hint categories (adding `hint.arrayIndexes` and `hint.semicolons`).
- **Broader inference & stub overrides**: follows objects created by `LibStub:NewLibrary` / `NewAddon` across files, supports cross-file `__call` tables, reduces false positives in unannotated addon code, and adds retail-verified nilable returns (with `"player"` overloads and `string|number` text parameters) plus stub overrides for `C_Timer.After`, `FileAsset`, `LibGetFrame-1.0`, `LibSharedMedia-3.0`, `LibDBIcon-1.0`, `NineSlice`, `date`, `securecall`, and `string.gsub`.

## Why wowlua-ls

LuaLS is an excellent general-purpose Lua language server. But WoW addons aren't general-purpose Lua: the API is enormous, and the patterns every addon is built from (event handlers, mixins, XML-defined frames, multi-flavor code) are exactly the ones generic tooling can't see. wowlua-ls is built for them.

|  | LuaLS | wowlua-ls (this fork) |
|---|---|---|
| WoW API (retail · ptr · classic · classic era · Forever) | Install a third-party stub addon | **9,000+ stubs built in**, zero setup |
| Event handler payloads | Untyped `...` | **1,000+ events** with fully typed `...` |
| XML frames & templates | Invisible to the language server | Scanned into typed classes and globals |
| `.toc` files | Unsupported | Hover, completion, go-to-def, diagnostics, color picker |
| Wrong-flavor API calls | Not detected | Flagged with `wrong-flavor-api` (including PTR) |
| Secret values (retail 12.x) | Not detected | Comparisons, arithmetic, table keys, indexing, API arguments, and opt-in `secret-any` |
| Mixins & templates | Annotate by hand | `CreateFrame` / `Mixin` infer `A & B` automatically |

And it goes well beyond stubs. The type engine understands the patterns addons are actually written in:

- **Metatable inference**: understands `setmetatable` + `__index`, chained metatables, cross-file `__call`, and operator metamethods (inferred or via `@operator`). Your OOP patterns just work without annotations.
- **Correlated narrowing**: check one return value, and the LS narrows the rest. Eliminates false positives from multi-return functions. Works automatically - no annotations needed in most cases.
- **Powerful generics**: parameterized classes, constrained type parameters, backtick factory annotations, function-type projections (`params<F>`, `returns<F>`). Class-level generics propagate through method calls automatically.
- **Builder pattern**: `@builds-field` tracks progressive type construction across chained method calls.
- **110+ diagnostics**: type safety, nil checking, annotation correctness, code quality, strict `any` checks, and WoW-specific checks. Each one individually configurable per-line or per-project.
- **Diagnostic plugins**: write custom Lua scripts to enforce project-specific conventions. Query local variables, field accesses, and method calls to emit your own diagnostics.
- **CI-ready CLI**: `wowlua_ls check path/to/addon` lints your addon and exits non-zero on diagnostics. Drop it into your CI pipeline.

Full feature list and a complete LuaLS comparison in [docs/guide/why-wowlua-ls.md](docs/guide/why-wowlua-ls.md).

## Install

> **Note:** The VS Code Marketplace, Open VSX, and JetBrains Marketplace listings publish **upstream** `TradeSkillMaster/wowlua-ls`. To run this fork, download the artifacts from [this repository's GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) or [build from source](#build-from-source).

Releases are built automatically on pushes to `main` and include standalone binaries for Windows (x64) and Linux (x64 and Arm), a VS Code `.vsix`, and a JetBrains `.zip` (macOS binaries are opt-in on manual releases, or [build from source](#build-from-source)).

Switching from LuaLS? Turn it off for your addon so hovers, completions, formatting, and diagnostics aren't doubled, and move your `.luarc.json` settings to `.wowluarc.json`: see [Coming from LuaLS](docs/guide/coming-from-luals.md).

### VS Code (and Cursor / VSCodium / Open VSX editors)

Download `wowlua-ls.vsix` from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) and install it:

```bash
code --install-extension wowlua-ls.vsix
```

Or in the editor, open **Extensions → `...` → Install from VSIX...** and pick the downloaded file. Installing from VSIX pins the extension so the Marketplace won't automatically overwrite it with upstream.

The VSIX bundles the language server binary for Windows (x64) and Linux (x64 and Arm) - no separate install needed. On macOS or other platforms, build the server and set `wowlua-ls.server.path` in your User settings.

### JetBrains IDEs

1. Install the [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin from the JetBrains Marketplace (required dependency).
2. Download `wowlua-ls-jetbrains.zip` from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases).
3. Go to **Settings → Plugins → ⚙️ → Install Plugin from Disk...** and select the downloaded `.zip`.

Works in any JetBrains IDE 2025.2 or newer and bundles the language server binary for Windows (x64) and Linux (x64 and Arm). On macOS or other platforms, build the server and configure it under **Settings → Languages & Frameworks → WoW Lua LS**.

### Zed

Install upstream's [wowlua-ls-zed](https://github.com/TradeSkillMaster/wowlua-ls-zed) as a dev extension (`zed: install dev extension`), along with Zed's **Lua** and **wow-toc** extensions. Because `wowlua-ls-zed` downloads upstream binaries when no local server is found, put this fork's `wowlua_ls` binary on your `PATH` or point Zed at it explicitly:

```json
{
  "lsp": {
    "wowlua-ls": {
      "binary": { "path": "/path/to/wowlua_ls" }
    }
  }
}
```

### Neovim

Neovim has built-in LSP support - no plugin required. Get the standalone binary (download from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) or [build it from source](#build-from-source)), then add to your config:

```lua
vim.filetype.add({ extension = { toc = 'toc' } })

vim.lsp.config('wowlua_ls', {
  cmd = { '/path/to/wowlua_ls' },
  filetypes = { 'lua', 'toc' },
  root_dir = function(bufnr, on_dir)
    on_dir(vim.fs.root(bufnr, '.wowluarc.json')
      or vim.fs.root(bufnr, function(name) return name:match('%.toc$') ~= nil end)
      or vim.fs.root(bufnr, '.git'))
  end,
  workspace_required = false,
})
vim.lsp.enable('wowlua_ls')
```

See [docs/guide/getting-started.md](docs/guide/getting-started.md) for LazyVim and nvim-lspconfig setup.

### Build from source

Building from source needs [Git LFS](https://git-lfs.com), which stores the WoW API stubs; install it before you clone:

```bash
git clone https://github.com/potat0nerd/wowlua-ls.git
cd wowlua-ls
cargo build --release
```

If you cloned without Git LFS, the build stops and says so: run `git lfs install` and `git lfs pull` in the checkout, then build again. `cargo install --git` and source archives don't fetch LFS files, so build from a clone.

The standalone binary (with embedded stubs) is at `target/release/wowlua_ls` (or `wowlua_ls.exe` on Windows). Run it as an LSP server over stdio for Lua files, or place it on your `PATH` for CLI and editor use.

## Quick start

Open a WoW addon folder. wowlua-ls automatically scans `.lua` files, loads WoW API stubs, and starts reporting diagnostics. No configuration required.

For project-specific settings, add a `.wowluarc.json`:

```json
{
  "ignore": ["Libs/"],
  "flavors": ["retail", "ptr"],
  "diagnostics": {
    "enable": ["need-check-nil", "secret-any", "index-any"]
  }
}
```

See [docs/guide/configuration.md](docs/guide/configuration.md) and [docs/reference/configuration.md](docs/reference/configuration.md) for all options.

## Features

Beyond the WoW-specific intelligence above, wowlua-ls is a complete language server:

### IDE features

Hover (with clickable types), go-to-definition (lists every site when a global or type is defined across multiple files), find references, rename, completions (with postfix and keyword snippets), signature help, semantic tokens, inlay hints (8 categories), code lens (usages, implementations, overrides), call hierarchy, document/range formatting, and inline color swatches with picker.

### Type system

The LuaLS annotation syntax (`@param`, `@return`, `@class`, `@field`, `@generic`, `@overload`, `@operator`, `@package`, `@public`, `@vararg`, etc.) plus WoW-specific extensions (`@event`, `@defclass`, `@builds-field`, `@type-narrows`, `@flavor-narrows`, and more). Full type system with unions, intersections, generics, parameterized classes, anonymous table shapes, optionals, lateinit, tuple-union returns, and opaque aliases (including `@class Name : number`).

See the [annotation reference](docs/reference/annotations.md) and [diagnostic reference](docs/reference/diagnostics.md).

## CLI

Lint an addon from the command line:

```bash
wowlua_ls check path/to/addon
wowlua_ls check path/to/addon --severity hint
```

Exit code is `1` if any diagnostics are found - suitable for CI.

Generate Markdown API documentation for your addon's classes (one page per `@class`, ready to embed in a VitePress site):

```bash
wowlua_ls doc path/to/addon --out-dir docs/api
```

See [docs/guide/cli.md](docs/guide/cli.md) for details.

## Documentation

The updated documentation for this fork lives in [`docs/`](docs/):

- [Getting Started](docs/guide/getting-started.md) & [Coming from LuaLS](docs/guide/coming-from-luals.md)
- [Annotation Guide](docs/guide/basic-annotations.md) & [Annotation Reference](docs/reference/annotations.md)
- [Diagnostics Guide](docs/guide/diagnostics.md) & [Diagnostic Reference](docs/reference/diagnostics.md)
- [Flavor Filtering & PTR](docs/guide/flavor-filtering.md)
- [Secret Values & `secret-any`](docs/guide/secrets.md)
- [Configuration Reference](docs/reference/configuration.md)
- [Diagnostic Plugins](docs/guide/plugins.md)
- [CLI](docs/guide/cli.md) & [Development](docs/guide/development.md)

Upstream's hosted documentation site is at [tradeskillmaster.github.io/wowlua-ls](https://tradeskillmaster.github.io/wowlua-ls/) (covers baseline features, without this fork's additions), and upstream community discussion is on the [TradeSkillMaster Discord](https://discord.gg/XgqevqEqJK).

## License

GPL-3.0 (see [LICENSE.md](LICENSE.md)).
