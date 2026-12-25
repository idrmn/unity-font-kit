# unity-font-kit (`ufk`)

`ufk` replaces fonts in Unity games, so a translation can show letters the game's fonts do not have.

![A game's fonts with the letters each one lacks, and the fonts chosen to replace them at the bottom](docs/images/screen-game.png)

## Download

1. Download `ufk-windows-x64.zip` or `ufk-linux-x64.tar.gz` from [Releases](https://github.com/idrmn/unity-font-kit/releases).
2. Unpack the archive.
3. Run `ufk`.

## Replace a font

1. Click **Add game...** and select the game folder.
2. Select your language at the top left. For your own set of characters, select **Custom...**.
3. Click **Fast scan**. If a font is missing from the list, open **Scan** and click **Deep scan**. It reads every game file and takes longer.
4. Click a font that lacks letters.
5. Select a font from the game, or click **Add font file...** and select a TTF or OTF file.
6. Click **Use** with the font's name. The font moves to the block at the bottom, where all your choices stay in view.
7. Close the game and click **Apply**.
8. Start the game and check the text.

Each row shows a line of text in its font. To see your own text, type it in **Type to preview**. A dashed box marks a character the font does not have.

After **Apply**, click **Changed files...** to see which game files `ufk` changed and which fonts are in them.

To undo choices you have not applied, click **Discard**. The list goes back to the fonts you applied last.

To put the original files back, close the game, click **Restore...** and confirm.

**Save fonts...** saves the game's own fonts as TTF or OTF files, and TextMeshPro atlases as PNG, for work in a font editor.

![The game's font next to its replacement, and the fonts to choose from](docs/images/screen-font.png)

## Find which font is which

Compare the text in the game with the previews in the list first. If fonts look alike, or the game swaps fonts at run time, mark them:

1. Click **Mark...** and tick the fonts you want to find.
2. Click **Generate**. Each marked font draws its number over every letter. Latin and Cyrillic text stays readable.
3. Start the game and note the numbers on screen. The **Status** column shows which font has which number.
4. Close the game and click **Unmark**. The game gets back what it had before: the original fonts or your applied fonts.

The numbers stay the same until you click **Unmark**, also when you sort the list or scan again.

## Share with players

Apply your fonts and check them in the game first. Both ways below fit only the game version you made them for.

**Patch zip.** Click **Export patch...** and save the zip. It holds only the differences and scripts that install and undo them. If a player has another game version, the script changes nothing.

**Changed files.** After **Apply**, the changed game files are in the `patched` folder, in the same layout as the game's `_Data` folder:

```
%LOCALAPPDATA%\ufk\projects\<game>\<game>.ufk\patched           (Windows)
~/.local/share/ufk/projects/<game>/<game>.ufk/patched           (Linux)
```

`<game>` is the game's name with a short code, for example `nice-day-for-fishing-d82d825d`. Players copy these files over their own.

## How the new fonts look

`ufk` draws TextMeshPro atlases with FreeType, without Unity. Each image shows a line from an atlas the Unity editor made, the same line from `ufk`, and their difference made 20 times stronger.

![SDFAA: TextMeshPro and ufk draw the same letters](docs/images/compare-sdfaa.png)

![SDFAA_HINTED: TextMeshPro and ufk draw the same letters](docs/images/compare-sdfaa-hinted.png)

![SDF16: TextMeshPro and ufk draw the same letters](docs/images/compare-sdf16.png)

![SMOOTH_HINTED: TextMeshPro and ufk draw the same letters](docs/images/compare-smooth-hinted.png)

## Data and downloads

`ufk` keeps its data in `%LOCALAPPDATA%\ufk` on Windows and `~/.local/share/ufk` on Linux.

Two steps need an internet connection the first time:

- IL2CPP games: `ufk` downloads [Cpp2IL](https://github.com/SamboyCoding/Cpp2IL) to read the game's code.
- **Export patch...**: `ufk` downloads [xdelta](https://github.com/jmacd/xdelta) to make the patches.

## Build

1. Install [Rust](https://rustup.rs). On Windows, use the MSVC toolchain.
2. In the repository folder, run:

```sh
cargo build --release
```

The program is `target/release/ufk` (`ufk.exe` on Windows).

## License

The `ufk` source code is under the MIT license, see [LICENSE](LICENSE). The ready-made programs in [Releases](https://github.com/idrmn/unity-font-kit/releases) are under GPL-3.0, because they include dotnetdll (its code and license are in [vendor/dotnetdll](vendor/dotnetdll)).

Portions of this software are copyright © The FreeType Project (www.freetype.org). All rights reserved.
