# Mod Generator

This is the mod generator used by [Froststrap](https://github.com/Froststrap/Froststrap).
It makes colour mods for Roblox: it downloads the current Roblox assets, recolours the UI textures,
sprite sheets and fonts, then creates the mod to a location.

> [!NOTE]
> Gradient support is in as of 2.0.

## Requirements

- Rust 2024

## Usage

The easiest way to use this is through [Froststrap](https://github.com/Froststrap/Froststrap) itself.
Froststrap links this crate directly as a library, so you get the whole thing without dealing with a terminal,
plus extras like previewing your mod.

If you'd rather run it standalone, build it from source (see [below](#building-from-source)) and use one of the commands underneath.
There aren't any prebuilt releases right now, since the old releases on GitHub are the Python version that older Froststrap builds still use.

### `generate`

Builds a full mod, including the zip file if you ask for one.

```
modgenerator generate --color 0:FF0000,1:0000FF --angle 90 --cursors --zip MyMod.zip
```

`--color` is the only one you have to pass. Everything else is optional and has a sensible default.

**Colour and gradients**

- `--color` (required): a hex colour like `FF0000`, a list of hex colours to spread into a gradient like `FF0000,0000FF`, or gradient stops like `0:FF0000,0.5:00FF00,1:0000FF`.
- `--angle`: gradient angle in degrees. Defaults to `0`.
- `--bands`: how many gradient bands to use in the fonts. More bands looks smoother but takes longer. By default it's worked out from the number of colour stops.

**Output**

- `--output`: folder to write the mod to. Defaults to `mod`.
- `--zip`: also save the mod as a zip at this path.
- `--cache-dir`: where to keep downloaded packages and generated fonts. Defaults to your platform's cache folder.

**Extra stuff you can recolour**

- `--cursors`: recolour the mouse cursors too.
- `--shiftlock`: recolour the Shift Lock cursor too.
- `--emote-wheel`: recolour the emote wheel too.
- `--logo`: image to use instead of the Roblox logo sprite.
- `--spinner`: image to use instead of the loading spinner.

**Font/image tweaks**

- `--image-map`: match a glyph to an image, e.g. `tilt:C:/img.png,another:img2.png`.
- `--skip-glyphs`: glyphs to leave uncoloured, e.g. `play-large,play-small`.
- `--mappings`: JSON file of textures to recolour, which replaces the built-in list.

### `fonts`

Only recolours BuilderIcons fonts, without downloading or building a full mod.

```
modgenerator fonts --bootstrapper Fishstrap --path "<LocalAppData>\Froststrap\Versions\version-5aed1822f52c4b03\ExtraContent\LuaPackages\Packages\_Index\BuilderIcons\BuilderIcons\Font" --color FF0000
```

- `--path` (required): folder with the fonts in it. Normally that's `ExtraContent\LuaPackages\Packages\_Index\BuilderIcons\BuilderIcons\Font\` inside a Roblox version folder.
- `--color` (required): same as `--color` in `generate`.
- `--angle`, `--bands`, `--image-map`, `--skip-glyphs`: same as in `generate`.
- `--bootstrapper`: install the fonts into this bootstrapper's mods folder. Can be `Corestrap`, `Fishstrap`, `Froststrap`, `Luczystrap`, `Lunastrap` or `Sober`. Defaults to `Froststrap`, or `Sober` on Linux.
- `--mod-name`: name to give the generated mod.
- `--skip-color-matching`: don't try to match glyph colours to the images you passed in `--image-map`.
- `--max-colors`: how many colours to take from `--image-map` images. Defaults to `64`.

## Building from source

```
git clone https://github.com/Froststrap/mod-generator.git
cd mod-generator
cargo b -r
```

That puts the binary at `target/release/modgenerator`.

If you only need the library with its C ABI (which is what Froststrap builds), run:

```
cargo build --release --lib --no-default-features --features ffi
```
