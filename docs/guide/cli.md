# CLI Tools

wowlua-ls includes command-line tools for linting and documentation generation outside an editor.

## `check`: Lint a project

Scan an addon directory and report all diagnostics:

```bash
wowlua_ls check path/to/addon
```

Your addon's UI [`.xml` files](/guide/xml-files) are checked too.

By default (`--severity warning`), errors and warnings are shown, and so is anything the config gives the severity `information` (labelled `info`). Include hints (unused locals, inject-field, style issues) with `--severity hint`:

```bash
wowlua_ls check path/to/addon --severity hint
```

The summary's type coverage line is the share of your variables, parameters, and return values whose type is known. To list the ones that aren't, enable the [strict typing diagnostics](/guide/diagnostics#strict-typing-diagnostics) and run with `--severity hint`.

Mistakes in the project's `.wowluarc.json` files are reported first, as `error[config]` for a config that fails to load and `warning[config]` for a setting that does nothing (see [Mistakes in a config](/guide/configuration#mistakes-in-a-config)).

Exit code is `1` if any reported diagnostic is found (hidden hints don't count), or if a file couldn't be read (each is named in a warning, with why), making it suitable for CI:

```yaml
# GitHub Actions example
- name: Lint
  run: wowlua_ls check . --severity warning
```

## `format`: Format files

Format Lua and UI XML files in place, as your editor's Format Document does:

```bash
wowlua_ls format path/to/addon
wowlua_ls format Core.lua UI/Panel.xml
```

Only indentation and the spacing within lines change, never line breaks. Each file keeps the indentation it mostly uses; choose one for all with `--indent tabs` or `--indent 4`. In a directory, [ignored](/guide/configuration#ignore) and [library](/guide/configuration#library) files are skipped, and so are files that [`format.enable`](/reference/configuration#format-enable) turns formatting off for. If one of the folder's `.wowluarc.json` files can't be loaded, nothing is formatted, since it's what says which files those are. Files of other kinds are skipped.

`--check` changes nothing: it lists the files that aren't formatted and exits with `1` if there are any. A file with syntax errors is left alone and named, which also makes the exit code `1`.

## `profile`: Measure analysis time

Time each startup phase (stub loading, workspace scan, per-file analysis) on an addon directory and list the ten slowest files. Useful for tracking down a file that makes the language server slow:

```bash
wowlua_ls profile path/to/addon
```

## `doc`: Generate API documentation

Generate markdown API documentation snippets from annotated Lua source:

```bash
wowlua_ls doc path/to/addon --out-dir docs/api
```

This scans the project for `@class` definitions and produces one `.md` snippet per class plus an `index.md` in the output directory. Only classes defined within the scanned directory are included.

To document only specific classes, pass `--class` (repeatable). Named classes are included even when they come from the WoW API stubs:

```bash
wowlua_ls doc path/to/addon --out-dir docs/api --class InventoryCache --class ItemFilter
```

### Using with VitePress

Per-class files are headless snippets (no `# Title`) designed for embedding via VitePress's include directive. Write your own page with custom prose, then include the generated API reference:

```markdown
# ReactiveState

Overview of what ReactiveState does, with examples...

<!--@include: ./api/ReactiveState.md-->
```

The included content starts at `## Fields` / `## Methods` level.

### CI example

```yaml
# GitHub Actions: generate API docs
- name: Generate API docs
  run: wowlua_ls doc . --out-dir docs/api
```

## `--version`: Print the version

```bash
wowlua_ls --version
```

Prints the release the binary was built from, or `0.0.0` for a build from source. The language server logs the same version at startup: `Starting wowlua_ls <version>`.

## Contributor tools

The remaining subcommands are for working on wowlua-ls itself: `evaluate` and `test-query` (see [Debugging tools](/guide/testing#debugging-tools)), `dump-types` (see [Hover regression testing](/guide/development#hover-regression-testing)), `crossfile-types` (see [Cross-file type consistency](/guide/development#cross-file-type-consistency)), and the stub tools `regenerate-stubs` and `dump-stubs` (see [Stub Generation](/guide/stub-generation)).
