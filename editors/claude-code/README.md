# wowlua-ls for Claude Code

Connects Claude Code to the wowlua-ls language server for `.lua`, `.toc` and UI `.xml` files. Claude sees the server's diagnostics after it edits one, and can use go-to-definition, find references and hover. Find references works in `.lua` files only.

Claude can also run the server's commands: `wowlua_ls check .` lists every problem in an addon, and `wowlua_ls format <files>` formats Lua and XML files.

The plugin doesn't include the server. Put `wowlua_ls` on your `PATH` first: download it from [GitHub Releases](https://github.com/potat0nerd/wowlua-ls/releases) or [build it from source](../../README.md#build-from-source).

## Install

From a clone of this repository:

```bash
claude plugin marketplace add ./
claude plugin install wowlua-ls@wowlua-ls
```

Then start a new session, or run `/reload-plugins` in an open one. Don't enable `lua-lsp` for the same projects: it runs LuaLS on the same files.
