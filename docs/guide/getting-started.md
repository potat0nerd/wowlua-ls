# Getting Started

## Installation

### VS Code

Download `wowlua-ls.vsix` from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) and install it:

```bash
code --install-extension wowlua-ls.vsix
```

Or in the editor, open **Extensions → `...` → Install from VSIX...** and pick the downloaded file. The extension bundles the language server binary - no separate install needed. On a platform it has no bundled server for, see [Platforms without a bundled server](#platforms-without-a-bundled-server).

The same file works in VSCodium, Cursor and other editors built on VS Code. The versions on the VS Code Marketplace and Open VSX are upstream's, without this fork's additions. An extension installed from a file doesn't update itself: to update, install the `.vsix` of a newer release the same way.

If you have the **Lua** extension (`sumneko.lua`) or Ketho's **WoW API** extension installed, disable them for your addon's workspace so their hovers, completions and diagnostics don't duplicate wowlua-ls's: see [Turn off LuaLS](/guide/coming-from-luals#vs-code).

To restart the language server - after adding a [plugin](/guide/plugins), or if it has stopped - run **WoW Lua: Restart Language Server** from the Command Palette.

### JetBrains IDEs

1. Install the [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin from the JetBrains Marketplace. wowlua-ls needs it as its LSP client.
2. Download `wowlua-ls-jetbrains.zip` from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases).
3. Open **Settings → Plugins → ⚙️ → Install Plugin from Disk...** and pick the downloaded file.

This works in any JetBrains IDE 2025.2 or newer. The plugin bundles the language server binary - no separate install needed. On a platform it has no bundled server for, see [Platforms without a bundled server](#platforms-without-a-bundled-server). The version on the JetBrains Marketplace is upstream's, without this fork's additions.

If another Lua plugin is installed, one that runs LuaLS or one like EmmyLua, disable it so its completions and inspections don't duplicate wowlua-ls's: see [Turn off LuaLS](/guide/coming-from-luals#jetbrains-ides).

### Zed

The extension isn't in Zed's extension registry yet, so searching the extensions view won't find it. Install it as a dev extension instead:

1. Install Rust through [rustup](https://rustup.rs). Zed compiles a dev extension itself and adds the WebAssembly target it needs.
2. Clone the extension: `git clone https://github.com/TradeSkillMaster/wowlua-ls-zed.git`
3. In Zed, run `zed: install dev extension` from the command palette and pick the cloned directory.

This is upstream's extension. It runs the server set in `lsp.wowlua-ls.binary.path`, else a `wowlua_ls` on your `$PATH`, else it downloads upstream's server, which doesn't have this fork's additions. To use this fork's server, download the `wowlua_ls` binary for your platform from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) or [build it from source](#other-editors), then put it on your `$PATH` as `wowlua_ls` or set its path as shown below. To update the extension itself, `git pull` the clone and run `zed: rebuild dev extension`.

Zed gets its languages from extensions, so install two more:

- **Lua** - supplies the `Lua` language and its grammar. Zed offers it the first time you open a `.lua` file.
- **wow-toc** - supplies the `WoW TOC` language. Without it, Zed treats `.toc` files as plain text and the server never sees them.

The Lua extension also brings LuaLS, which reports its own (WoW-unaware) diagnostics on the same files. Disable it for Lua buffers:

```json
{
  "languages": {
    "Lua": {
      "language_servers": ["wowlua-ls", "!lua-language-server", "..."]
    }
  }
}
```

If the server isn't on your `$PATH`, point the extension at it:

```json
{
  "lsp": {
    "wowlua-ls": {
      "binary": { "path": "/path/to/wowlua_ls" }
    }
  }
}
```

Inlay hints are off by default in Zed; turn them on with `"inlay_hints": { "enabled": true }` under `languages.Lua`. Leave the top-level `"code_lens"` setting off: Zed shows the lenses, but clicking one does nothing.

### Neovim

Neovim has built-in LSP client support - no plugin required, just configuration.

**1. Get the binary.** Either download a release from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases), or [build it from source](#other-editors).

**2. Configure the LSP client.** Add this to your Neovim config (requires Neovim 0.11+):

```lua
vim.filetype.add({ extension = { toc = 'toc' } })

vim.lsp.config('wowlua_ls', {
  cmd = { '/path/to/wowlua_ls' },
  filetypes = { 'lua', 'toc', 'xml' },
  root_dir = function(bufnr, on_dir)
    on_dir(vim.fs.root(bufnr, '.wowluarc.json')
      or vim.fs.root(bufnr, function(name) return name:match('%.toc$') ~= nil end)
      or vim.fs.root(bufnr, '.git'))
  end,
  workspace_required = false,
})
vim.lsp.enable('wowlua_ls')
```

Replace `/path/to/wowlua_ls` with the actual path to the binary. `root_dir` picks the addon folder: the nearest `.wowluarc.json`, else the folder holding the addon's `.toc`, else the git root. `workspace_required = false` lets the server attach to standalone Lua files outside a project. Neovim detects `.toc` files as a different filetype by default, so the `vim.filetype.add` line maps them to `toc`: the server only treats a file as a TOC file when its filetype is `toc`.

#### LazyVim

If you use [LazyVim](https://www.lazyvim.org/), add a plugin spec:

```lua
-- ~/.config/nvim/lua/plugins/wowlua-ls.lua
vim.filetype.add({ extension = { toc = "toc" } })

return {
  {
    "neovim/nvim-lspconfig",
    opts = {
      servers = {
        wowlua_ls = {
          cmd = { "/path/to/wowlua_ls" },
          filetypes = { "lua", "toc", "xml" },
          root_dir = function(bufnr, on_dir)
            on_dir(vim.fs.root(bufnr, ".wowluarc.json")
              or vim.fs.root(bufnr, function(name) return name:match("%.toc$") ~= nil end)
              or vim.fs.root(bufnr, ".git"))
          end,
          workspace_required = false,
        },
      },
    },
  },
}
```

#### nvim-lspconfig (standalone)

If you use [nvim-lspconfig](https://github.com/neovim/nvim-lspconfig) without a distro, you can register the server manually:

```lua
vim.filetype.add({ extension = { toc = 'toc' } })

local configs = require('lspconfig.configs')

if not configs.wowlua_ls then
  configs.wowlua_ls = {
    default_config = {
      cmd = { '/path/to/wowlua_ls' },
      filetypes = { 'lua', 'toc', 'xml' },
      root_dir = require('lspconfig.util').root_pattern('.wowluarc.json', '*.toc', '.git'),
      single_file_support = true,
    },
  }
end

require('lspconfig').wowlua_ls.setup({})
```

::: tip
If you also use lua_ls, disable it for your addon projects to avoid duplicate diagnostics, for example by checking for `.wowluarc.json` in its `root_dir` or with a filetype autocmd.
:::

### Claude Code

The repository includes a Claude Code plugin that shows Claude the server's diagnostics after it edits Lua, TOC and UI XML files, and lets it look up definitions, references and hovers. The plugin doesn't bundle the server, so put `wowlua_ls` on your `PATH` first. Then, from a clone of the repository:

```bash
claude plugin marketplace add ./
claude plugin install wowlua-ls@wowlua-ls
```

Start a new Claude Code session to load it.

### Other editors

Build the language server from source. Building needs [Git LFS](https://git-lfs.com), which stores the WoW API stubs; install it before you clone:

```bash
git clone https://github.com/potat0nerd/wowlua-ls.git
cd wowlua-ls
cargo build --release
```

If you cloned without Git LFS, the build stops and says so: run `git lfs install` and `git lfs pull` in the checkout, then build again. `cargo install --git` and source archives don't fetch LFS files, so build from a clone.

The binary is at `target/release/wowlua_ls`. Configure your editor to run it as an LSP server over stdio for Lua, TOC and XML files. The server picks the file kind from the language ID the editor sends: `lua` for Lua files, `toc` for TOC files and `xml` for XML files. It answers only for XML files of WoW addons.

### Platforms without a bundled server

The VS Code extension and the JetBrains plugin bundle the server for:

- Windows on x64. Windows 11 on Arm runs the x64 server through its built-in emulation.
- Linux on x64 and arm64 (Arm64 covers dev containers on Apple silicon Macs and WSL on Windows on Arm), for glibc-based distributions.

On any other platform - macOS, another CPU architecture, FreeBSD, or a musl-based Linux such as Alpine - the editor shows an error saying so instead of starting a server. Build the server on that machine (see [Other editors](#other-editors)) and point the editor at the binary:

- **VS Code**: set `wowlua-ls.server.path` to the binary's absolute path in your User settings. When VS Code is connected to a dev container, WSL or an SSH host, set it in that window's Remote settings instead, since the binary has to be on the remote machine. The server restarts when the setting changes.
- **JetBrains IDEs**: set **Settings → Languages & Frameworks → WoW Lua LS → Server path**, or put `wowlua_ls` on your `PATH`. Applying the setting restarts the server.

Workspace settings and project files can't set either one, since it names a program to run. The same settings run a server you built yourself in place of the bundled one on a supported platform.

## Your first project

Open a WoW addon folder in your editor. wowlua-ls scans its `.lua`, `.xml`, and [`.toc`](/guide/toc-files) files, loads the built-in WoW API stubs (retail, its PTR, classic, classic era, and Forever), and starts reporting diagnostics. No configuration file is required.

## Adding a configuration file

For project-specific settings, create a `.wowluarc.json` in your addon's root directory:

```json
{
  "ignore": ["Libs/"],
  "flavors": ["retail", "classic"],
  "diagnostics": {
    "enable": ["need-check-nil"]
  }
}
```

This tells wowlua-ls:

- **Skip `Libs/`**: don't analyze third-party library code
- **Target retail and classic**: warn about flavor-specific APIs
- **Enable nil checking**: report `need-check-nil` warnings (off by default)

See the [Configuration guide](/guide/configuration) for more, and the [Configuration reference](/reference/configuration) for every setting. wowlua-ls doesn't read LuaLS's `.luarc.json`; [Coming from LuaLS](/guide/coming-from-luals#settings) shows where its common settings go.

## Adding annotations

wowlua-ls infers a lot on its own, but annotations make it smarter. Start with the high-value ones:

### Annotate your public API

```lua
---@param itemId number
---@param count number?
---@return boolean success
---@return string? error
function MyAddon:BuyItem(itemId, count)
    if not self.store then
        return false, "store not initialized"
    end
    -- ...
    return true
end
```

The LS now knows the parameter types, that `count` is optional, and that the function returns a boolean plus an optional error string. Every caller gets type checking and hover information.

### Annotate your classes

```lua
---@class AuctionEntry
---@field itemId number
---@field buyout number
---@field seller string
---@field duration number?
```

Now `AuctionEntry` is a named type. You can reference it in `@param` and `@return` annotations across your codebase, and the LS will provide completion and type checking for its fields.

### When to use `@type`

`@type` forces a variable's type. It's most useful when the LS can't infer what you need; where the LS already has the answer, it's optional:

```lua
-- Useful: tells the LS what this empty table will hold
---@type AuctionEntry[]
local entries = {}

-- Useful: the LS can't infer the type from nil alone
---@type Frame?
local cachedFrame = nil

-- Optional: the LS already infers this from the assignment
---@type number
local x = 5
```

## What to annotate next

Once you've annotated your core classes and public functions, the LS handles most of the rest through inference. When you see a `?` type on hover (meaning the LS couldn't figure it out), that's a signal to add an annotation.