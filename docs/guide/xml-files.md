# XML Files

wowlua-ls helps you write your addon's UI `.xml` files, the ones with a `<Ui>` or `<Bindings>` root. Other XML files are left alone. No settings are needed. For what your Lua code learns from them, see [XML Frame Scanning](/guide/xml-scanning).

## What it does

- **Diagnostics**: broken XML, elements and attributes the game doesn't have, values it doesn't take, files that don't exist, and templates, mixins and script handlers that nothing defines
- **Go-to-definition**: on a template, mixin, script handler or file, and on each part of a `relativeKey` such as `$parent.Icon`
- **Hover**: what an element or attribute is for and the values it takes, and the type and documentation of the Lua that a name refers to
- **Completions**: elements that fit where you are, attributes, values, templates, mixins, handlers, files and `relativeKey` paths
- **Formatting**: indentation and the spacing inside tags

## Example

```xml
<Ui>
    <Script file="Panel.lua"/>
    <Frame name="MyAddonPanel" parent="UIParent" inherits="BackdropTemplate" mixin="MyAddonPanelMixin">
        <Size x="300" y="200"/>
        <Anchors>
            <Anchor point="CENTER"/>
        </Anchors>
        <Scripts>
            <OnLoad method="OnLoad"/>
        </Scripts>
    </Frame>
</Ui>
```

Go-to-definition on `MyAddonPanelMixin` opens the table in `Panel.lua`, and on `OnLoad` its method there. If `Panel.lua` has no `MyAddonPanelMixin`, the name is underlined: the game would create the frame without it, and say nothing.

## Diagnostics

| Code | Severity | Description |
|---|---|---|
| `xml-syntax` | Error | Broken XML (an unclosed tag, a missing quote), or a Lua syntax error in an inline script |
| `xml-unknown-element` | Warning | An element the game doesn't have |
| `xml-misplaced-element` | Warning | An element in one it can't be in, such as a `<Texture>` directly in a `<Frame>` |
| `xml-unknown-attribute` | Warning | An attribute the element doesn't have |
| `xml-missing-attribute` | Warning | A required attribute isn't given, such as an `<Anchor>`'s `point` |
| `xml-invalid-value` | Warning | A value the attribute doesn't take: not in its list, not a number, or out of range |
| `xml-nonexistent-file` | Warning | A `<Script>` or `<Include>` file that doesn't exist |
| `xml-undefined-template` | Warning | A name in `inherits` that no template or font has |
| `xml-undefined-mixin` | Warning | A name in `mixin` that no Lua file defines |
| `xml-undefined-handler` | Warning | A script handler's `function` that no Lua file defines, or a `method` the frame doesn't have |

The [Diagnostics guide](/guide/diagnostics#ui-xml-diagnostics) explains each. Like any other, they can be turned off or given another severity in [`.wowluarc.json`](/guide/configuration#diagnostics), and for a line or a part of a file in a comment:

```xml
<!-- @diagnostic disable-next-line: xml-undefined-template -->
<!-- @diagnostic disable: xml-unknown-attribute -->
<!-- @diagnostic enable: xml-unknown-attribute -->
```

A comment above a tag, or at the end of its last line (`disable-line`), counts for all of the tag's lines. Your editor's quick fixes write these comments for you.

[`wowlua_ls check`](/guide/cli) reports them along with the ones of your Lua files. Files of a [`library`](/guide/configuration#library) aren't checked.

## Formatting

Your editor's Format Document works on UI XML files, and [`wowlua_ls format`](/guide/cli#format-format-files) from a terminal. As in Lua files, only indentation and spacing change: lines are never broken or joined. Attributes on lines of their own stay aligned with the first one, or one level in, whichever the tag has. A file with errors is left as it is. JetBrains IDEs use their own XML formatter.

## Limits

- Inline Lua is checked for syntax errors only. Hover and completions don't work inside it.
- Changes to an XML file reach your Lua files when you save it.
